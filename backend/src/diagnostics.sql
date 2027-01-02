-- Windows are half-open. Align buckets to the exact start so even a 30-day
-- report contains at most 168 rows, including hours with no observations.
WITH bounds AS (
    SELECT now() - make_interval(hours => $1::int) AS since,
           CASE WHEN $1 <= 168 THEN interval '1 hour' ELSE interval '24 hours' END AS step
),
runs AS (
    SELECT id, stage, outcome, started_at, finished_at,
           CASE WHEN release_id ~ '^[0-9a-f]{40}$' THEN release_id END AS release,
           CASE WHEN jsonb_typeof(counters->'operationalFailures')='number' AND (counters->>'operationalFailures') ~ '^[0-9]{1,6}$'
                THEN (counters->>'operationalFailures')::int END AS operational_failures,
           CASE WHEN reason_code IN ('stage_failed','poll_failed','poll_running','daily_limit','edition_limit','minute_limit','provider_429','provider_unavailable','provider_auth','provider_backoff','paused','credential_unconfigured') THEN reason_code
                WHEN reason_code IS NOT NULL THEN 'other' END AS reason
    FROM ops_stage_runs, bounds WHERE started_at >= since AND started_at < now()
),
stages AS (
    SELECT stage, outcome, reason, count(*) AS runs, max(started_at) AS last_start,
           sum(operational_failures) AS operational_failures,
           percentile_disc(0.95) WITHIN GROUP (ORDER BY extract(epoch FROM finished_at-started_at)*1000) AS p95_ms
    FROM runs GROUP BY stage, outcome, reason
),
polls AS (
    SELECT started_at, finished_at, scheduled_at, source_id, outcome, inserted_count, fetched_count,
           CASE WHEN reason_code IN ('timeout','http_5xx','http_4xx','http_error','redirect',
                  'request_error','oversized','invalid_xml','invalid_feed','source_error','http_429','host_backoff','dns_timeout','unsafe_address')
                THEN reason_code WHEN reason_code IS NOT NULL THEN 'other' END AS reason
    FROM ops_feed_poll_attempts, bounds WHERE started_at >= since AND started_at < now()
),
feeds AS (
    SELECT outcome, reason, count(*) AS attempts, count(DISTINCT source_id) AS sources,
           sum(fetched_count) AS fetched, sum(inserted_count) AS inserted,
           percentile_disc(0.95) WITHIN GROUP (ORDER BY extract(epoch FROM finished_at-started_at)) AS p95_seconds,
           percentile_disc(0.95) WITHIN GROUP (ORDER BY greatest(0,extract(epoch FROM started_at-scheduled_at)))
               FILTER (WHERE scheduled_at IS NOT NULL) AS p95_schedule_lag_seconds
    FROM polls GROUP BY outcome, reason
),
feed_claim_events AS (
    SELECT outcome,started_at AS event_at FROM feed_poll_attempts,bounds
    WHERE outcome<>'expired' AND started_at>=since AND started_at<now()
    UNION ALL
    SELECT outcome,finished_at AS event_at FROM feed_poll_attempts,bounds
    WHERE outcome='expired' AND finished_at>=since AND finished_at<now()
),
feed_claims AS (
    SELECT outcome, count(*) AS attempts,max(event_at) AS latest
    FROM feed_claim_events
    GROUP BY outcome
),
evidence_holds AS (
    SELECT v.edition_slot, v.assignment_id, v.version,
           count(*) FILTER (WHERE s.outcome IN ('usable','usable_alternate')) AS usable,
           count(*) FILTER (WHERE s.outcome IN ('usable','usable_alternate')
                 AND p.retrieval_method IN ('static_html','publisher_api')) AS full_pages,
           count(*) FILTER (WHERE s.outcome IN ('usable','usable_alternate')
                 AND p.retrieval_method='publisher_feed') AS briefs
    FROM newsroom_jobs j JOIN newsroom_assignment_versions v USING(assignment_id,version)
    JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
    JOIN newsroom_assignment_sources s ON s.assignment_id=j.assignment_id AND s.version=j.version
    LEFT JOIN source_snapshots p ON p.id=s.snapshot_id
    WHERE v.status='held' AND j.state='held' AND j.kind='writer'
      AND j.reason='Insufficient independent retrieved sources'
    GROUP BY v.edition_slot,v.assignment_id,v.version
),
publisher_pages AS (
    SELECT source_id, count(DISTINCT report_id) AS reports,
           count(DISTINCT report_id) FILTER (WHERE retrieval_method IN ('static_html','publisher_api')) AS full_articles,
           count(DISTINCT report_id) FILTER (WHERE retrieval_method='publisher_feed') AS feed_dispatches,
           count(DISTINCT report_id) FILTER (WHERE http_metadata->>'pageUnavailable'='incomplete') AS incomplete,
           count(DISTINCT report_id) FILTER (WHERE http_metadata->>'pageUnavailable'='restricted') AS restricted,
           count(DISTINCT report_id) FILTER (WHERE http_metadata->>'pageUnavailable'='crawler_disallowed') AS crawler_disallowed
    FROM source_snapshots,bounds WHERE fetched_at>=since AND fetched_at<now()
      AND source_id=ANY($3::text[]) GROUP BY source_id
),
active_feeds AS (
    SELECT f.id AS source_id, h.state, h.consecutive_failures, h.succeeded_at,
           CASE WHEN h.error_code IN ('timeout','http_5xx','http_4xx','http_error','redirect',
                  'request_error','oversized','invalid_xml','invalid_feed','source_error','http_429','host_backoff','dns_timeout','unsafe_address')
                THEN h.error_code END AS current_reason,
           h.poll_interval_minutes, j.due_at, j.lease_until
    FROM jsonb_to_recordset($2::jsonb) AS f(id text,url text)
    LEFT JOIN feed_poll_jobs j ON j.source_id=f.id AND j.feed_url=f.url
    LEFT JOIN feed_health h ON h.source_id=f.id AND h.feed_url=f.url
),
feed_failures AS (
    SELECT source_id, count(*) AS errors, max(started_at) AS last_error,
           (array_agg(reason ORDER BY started_at DESC))[1] AS last_reason
    FROM polls WHERE outcome='error' GROUP BY source_id
),
feed_problems AS (
    SELECT a.source_id, a.state, a.current_reason, a.consecutive_failures, a.succeeded_at, a.due_at,
           coalesce(f.errors,0) AS errors, f.last_error, f.last_reason
    FROM active_feeds a LEFT JOIN feed_failures f USING(source_id)
    WHERE a.source_id=ANY($3::text[]) AND (f.errors>0 OR a.state='error'
          OR a.state IS NULL OR a.due_at<now()-interval '15 minutes')
    ORDER BY a.consecutive_failures DESC NULLS LAST, f.errors DESC NULLS LAST, a.source_id
    LIMIT 50
),
attempts AS (
    SELECT outcome, count(*) AS attempts,
           percentile_disc(0.95) WITHIN GROUP (ORDER BY extract(epoch FROM finished_at-started_at)) AS p95_seconds
    FROM newsroom_job_attempts, bounds WHERE started_at >= since AND started_at < now()
    GROUP BY outcome
),
jobs AS (
    SELECT kind, state, count(*) AS jobs, sum(failure_count) AS failures,
           count(*) FILTER (WHERE state='pending' AND due_at<=now()) AS due,
           min(due_at) FILTER (WHERE state='pending') AS oldest_due,
           count(*) FILTER (WHERE state='running' AND (lease_until IS NULL OR lease_until<=now())) AS expired
    FROM newsroom_jobs GROUP BY kind, state
),
job_reasons AS (
    SELECT state, CASE
        WHEN reason IS NULL AND state='held' THEN 'editorial_hold'
        WHEN reason='Insufficient independent retrieved sources' THEN 'insufficient_independent_evidence'
        WHEN reason='Claim evidence is absent from paragraph citations' THEN 'citation_mismatch'
        WHEN reason='Invalid claim target' THEN 'invalid_claim_target'
        WHEN reason='Expected text' OR reason='Expected an array' THEN 'invalid_model_output'
        WHEN reason IN ('job_age_exhausted','job_claims_exhausted','job_failures_exhausted') THEN reason
        WHEN reason='Daily model call budget exhausted' THEN 'daily_limit'
        WHEN reason IN ('Gemini edition-window budget exhausted','Gemini editor allocation exhausted') THEN 'edition_limit'
        WHEN reason='Gemini rate limited' THEN 'minute_limit'
        WHEN reason='Model provider rate limited' THEN 'provider_429'
        WHEN reason='Model provider temporarily unavailable' THEN 'provider_unavailable'
        WHEN reason='Model provider authorization rejected' THEN 'provider_auth'
        WHEN reason='Model provider circuit is waiting for retry' THEN 'provider_backoff'
        WHEN reason LIKE 'Model request failed%' THEN 'model_transport'
        WHEN reason IS NOT NULL THEN 'other'
    END AS reason, count(*) AS jobs
    FROM newsroom_jobs WHERE state IN ('pending','held') GROUP BY state,2
),
leases AS (
    SELECT (SELECT count(*) FROM feed_poll_jobs WHERE lease_until<=now()) AS expired_feed,
           (SELECT count(*) FROM discovery_work_leases WHERE expires_at<=now()) AS expired_discovery,
           (SELECT count(*) FROM ops_admin_operations WHERE state='running' AND lease_until<=now()) AS expired_admin,
           (SELECT coalesce(sum(expired),0) FROM jobs) AS expired_newsroom,
           (SELECT count(*) FROM ops_stage_runs WHERE outcome='running' AND started_at<now()-interval '1 hour') AS stale_runs
),
retrieval AS (
    SELECT observed_at,
           CASE WHEN outcome IN ('cache_hit','fetched','policy_denied','rate_limited','crawler_disallowed',
                'unavailable','incomplete','timeout','restricted','http_error','robots_unavailable',
                'article_mismatch','unapproved_host','request_failed','response_too_large','internal_error',
                'unsafe_url','source_not_registered','invalid_redirect','redirect_limit','dns_timeout','dns_failed',
                'unsafe_address','response_failed','missing_title','missing_body','paywall','http_429','http_403')
                THEN outcome ELSE 'other' END AS result
    FROM source_retrieval_observations, bounds WHERE observed_at>=since AND observed_at<now()
),
reviews AS (
    SELECT r.created_at, r.decision, r.model_call_id IS NOT NULL AS linked,
           r.context_hash IS NOT NULL AND r.context_hash=d.context_hash AND r.policy_version IS NOT NULL AS bound
    FROM newsroom_reviews r JOIN newsroom_drafts d ON d.id=r.draft_id, bounds
    WHERE r.created_at>=since AND r.created_at<now()
),
inventory AS (
    SELECT status, count(*) AS stories, count(*) FILTER (WHERE deadline<now()) AS past_deadline
    FROM newsroom_assignment_versions v JOIN newsroom_assignments a
      ON a.id=v.assignment_id AND v.version=a.current_version
    GROUP BY status
),
plans AS (
    SELECT state, count(*) AS plans, max(slot) AS latest_slot
    FROM newsroom_edition_plans, bounds WHERE updated_at>=since AND updated_at<now() GROUP BY state
),
recent_plans AS (
    SELECT slot,state,updated_at,
           CASE WHEN detail->>'reason' IN ('missing_eligible_sections','no_new_distinct_private_coverage','early_edition_already_published') THEN detail->>'reason'
                WHEN detail ? 'reason' THEN 'other' END AS reason,
           (SELECT coalesce(jsonb_agg(desk),'[]') FROM
              (SELECT desk FROM unnest(ARRAY['world','india','politics','business','tech','sports','culture']) desk
               WHERE detail->'missingSections' @> jsonb_build_array(desk)) missing) AS missing_sections,
           (SELECT coalesce(jsonb_object_agg(key,value),'{}')
              FROM jsonb_each(CASE WHEN jsonb_typeof(detail->'capacity')='object'
                  THEN detail->'capacity' ELSE '{}' END)
              WHERE key IN ('requested','commissionCeiling','commissioned','reviewedAssignments','approvedNew','carried','distinctApproved','shortfall')
                  AND jsonb_typeof(value)='number') AS capacity
    FROM newsroom_edition_plans ORDER BY slot DESC LIMIT 14
),
published AS (
    SELECT published_at,scheduled_at,groups FROM editions, bounds WHERE published_at>=since AND published_at<now()
),
recent_publications AS (
    SELECT p.scheduled_at,p.published_at,counts.referenced_articles,counts.currently_available
    FROM (SELECT * FROM published ORDER BY scheduled_at DESC LIMIT 14) p
    CROSS JOIN LATERAL (
        SELECT count(DISTINCT ref.id) AS referenced_articles,
               count(DISTINCT a.id) FILTER (WHERE a.withdrawal IS NULL) AS currently_available
        FROM jsonb_each(CASE WHEN jsonb_typeof(p.groups)='object' THEN p.groups ELSE '{}' END) desk
        CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(desk.value)='array' THEN desk.value ELSE '[]' END) grp
        CROSS JOIN LATERAL jsonb_array_elements_text(CASE WHEN jsonb_typeof(grp->'articleIds')='array'
            THEN grp->'articleIds' ELSE '[]' END) ref(id)
        LEFT JOIN articles a ON a.id=ref.id
    ) counts
),
-- Only known public model names can leave the database. Do not expose custom
-- model identifiers, provider endpoints, configuration, or prompt hashes.
calls AS (
    SELECT created_at, role, lifecycle, http_status, retry_at, elapsed_ms, accepted_count,
           input_tokens, output_tokens, reasoning_tokens,
           CASE WHEN lineage->>'model' IN ('gemini-3.8-flash','gemini-3.5-flash-lite','gemini-3.1-flash-lite')
                AND lineage->>'profile'='gemini-free' AND lineage->>'provider'='https://generativelanguage.googleapis.com' THEN lineage->>'model' ELSE 'other' END AS model,
           CASE WHEN reason_code IN ('no_accepted_decisions','provider_deferred','request_or_parse_failed','outcome_unknown')
                THEN reason_code WHEN reason_code IS NOT NULL THEN 'other' END AS reason,
           lineage->'fallback'='true'::jsonb AS fallback,
           lineage ? 'promptHash' AND lineage ? 'configHash' AS has_lineage,
           CASE WHEN jsonb_typeof(lineage->'dailyLimit')='number' AND (lineage->>'dailyLimit') ~ '^[0-9]{1,7}$'
                THEN (lineage->>'dailyLimit')::int END AS daily_limit,
           CASE WHEN jsonb_typeof(lineage->'minuteLimit')='number' AND (lineage->>'minuteLimit') ~ '^[0-9]{1,4}$'
                THEN (lineage->>'minuteLimit')::int END AS minute_limit
    FROM newsroom_model_calls, bounds
    WHERE created_at>=least(since,now()-interval '48 hours') AND created_at<now()
),
deferrals AS (
    SELECT role,model,reason_code,count(*) AS attempts,max(occurred_at) AS last_deferred,max(retry_seconds) AS max_retry_seconds
    FROM ops_model_deferrals,bounds WHERE occurred_at>=since AND occurred_at<now()
    GROUP BY role,model,reason_code
),
recent AS (
    SELECT calls.* FROM calls, bounds WHERE created_at>=since
),
models AS (
    SELECT role, model, lifecycle, reason, count(*) AS calls, count(*) FILTER (WHERE fallback) AS fallbacks,
           count(*) FILTER (WHERE has_lineage) AS with_lineage,
           count(input_tokens) AS with_input_usage, sum(input_tokens) AS input_tokens,
           sum(output_tokens) AS output_tokens, sum(reasoning_tokens) AS reasoning_tokens,
           sum(accepted_count) AS accepted_decisions,
           percentile_disc(0.95) WITHIN GROUP (ORDER BY elapsed_ms) FILTER (WHERE lifecycle IN ('accepted','rejected','failed')) AS p95_ms,
           max(created_at) AS last_call
    FROM recent GROUP BY role, model, lifecycle, reason
),
statuses AS (
    SELECT role, model, http_status, count(*) AS calls
    FROM recent GROUP BY role, model, http_status
    ORDER BY count(*) DESC,role,model,http_status LIMIT 64
),
-- Quotas are measured as of now, independently of the requested history.
-- Custom endpoints are pooled into 'other' and cannot trigger model cap flags.
quotas AS (
    SELECT model, count(*) FILTER (WHERE created_at>now()-interval '1 minute') AS last_minute,
           count(*) FILTER (WHERE created_at >= date_trunc('day',now() AT TIME ZONE 'America/Los_Angeles')
                                                  AT TIME ZONE 'America/Los_Angeles') AS pacific_day,
           count(*) FILTER (WHERE created_at >= date_trunc('day',now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC') AS utc_day,
           count(*) FILTER (WHERE created_at >= date_bin('12 hours',now() AT TIME ZONE 'America/Los_Angeles',
                               timestamp '2000-01-01') AT TIME ZONE 'America/Los_Angeles') AS pacific_half_day,
           CASE WHEN model<>'other' THEN (array_agg(daily_limit ORDER BY created_at DESC))[1] END AS last_daily_limit,
           CASE WHEN model<>'other' THEN (array_agg(minute_limit ORDER BY created_at DESC))[1] END AS last_minute_limit,
           count(*) FILTER (WHERE http_status=429) AS rate_limited_48h,
           max(retry_at) FILTER (WHERE retry_at>now()) AS retry_until
    FROM calls WHERE created_at>=now()-interval '48 hours' GROUP BY model
),
database_health AS (
    SELECT (SELECT count(*) FROM schema_migrations) AS migrations,
           pg_database_size(current_database()) AS bytes,
           (SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()) AS connections,
           current_setting('max_connections')::int AS server_max_connections,
           (SELECT deadlocks FROM pg_stat_database WHERE datname=current_database()) AS deadlocks_since_reset,
           (SELECT temp_bytes FROM pg_stat_database WHERE datname=current_database()) AS temp_bytes_since_reset,
           (SELECT temp_files FROM pg_stat_database WHERE datname=current_database()) AS temp_files_since_reset,
           (SELECT stats_reset FROM pg_stat_database WHERE datname=current_database()) AS stats_reset,
           (SELECT count(*) FROM pg_index WHERE NOT indisvalid) AS invalid_indexes,
           (SELECT count(*) FROM pg_constraint WHERE NOT convalidated AND connamespace='public'::regnamespace) AS unvalidated_constraints,
           (SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND cardinality(pg_blocking_pids(pid))>0) AS blocked_connections,
           (SELECT count(*) FROM pg_stat_user_tables) AS tables,
           (SELECT count(*) FROM newsroom_model_calls WHERE lifecycle IN ('reserved','dispatched','received','parsed')
                 AND created_at<now()-interval '15 minutes') AS stale_model_calls,
           (SELECT sum(n_dead_tup) FROM pg_stat_user_tables) AS estimated_dead_rows,
           (SELECT max(last_autovacuum) FROM pg_stat_user_tables) AS last_autovacuum
),
-- Bucket facts without joining independent streams, which would inflate counts.
activity AS (
    SELECT started_at AS t, 'runs' AS metric FROM runs
    UNION ALL SELECT started_at, 'failed_runs' FROM runs WHERE outcome='failed'
    UNION ALL SELECT started_at, 'deferred_runs' FROM runs WHERE outcome='deferred'
    UNION ALL SELECT started_at, 'polls' FROM polls
    UNION ALL SELECT started_at, 'poll_errors' FROM polls WHERE outcome='error'
    UNION ALL SELECT event_at, 'expired_feed_claims' FROM feed_claim_events WHERE outcome='expired'
    UNION ALL SELECT discovered_at, 'reports' FROM feed_reports WHERE discovered_at>=now()-make_interval(hours=>$1::int) AND discovered_at<now()
    UNION ALL SELECT created_at, 'embeddings' FROM report_embeddings WHERE created_at>=now()-make_interval(hours=>$1::int) AND created_at<now()
    UNION ALL SELECT created_at, 'clusters' FROM discovery_clusters,bounds WHERE created_at>=since AND created_at<now()
    UNION ALL SELECT created_at, 'assignments' FROM newsroom_assignments,bounds WHERE created_at>=since AND created_at<now()
    UNION ALL SELECT observed_at, 'evidence' FROM retrieval WHERE result IN ('cache_hit','fetched')
    UNION ALL SELECT created_at, 'calls' FROM recent
    UNION ALL SELECT created_at, 'failed_calls' FROM recent WHERE lifecycle='failed'
    UNION ALL SELECT created_at, 'provider_429' FROM recent WHERE http_status=429
    UNION ALL SELECT occurred_at, 'model_deferrals' FROM ops_model_deferrals,bounds WHERE occurred_at>=since AND occurred_at<now()
    UNION ALL SELECT created_at, 'drafts' FROM newsroom_drafts,bounds WHERE created_at>=since AND created_at<now()
    UNION ALL SELECT created_at, 'approvals' FROM reviews WHERE decision='approve'
    UNION ALL SELECT created_at, 'holds' FROM reviews WHERE decision='hold'
    UNION ALL SELECT created_at, 'rewrites' FROM reviews WHERE decision='rewrite'
    UNION ALL SELECT published_at, 'editions' FROM published
),
counts AS (
    SELECT date_bin(step,t,since) AS bucket, metric, count(*) AS n
    FROM activity,bounds GROUP BY bucket,metric
),
timeline AS (
    SELECT tick AS bucket, coalesce(jsonb_object_agg(metric,n) FILTER (WHERE metric IS NOT NULL),'{}') AS counts
    FROM bounds CROSS JOIN LATERAL generate_series(since,now()-interval '1 microsecond',step) tick
    LEFT JOIN counts ON bucket=tick GROUP BY tick
),
issues AS (
    SELECT unnest(ARRAY[
        CASE WHEN NOT EXISTS (SELECT FROM runs) THEN 'no_stage_runs' END,
        CASE WHEN EXISTS (SELECT FROM runs WHERE outcome='failed') THEN 'stage_failures' END,
        CASE WHEN stale_runs>0 THEN 'stale_runs' END,
        CASE WHEN expired_feed+expired_newsroom+expired_admin+expired_discovery>0 THEN 'expired_leases' END,
        CASE WHEN EXISTS (SELECT FROM feed_claims WHERE outcome='expired') THEN 'expired_feed_claims_seen' END,
        CASE WHEN EXISTS (SELECT FROM polls WHERE outcome='error') THEN 'feed_errors' END,
        CASE WHEN EXISTS (SELECT FROM recent WHERE lifecycle='failed') THEN 'model_failures' END,
        CASE WHEN EXISTS (SELECT FROM recent WHERE lifecycle='failed' AND reason='outcome_unknown') THEN 'model_outcome_unknown' END,
        CASE WHEN EXISTS (SELECT FROM recent WHERE http_status IN (401,403)) THEN 'provider_auth_rejected' END,
        CASE WHEN EXISTS (SELECT FROM quotas WHERE retry_until IS NOT NULL) THEN 'provider_backoff' END,
        CASE WHEN stale_model_calls>0 THEN 'stale_model_calls' END,
        CASE WHEN EXISTS (SELECT FROM deferrals) THEN 'model_reservations_deferred' END,
        CASE WHEN EXISTS (SELECT FROM recent WHERE http_status=429) THEN 'provider_rate_limit_seen' END,
        CASE WHEN EXISTS (SELECT FROM active_feeds WHERE due_at<now()-interval '15 minutes' AND lease_until IS NULL) THEN 'poll_jobs_overdue' END,
        CASE WHEN NOT EXISTS (SELECT FROM feed_health WHERE succeeded_at>=now()-interval '1 hour') THEN 'poll_success_stale' END,
        CASE WHEN EXISTS (SELECT FROM attempts WHERE outcome='abandoned') THEN 'abandoned_attempts' END,
        CASE WHEN EXISTS (SELECT FROM jobs WHERE state='held') THEN 'held_jobs' END,
        CASE WHEN EXISTS (SELECT FROM reviews WHERE decision='approve' AND bound IS NOT TRUE) THEN 'missing_approval_context' END,
        CASE WHEN EXISTS (SELECT FROM quotas WHERE model<>'other' AND pacific_day>=last_daily_limit) THEN 'daily_limit_reached' END,
        CASE WHEN EXISTS (SELECT FROM quotas WHERE model<>'other' AND last_minute>=last_minute_limit) THEN 'minute_limit_reached' END,
        CASE WHEN EXISTS (SELECT FROM quotas WHERE model LIKE '%-lite' AND pacific_half_day>=greatest(1,last_daily_limit/2) AND last_daily_limit IS NOT NULL) THEN 'edition_limit_reached' END,
        CASE WHEN NOT EXISTS (SELECT FROM published) THEN 'no_publication' END,
        CASE WHEN invalid_indexes>0 THEN 'invalid_indexes' END,
        CASE WHEN unvalidated_constraints>0 THEN 'unvalidated_constraints' END,
        CASE WHEN blocked_connections>0 THEN 'database_blocked_connections' END,
        CASE WHEN now()>date_bin('12 hours',now(),timestamptz '2000-01-01')+interval '15 minutes'
               AND NOT EXISTS (SELECT FROM editions WHERE scheduled_at>=date_bin('12 hours',now(),timestamptz '2000-01-01'))
             THEN 'current_edition_delayed' END
    ]) AS code FROM leases,database_health
)
SELECT jsonb_build_object(
    'schemaVersion',1,'complete',true,'windowHours',$1::int,'generatedAt',now(),'since',since,
    'bucketHours',extract(epoch FROM step)/3600,
    'issues',coalesce((SELECT jsonb_agg(code ORDER BY code) FROM issues WHERE code IS NOT NULL),'[]'),
    'timeline',(SELECT jsonb_agg(t ORDER BY bucket) FROM timeline t),
    'stages',coalesce((SELECT jsonb_agg(s ORDER BY stage,outcome,reason) FROM stages s),'[]'),
    'releases',coalesce((SELECT jsonb_agg(r ORDER BY latest DESC) FROM
       (SELECT release,count(*) AS runs,max(started_at) AS latest FROM runs GROUP BY release ORDER BY latest DESC LIMIT 20) r),'[]'),
    'feeds',coalesce((SELECT jsonb_agg(f ORDER BY outcome,reason) FROM feeds f),'[]'),
    'feedClaims',coalesce((SELECT jsonb_agg(f ORDER BY outcome) FROM feed_claims f),'[]'),
    'feedProblems',coalesce((SELECT jsonb_agg(f) FROM feed_problems f),'[]'),
    'recentStageProblems',coalesce((SELECT jsonb_agg(t) FROM
       (SELECT id,stage,outcome,reason,started_at,release,operational_failures FROM runs WHERE outcome IN ('failed','deferred')
        ORDER BY started_at DESC LIMIT 50) t),'[]'),
    'feedHealth',(SELECT jsonb_build_object('registered',count(*),
        'unpolled',count(*) FILTER (WHERE state IS NULL),
        'healthy',count(*) FILTER (WHERE state='ok'),
        'failing',count(*) FILTER (WHERE state='error' AND current_reason IS DISTINCT FROM 'host_backoff'),
        'hostBackoff',count(*) FILTER (WHERE state='error' AND current_reason='host_backoff'),
        'repeatedFailures',count(*) FILTER (WHERE consecutive_failures>=3),
        'overdue',count(*) FILTER (WHERE due_at<now()-interval '15 minutes' AND lease_until IS NULL),
        'interval15Minutes',count(*) FILTER (WHERE poll_interval_minutes=15 AND state='ok'),
        'lastSuccess',max(succeeded_at)) FROM active_feeds),
    'leases',to_jsonb(leases),
    'jobs',coalesce((SELECT jsonb_agg(j ORDER BY kind,state) FROM jobs j),'[]'),
    'attempts',coalesce((SELECT jsonb_agg(a ORDER BY outcome) FROM attempts a),'[]'),
    'jobReasons',coalesce((SELECT jsonb_agg(r ORDER BY state,reason) FROM job_reasons r WHERE reason IS NOT NULL),'[]'),
    'evidenceHolds',coalesce((SELECT jsonb_agg(h ORDER BY edition_slot DESC) FROM (
        SELECT edition_slot, count(*) AS held,
               count(*) FILTER (WHERE usable=0) AS no_usable_reports,
               count(*) FILTER (WHERE usable=1) AS one_usable_report,
               count(*) FILTER (WHERE usable>=2 AND full_pages=0 AND briefs=usable) AS briefs_only,
               count(*) FILTER (WHERE usable>=2 AND full_pages>0) AS review_independence
        FROM evidence_holds GROUP BY edition_slot ORDER BY edition_slot DESC LIMIT 14) h),'[]'),
    'evidenceRecoveries',(SELECT count(*) FROM newsroom_events,bounds
        WHERE event='extractor_recovery_queued' AND occurred_at>=since AND occurred_at<now()),
    'publisherPages',coalesce((SELECT jsonb_agg(p ORDER BY reports DESC,source_id) FROM publisher_pages p),'[]'),
    'heldJobs',coalesce((SELECT jsonb_agg(j) FROM (
        SELECT key,kind,state,updated_at FROM newsroom_jobs WHERE state='held'
          AND key ~ '^writer:assign_[a-f0-9]{32}:[0-9]+$' ORDER BY updated_at DESC LIMIT 50) j),'[]'),
    'evidence',coalesce((SELECT jsonb_object_agg(result,n) FROM
        (SELECT result,count(*) n FROM retrieval GROUP BY result) e),'{}'),
    'reviews',coalesce((SELECT jsonb_agg(r ORDER BY decision) FROM
        (SELECT decision,count(*) AS reviews,count(*) FILTER (WHERE linked) AS with_call,
          count(*) FILTER (WHERE bound) AS with_context FROM reviews GROUP BY decision) r),'[]'),
    'inventory',coalesce((SELECT jsonb_agg(i ORDER BY status) FROM inventory i),'[]'),
    'editions',coalesce((SELECT jsonb_agg(p ORDER BY state) FROM plans p),'[]'),
    'recentPlans',coalesce((SELECT jsonb_agg(p ORDER BY slot DESC) FROM recent_plans p),'[]'),
    'recentPublications',coalesce((SELECT jsonb_agg(p ORDER BY scheduled_at DESC) FROM recent_publications p),'[]'),
    'publication',(SELECT jsonb_build_object('published',count(*),'lastPublished',max(published_at),
        'latestAvailable',(SELECT max(published_at) FROM editions),
        'latestSlot',(SELECT max(scheduled_at) FROM editions),
        'nonwithdrawnArticles',(SELECT count(*) FROM articles WHERE withdrawal IS NULL),
        'revisionsWithEvidence',(SELECT count(*) FROM article_revision_evidence WHERE evidence_at>=since AND evidence_at<now())) FROM published),
    'models',coalesce((SELECT jsonb_agg(m ORDER BY role,model,lifecycle,reason) FROM models m),'[]'),
    'modelDeferrals',coalesce((SELECT jsonb_agg(d ORDER BY model,role,reason_code) FROM deferrals d),'[]'),
    'httpStatuses',coalesce((SELECT jsonb_agg(h ORDER BY calls DESC,role,model,http_status) FROM statuses h),'[]'),
    'quotas',coalesce((SELECT jsonb_agg(q ORDER BY model) FROM quotas q),'[]'),
    'database',to_jsonb(database_health),
    'largestOperationalTables',coalesce((SELECT jsonb_agg(t ORDER BY bytes DESC) FROM
        (SELECT relname AS name,pg_total_relation_size(relid) AS bytes,n_live_tup AS live_rows_estimate,
            n_dead_tup AS dead_rows_estimate,last_autovacuum,last_autoanalyze
         FROM pg_stat_user_tables WHERE schemaname='public'
           AND relname IN ('feed_reports','feed_report_revisions','feed_sightings','feed_report_observations',
             'report_embeddings','discovery_clusters','discovery_cluster_snapshots','discovery_snapshot_reports',
             'source_snapshots','source_snapshot_images','media_assets','newsroom_model_calls','newsroom_assignments',
             'newsroom_drafts','newsroom_reviews','newsroom_jobs','ops_stage_runs','ops_feed_poll_attempts',
             'ops_model_deferrals','articles','editions') ORDER BY bytes DESC LIMIT 20) t),'[]')
) FROM bounds,leases,database_health;
