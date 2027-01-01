use crate::feeds::{self, DiscoveryPolicy, PollState, Report};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use reqwest::{Client, Url};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool, Row};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    time::Duration as StdDuration,
};

pub(crate) const CLUSTER_LOCK: i64 = 20541004;
const EMBEDDING_BATCH: usize = 64;
const WORK_LIMIT: i64 = 1000;
const MATCH_HOURS: i64 = 36;

fn digest(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}
fn stable_id(prefix: &str, value: &str) -> String {
    format!("{prefix}-{}", &digest(value)[..32])
}
fn registry() -> Result<String> {
    Ok(crate::runtime_config::registry()?.to_string())
}
fn stamp(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Micros, true)
}
fn embedding_input(headline: &str, summary: Option<&str>) -> String {
    match summary.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => format!("{}\n{}", headline.trim(), s),
        None => headline.trim().to_owned(),
    }
}
fn metadata(report: &Report) -> Value {
    let mut value = json!({
        "url": report.url, "sourceId": report.source_id, "publisher": report.publisher,
        "headline": report.headline, "summary": report.summary, "publishedAt": report.published_at.map(stamp),
        "section": report.section, "language": report.language, "feedUrl": report.feed_url,
        "originalUrl": report.original_url
    });
    if !report.related_links.is_empty() {
        value["relatedLinks"] = json!(report.related_links.iter().map(|link|
            json!({"publisher":link.publisher,"headline":link.headline,"url":link.url})).collect::<Vec<_>>());
    }
    value
}
fn report_record(report: &Report, seen: DateTime<Utc>) -> Value {
    let meta = metadata(report);
    let input = embedding_input(&report.headline, report.summary.as_deref());
    json!({
        "id":stable_id("report",&report.url), "url":report.url, "source_id":report.source_id,
        "publisher":report.publisher, "headline":report.headline, "summary":report.summary,
        "source_published_at":report.published_at.filter(|t| *t <= seen + Duration::minutes(5)),
        "section":report.section, "language":report.language, "original_url":report.original_url,
        "feed_url":report.feed_url, "metadata_hash":digest(&meta.to_string()),
        "embedding_input_hash":digest(&input), "embedding_allowed":report.embedding_allowed,
        "public_reuse":report.public_reuse, "synthesis_allowed":report.synthesis_allowed,
        "independence_group":report.independence_group, "syndication_group":report.syndication_group,
        "metadata":meta
    })
}
async fn sync_policies(
    db: &mut PgConnection,
    policies: &HashMap<String, DiscoveryPolicy>,
) -> Result<()> {
    let rows: Vec<Value> = policies.iter().map(|(id,p)| json!({
        "source_id":id, "publisher":p.publisher, "embedding_allowed":p.embedding_allowed, "public_reuse":p.public_reuse,
        "synthesis_allowed":p.synthesis_allowed, "independence_group":p.independence_group,
        "syndication_group":p.syndication_group
    })).collect();
    sqlx::query(
        "WITH p AS (SELECT * FROM jsonb_to_recordset($1::jsonb) AS p(source_id text, embedding_allowed boolean,
             public_reuse boolean, synthesis_allowed boolean, independence_group text, syndication_group text))
         UPDATE feed_reports f SET embedding_allowed=p.embedding_allowed, public_reuse=p.public_reuse,
             synthesis_allowed=p.synthesis_allowed, independence_group=p.independence_group,
             syndication_group=p.syndication_group, metadata_updated_at=now()
         FROM p WHERE f.source_id=p.source_id AND
             (f.embedding_allowed, f.public_reuse, f.synthesis_allowed, f.independence_group, f.syndication_group)
             IS DISTINCT FROM (p.embedding_allowed, p.public_reuse, p.synthesis_allowed, p.independence_group, p.syndication_group)"
    ).bind(json!(&rows)).execute(&mut *db).await?;
    let ids: Vec<String> = policies.keys().cloned().collect();
    sqlx::query(
        "UPDATE feed_reports SET embedding_allowed=false, public_reuse=false, synthesis_allowed=false,
             metadata_updated_at=now() WHERE source_id <> ALL($1)
             AND (embedding_allowed OR public_reuse OR synthesis_allowed)"
    ).bind(ids).execute(&mut *db).await?;
    promote_same_publisher_sightings(db, &rows).await?;
    Ok(())
}

// A canonical URL can appear on several feeds. Promote an eligible alternate from
// the same publisher when its original feed is disabled. Cross-publisher sightings
// remain in the provenance tables without transferring the URL's usage policy.
async fn promote_same_publisher_sightings(db: &mut PgConnection, policies: &[Value]) -> Result<()> {
    let rows = sqlx::query(
        "WITH p AS (SELECT * FROM jsonb_to_recordset($1::jsonb) AS p(source_id text,publisher text,
             embedding_allowed boolean,public_reuse boolean,synthesis_allowed boolean,
             independence_group text,syndication_group text))
         SELECT DISTINCT ON (f.id) f.id,p.source_id,p.publisher,p.public_reuse,p.synthesis_allowed,
             p.independence_group,p.syndication_group,s.source_published_at,v.metadata_hash,v.metadata
         FROM feed_reports f JOIN feed_sightings s ON s.report_id=f.id
         JOIN p ON p.source_id=s.source_id AND p.embedding_allowed AND lower(p.publisher)=lower(f.publisher)
         JOIN LATERAL (SELECT metadata_hash,metadata FROM feed_report_revisions
             WHERE report_id=f.id AND source_id=p.source_id ORDER BY observed_at DESC,metadata_hash LIMIT 1) v ON true
         WHERE (NOT f.embedding_allowed OR f.source_id LIKE 'bing-news-%' OR f.source_id LIKE 'google-news-%' OR f.source_id='yahoo-news')
           AND p.source_id NOT LIKE 'bing-news-%' AND p.source_id NOT LIKE 'google-news-%' AND p.source_id<>'yahoo-news'
         ORDER BY f.id,s.last_seen_at DESC NULLS LAST,p.source_id"
    ).bind(json!(policies)).fetch_all(&mut *db).await?;
    let mut replacements = Vec::new();
    for row in rows {
        let meta: Value = row.try_get("metadata")?;
        let Some(headline) = meta["headline"].as_str() else {
            continue;
        };
        let summary = meta["summary"].as_str();
        let Some(section) = meta["section"].as_str() else {
            continue;
        };
        let published: Option<DateTime<Utc>> = row.try_get("source_published_at")?;
        replacements.push(json!({"id":row.try_get::<String,_>("id")?,"source_id":row.try_get::<String,_>("source_id")?,
            "publisher":row.try_get::<String,_>("publisher")?,"headline":headline,"summary":summary,"section":section,
            "published":published,"language":meta["language"],"original_url":meta["originalUrl"],
            "metadata_hash":row.try_get::<String,_>("metadata_hash")?,
            "input_hash":digest(&embedding_input(headline,summary)),
            "public_reuse":row.try_get::<bool,_>("public_reuse")?,
            "synthesis_allowed":row.try_get::<bool,_>("synthesis_allowed")?,
            "independence_group":row.try_get::<Option<String>,_>("independence_group")?,
            "syndication_group":row.try_get::<Option<String>,_>("syndication_group")?}));
    }
    if replacements.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE feed_reports f SET source_id=i.source_id,publisher=i.publisher,headline=i.headline,summary=i.summary,
             section=i.section,source_published_at=i.published,language=i.language,original_url=i.original_url,
             metadata_hash=i.metadata_hash,embedding_input_hash=i.input_hash,embedding_allowed=true,
             public_reuse=i.public_reuse,synthesis_allowed=i.synthesis_allowed,independence_group=i.independence_group,
             syndication_group=i.syndication_group,metadata_updated_at=clock_timestamp()
         FROM jsonb_to_recordset($1::jsonb) AS i(id text,source_id text,publisher text,headline text,summary text,
             section text,published timestamptz,language text,original_url text,metadata_hash text,input_hash text,
             public_reuse boolean,synthesis_allowed boolean,independence_group text,syndication_group text)
         WHERE f.id=i.id AND (NOT f.embedding_allowed OR f.source_id LIKE 'bing-news-%'
            OR f.source_id LIKE 'google-news-%' OR f.source_id='yahoo-news')"
    ).bind(json!(replacements)).execute(db).await?;
    Ok(())
}
async fn save_reports(
    db: &mut PgConnection,
    reports: &[Report],
    seen: DateTime<Utc>,
) -> Result<u64> {
    if reports.is_empty() {
        return Ok(0);
    }
    let mut urls = HashSet::new();
    let records = json!(
        reports
            .iter()
            .filter(|r| urls.insert(&r.url))
            .map(|r| report_record(r, seen))
            .collect::<Vec<_>>()
    );
    let inserted = sqlx::query(
        "INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section,
              discovered_at,public_reuse,synthesis_allowed,metadata_hash,embedding_input_hash,metadata_updated_at,
              language,original_url,embedding_allowed,independence_group,syndication_group)
         SELECT id,url,source_id,publisher,headline,summary,source_published_at,section,$2,public_reuse,
              synthesis_allowed,metadata_hash,embedding_input_hash,$2,language,original_url,embedding_allowed,
              independence_group,syndication_group FROM jsonb_to_recordset($1::jsonb) AS i(
              id text,url text,source_id text,publisher text,headline text,summary text,source_published_at timestamptz,
              section text,public_reuse boolean,synthesis_allowed boolean,metadata_hash text,embedding_input_hash text,
              language text,original_url text,embedding_allowed boolean,independence_group text,syndication_group text)
         ON CONFLICT (url) DO NOTHING"
    ).bind(&records).bind(seen).execute(&mut *db).await?.rows_affected();
    sqlx::query(
        "UPDATE feed_reports f SET publisher=i.publisher,headline=i.headline,summary=i.summary,
              source_published_at=i.source_published_at,section=i.section,language=i.language,
              original_url=i.original_url,metadata_hash=i.metadata_hash,embedding_input_hash=i.embedding_input_hash,
              metadata_updated_at=$2,embedding_allowed=i.embedding_allowed,public_reuse=i.public_reuse,
              synthesis_allowed=i.synthesis_allowed,independence_group=i.independence_group,syndication_group=i.syndication_group
         FROM jsonb_to_recordset($1::jsonb) AS i(url text,source_id text,publisher text,headline text,summary text,
              source_published_at timestamptz,section text,language text,original_url text,metadata_hash text,
              embedding_input_hash text,embedding_allowed boolean,public_reuse boolean,synthesis_allowed boolean,
              independence_group text,syndication_group text)
         WHERE f.url=i.url AND f.source_id=i.source_id AND
              (f.metadata_hash IS DISTINCT FROM i.metadata_hash OR f.embedding_input_hash IS DISTINCT FROM i.embedding_input_hash)"
    ).bind(&records).bind(seen).execute(&mut *db).await?;
    sqlx::query(
        "INSERT INTO feed_report_revisions (report_id,source_id,metadata_hash,metadata,observed_at,first_seen_at)
         SELECT f.id,i.source_id,i.metadata_hash,i.metadata,$2,$2 FROM jsonb_to_recordset($1::jsonb)
              AS i(url text,source_id text,metadata_hash text,metadata jsonb)
         JOIN feed_reports f ON f.url=i.url
         ON CONFLICT (report_id,source_id,metadata_hash) DO UPDATE
         SET observed_at=GREATEST(feed_report_revisions.observed_at,EXCLUDED.observed_at)",
    )
    .bind(&records)
    .bind(seen)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO feed_sightings (source_id,report_id,first_seen_at,last_seen_at,source_published_at,feed_url,original_url)
         SELECT i.source_id,f.id,$2,$2,i.source_published_at,i.feed_url,i.original_url
         FROM jsonb_to_recordset($1::jsonb) AS i(url text,source_id text,source_published_at timestamptz,
              feed_url text,original_url text) JOIN feed_reports f ON f.url=i.url
         ON CONFLICT (source_id,report_id) DO UPDATE SET last_seen_at=EXCLUDED.last_seen_at,
              source_published_at=COALESCE(EXCLUDED.source_published_at,feed_sightings.source_published_at),
              feed_url=EXCLUDED.feed_url,original_url=EXCLUDED.original_url"
    ).bind(&records).bind(seen).execute(db).await?;
    Ok(inserted)
}
async fn link_google_sightings(db: &mut PgConnection) -> Result<()> {
    sqlx::query(
        "WITH latest AS MATERIALIZED (
            SELECT DISTINCT ON (report_id,source_id) report_id,source_id,metadata,observed_at
            FROM feed_report_revisions
            WHERE source_id LIKE 'google-news-%' AND observed_at>now()-interval '3 days'
              AND metadata ? 'relatedLinks'
            ORDER BY report_id,source_id,observed_at DESC,metadata_hash
         ), hints AS (
            SELECT g.source_id,g.publisher,g.headline,a.original_url,a.first_seen_at,a.last_seen_at,
                   g.source_published_at,a.feed_url
            FROM feed_reports g JOIN feed_sightings a ON a.report_id=g.id AND a.source_id=g.source_id
            WHERE g.source_id LIKE 'google-news-%' AND g.discovered_at>now()-interval '7 days'
            UNION ALL
            SELECT v.source_id,l->>'publisher',l->>'headline',l->>'url',v.observed_at,v.observed_at,
                   NULL::timestamptz,v.metadata->>'feedUrl'
            FROM latest v CROSS JOIN LATERAL jsonb_array_elements(COALESCE(v.metadata->'relatedLinks','[]'::jsonb)) l
         ), matches AS (
            SELECT DISTINCT ON (h.source_id,d.id) h.source_id,d.id,h.first_seen_at,h.last_seen_at,
                   h.source_published_at,h.feed_url,h.original_url
            FROM hints h JOIN feed_reports d
              ON regexp_replace(lower(d.publisher),'^the +','')=regexp_replace(lower(h.publisher),'^the +','')
             AND lower(d.headline)=lower(h.headline)
            WHERE d.source_id NOT LIKE 'google-news-%' AND d.source_id NOT LIKE 'bing-news-%'
              AND d.source_id<>'yahoo-news' AND h.original_url IS NOT NULL
              AND abs(extract(epoch from coalesce(h.source_published_at,h.last_seen_at)
                   - coalesce(d.source_published_at,d.discovered_at))) < 172800
            ORDER BY h.source_id,d.id,h.last_seen_at DESC
         )
         INSERT INTO feed_sightings(source_id,report_id,first_seen_at,last_seen_at,source_published_at,feed_url,original_url)
         SELECT source_id,id,first_seen_at,last_seen_at,source_published_at,feed_url,original_url FROM matches
         ON CONFLICT (source_id,report_id) DO UPDATE SET last_seen_at=GREATEST(feed_sightings.last_seen_at,EXCLUDED.last_seen_at)"
    ).execute(db).await?;
    Ok(())
}
fn next_interval(
    base: i64,
    minimum: i64,
    fetched: usize,
    added: u64,
    failures: i32,
    fixed: bool,
) -> i64 {
    if failures > 0 {
        return (base * (1_i64 << (failures - 1).clamp(0, 6))).min(1440);
    }
    if fixed {
        base
    } else if added > 0 && fetched >= 20 {
        base.min(10).max(minimum)
    } else if added == 0 {
        (base * 2).min(1440)
    } else {
        base
    }
}

pub async fn poll(pool: &PgPool, force: bool) -> Result<Value> {
    let run_id =
        crate::analytics::start(pool, "poll", if force { "manual" } else { "scheduled" }).await?;
    let result = poll_inner(pool, force, &run_id).await;
    match &result {
        Ok(value) => {
            let deferred = value["state"] == "poll_running";
            let feeds = value["feeds"].as_array().map_or(0, Vec::len);
            let failures = value["operationalFailures"].as_u64().unwrap_or(0);
            let (outcome, reason) = if deferred {
                ("deferred", Some("poll_running"))
            } else if failures > 0 {
                ("failed", Some("poll_failed"))
            } else {
                ("succeeded", None)
            };
            crate::analytics::finish(
                pool,
                &run_id,
                outcome,
                reason,
                json!({"feeds":feeds,"operationalFailures":failures}),
            )
            .await?;
            ensure!(failures == 0, "Feed polling completed with {failures} operational failures");
        }
        Err(_) => {
            let _ =
                crate::analytics::finish(pool, &run_id, "failed", Some("poll_failed"), json!({}))
                    .await;
        }
    }
    result
}

fn claim_token() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("Random source unavailable"))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

fn poll_jitter(source: &str, interval_minutes: i64) -> i64 {
    // Stable positive jitter spreads adaptive polling without violating a source minimum.
    let hash = Sha256::digest(source.as_bytes());
    let spread = (interval_minutes * 60 / 60).clamp(1, 60) as u16;
    i64::from(u16::from_be_bytes([hash[0], hash[1]]) % spread)
}

async fn current_source_matches(
    db: &mut PgConnection,
    base: &Value,
    source_id: &str,
    expected: &str,
) -> Result<bool> {
    let override_row: Option<(Value, bool)> =
        sqlx::query_as("SELECT entry,enabled FROM admin_feed_overrides WHERE source_id=$1")
            .bind(source_id)
            .fetch_optional(&mut *db)
            .await?;
    let current = match override_row {
        Some((entry, true)) => Some(entry),
        Some((_, false)) => None,
        None => base
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["id"] == source_id))
            .cloned(),
    };
    Ok(current.is_some_and(|entry| digest(&entry.to_string()) == expected))
}

async fn claim_endpoint(
    pool: &PgPool,
    sources: &[feeds::Source],
    force: bool,
    token: &str,
) -> Result<(HashSet<String>, HashMap<String, PollState>)> {
    let ids: Vec<_> = sources.iter().map(|s| s.id.clone()).collect();
    let mut tx = pool.begin().await?;
    let claims: Vec<(String, DateTime<Utc>)> = sqlx::query_as(
        "UPDATE feed_poll_jobs SET lease_token=$2,lease_until=clock_timestamp()+interval '3 minutes',
             attempt_count=attempt_count+1,updated_at=clock_timestamp()
         WHERE source_id=ANY($1) AND ($3 OR due_at<=clock_timestamp())
           AND (lease_until IS NULL OR lease_until<=clock_timestamp())
         RETURNING source_id,due_at"
    ).bind(&ids).bind(token).bind(force).fetch_all(&mut *tx).await?;
    let claimed: HashSet<_> = claims.iter().map(|(id, _)| id.clone()).collect();
    if claimed.is_empty() {
        tx.commit().await?;
        return Ok((claimed, HashMap::new()));
    }
    let claimed_ids: Vec<_> = claimed.iter().cloned().collect();
    sqlx::query(
        "UPDATE feed_poll_attempts SET outcome='expired',finished_at=clock_timestamp(),reason_code='lease_expired'
         WHERE source_id=ANY($1) AND outcome='running'"
    ).bind(&claimed_ids).execute(&mut *tx).await?;
    for (id, due) in claims {
        sqlx::query(
            "INSERT INTO feed_poll_attempts(source_id,lease_token,scheduled_at) VALUES($1,$2,$3)",
        )
        .bind(id)
        .bind(token)
        .bind(due)
        .execute(&mut *tx)
        .await?;
    }
    let mut states = HashMap::new();
    for row in sqlx::query(
        "SELECT j.source_id,h.feed_url,j.due_at AS next_poll_at,h.etag,h.last_modified
         FROM feed_poll_jobs j LEFT JOIN feed_health h ON h.source_id=j.source_id AND h.feed_url=j.feed_url
         WHERE j.source_id=ANY($1)"
    ).bind(&claimed_ids).fetch_all(&mut *tx).await? {
        states.insert(row.try_get("source_id")?, PollState {
            feed_url:row.try_get("feed_url")?, next_poll_at:row.try_get("next_poll_at")?,
            etag:row.try_get("etag")?, last_modified:row.try_get("last_modified")?,
        });
    }
    tx.commit().await?;
    Ok((claimed, states))
}

fn poll_delay(source: &str, minutes: i64, fixed: bool, code: Option<&str>, retry: Option<i64>) -> i64 {
    if code == Some("host_backoff") {
        // No request was sent. Resume after the shared host deadline, spreading
        // the waiting endpoints over two scans instead of retrying all at once.
        return retry.unwrap_or(30).max(30) + poll_jitter(source, 60);
    }
    let jitter = if fixed { 0 } else { poll_jitter(source, minutes) };
    (minutes * 60 + jitter).max(retry.unwrap_or(0))
}

async fn save_poll_result(
    pool: &PgPool,
    outcome: feeds::PollResult,
    token: &str,
    run_id: &str,
    base: &Value,
    expected: &HashMap<String, String>,
    states: &HashMap<String, PollState>,
) -> Result<Value> {
    let mut tx = pool.begin().await?;
    // Administration changes feed policy while holding the publication lock.
    // Check the current source again before accepting any fetched material.
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(crate::LOCK_ID)
        .execute(&mut *tx)
        .await?;
    let leased: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM feed_poll_jobs WHERE source_id=$1 AND lease_token=$2 AND lease_until>clock_timestamp() FOR UPDATE)"
    ).bind(&outcome.source_id).bind(token).fetch_one(&mut *tx).await?;
    if !leased {
        return Ok(json!({"id":outcome.source_id,"status":"lease_expired"}));
    }
    let expected_hash = expected
        .get(&outcome.source_id)
        .context("Missing feed policy fingerprint")?;
    if !current_source_matches(&mut tx, base, &outcome.source_id, expected_hash).await? {
        sqlx::query(
            "UPDATE feed_poll_attempts SET outcome='superseded',finished_at=clock_timestamp(),reason_code='policy_changed'
             WHERE source_id=$1 AND lease_token=$2 AND outcome='running'"
        ).bind(&outcome.source_id).bind(token).execute(&mut *tx).await?;
        sqlx::query("UPDATE feed_poll_jobs SET lease_token=NULL,lease_until=NULL,due_at=clock_timestamp(),updated_at=clock_timestamp()
                     WHERE source_id=$1 AND lease_token=$2")
            .bind(&outcome.source_id).bind(token).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(json!({"id":outcome.source_id,"status":"superseded"}));
    }
    let attempt: String = sqlx::query_scalar(
        "SELECT id::text FROM feed_poll_attempts WHERE source_id=$1 AND lease_token=$2 AND outcome='running'"
    ).bind(&outcome.source_id).bind(token).fetch_one(&mut *tx).await?;
    let prior: i32 = sqlx::query_scalar(
        "SELECT consecutive_failures FROM feed_health WHERE source_id=$1 AND feed_url=$2",
    )
    .bind(&outcome.source_id)
    .bind(&outcome.feed_url)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(0);
    let (status, count, added, failures) = match outcome.result {
        Ok(Some(reports)) => {
            let added = save_reports(&mut tx, &reports, outcome.completed_at).await?;
            let mut seen = HashSet::new();
            let observations: Vec<_> = reports.iter().filter(|r| seen.insert(&r.url)).map(|report| {
                let record = report_record(report, outcome.completed_at);
                json!({"url":report.url,"source_id":report.source_id,"metadata_hash":record["metadata_hash"],
                    "source_published_at":record["source_published_at"]})
            }).collect();
            sqlx::query(
                "INSERT INTO feed_report_observations(attempt_id,report_id,source_id,metadata_hash,observed_at,source_published_at)
                 SELECT $1::uuid,f.id,i.source_id,i.metadata_hash,$3,i.source_published_at
                 FROM jsonb_to_recordset($2::jsonb) AS i(url text,source_id text,metadata_hash text,source_published_at timestamptz)
                 JOIN feed_reports f ON f.url=i.url ON CONFLICT DO NOTHING"
            ).bind(&attempt).bind(json!(observations)).bind(outcome.completed_at).execute(&mut *tx).await?;
            ("modified", reports.len(), added, 0)
        }
        Ok(None) => ("not_modified", 0, 0, 0),
        Err(_) if outcome.error_code == Some("host_backoff") => ("error", 0, 0, prior),
        Err(_) => ("error", 0, 0, prior.saturating_add(1).min(20)),
    };
    let fixed = crate::runtime_config::setting("RED_LETTER_FEED_FIXED_INTERVAL")
        .is_some_and(|v| v == "true");
    let interval = next_interval(
        outcome.poll_minutes,
        outcome.min_poll_minutes,
        count,
        added,
        failures,
        fixed,
    );
    let delay = poll_delay(
        &outcome.source_id,
        interval,
        fixed,
        outcome.error_code,
        outcome.retry_after_seconds,
    );
    let next = outcome.completed_at + Duration::seconds(delay);
    crate::analytics::record_poll(
        &mut tx,
        crate::analytics::PollObservation {
            run_id,
            source_id: &outcome.source_id,
            scheduled_at: states.get(&outcome.source_id).and_then(|s| s.next_poll_at),
            started_at: outcome.attempted_at,
            finished_at: outcome.completed_at,
            outcome: status,
            reason: outcome.error_code,
            fetched_count: (status == "modified").then_some(count as i32),
            inserted_count: added as i32,
            next_poll_at: next,
        },
    )
    .await?;
    sqlx::query(
        "INSERT INTO feed_health(source_id,attempted_at,succeeded_at,report_count,new_count,state,error_code,
             last_error_at,last_item_limit_at,feed_url,next_poll_at,poll_interval_minutes,consecutive_failures,
             etag,last_modified,last_status)
         VALUES($1,$2,CASE WHEN $3<>'error' THEN $4 END,$5,$6,CASE WHEN $3='error' THEN 'error' ELSE 'ok' END,
             $7,CASE WHEN $3='error' THEN $4 END,CASE WHEN $5=100 THEN $4 END,$8,$9,$10,$11,$12,$13,$3)
         ON CONFLICT(source_id) DO UPDATE SET attempted_at=EXCLUDED.attempted_at,
             succeeded_at=COALESCE(EXCLUDED.succeeded_at,feed_health.succeeded_at),
             report_count=CASE WHEN EXCLUDED.last_status='modified' THEN EXCLUDED.report_count ELSE feed_health.report_count END,
             new_count=EXCLUDED.new_count,state=EXCLUDED.state,error_code=EXCLUDED.error_code,
             last_error_at=COALESCE(EXCLUDED.last_error_at,feed_health.last_error_at),
             last_item_limit_at=COALESCE(EXCLUDED.last_item_limit_at,feed_health.last_item_limit_at),
             feed_url=EXCLUDED.feed_url,next_poll_at=EXCLUDED.next_poll_at,poll_interval_minutes=EXCLUDED.poll_interval_minutes,
             consecutive_failures=EXCLUDED.consecutive_failures,
             etag=CASE WHEN EXCLUDED.last_status='error' THEN CASE WHEN feed_health.feed_url=EXCLUDED.feed_url THEN feed_health.etag END ELSE EXCLUDED.etag END,
             last_modified=CASE WHEN EXCLUDED.last_status='error' THEN CASE WHEN feed_health.feed_url=EXCLUDED.feed_url THEN feed_health.last_modified END ELSE EXCLUDED.last_modified END,
             last_status=EXCLUDED.last_status"
    ).bind(&outcome.source_id).bind(outcome.attempted_at).bind(status).bind(outcome.completed_at)
        .bind(count as i32).bind(added as i32).bind(outcome.error_code).bind(&outcome.feed_url)
        .bind(next).bind(((delay+59)/60) as i32).bind(failures).bind(outcome.etag).bind(outcome.last_modified)
        .execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE feed_poll_attempts SET outcome=$3,finished_at=clock_timestamp(),reason_code=$4
         WHERE source_id=$1 AND lease_token=$2 AND outcome='running'",
    )
    .bind(&outcome.source_id)
    .bind(token)
    .bind(status)
    .bind(outcome.error_code)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE feed_poll_jobs SET due_at=$3,lease_token=NULL,lease_until=NULL,updated_at=clock_timestamp()
         WHERE source_id=$1 AND lease_token=$2"
    ).bind(&outcome.source_id).bind(token).bind(next).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(
        json!({"id":outcome.source_id,"status":status,"fetched":count,"new":added,
        "nextPollAt":stamp(next),"errorCode":outcome.error_code}),
    )
}

async fn poll_endpoint(
    pool: PgPool,
    client: Client,
    sources: Vec<feeds::Source>,
    force: bool,
    run_id: String,
    base: std::sync::Arc<Value>,
    expected: std::sync::Arc<HashMap<String, String>>,
) -> Result<Vec<Value>> {
    let token = claim_token()?;
    let (claimed, states) = claim_endpoint(&pool, &sources, force, &token).await?;
    if claimed.is_empty() {
        return Ok(Vec::new());
    }
    let sources: Vec<_> = sources
        .into_iter()
        .filter(|s| claimed.contains(&s.id))
        .collect();
    let results = feeds::fetch_endpoint(&pool, &client, sources, &states).await?;
    let mut outcomes = Vec::new();
    for result in results {
        let id = result.source_id.clone();
        match save_poll_result(&pool, result, &token, &run_id, &base, &expected, &states).await {
            Ok(outcome) => outcomes.push(outcome),
            Err(error) => {
                eprintln!("Feed {id} persistence failed: {error:#}");
                outcomes.push(json!({"id":id,"status":"persist_error"}));
            }
        }
    }
    Ok(outcomes)
}

async fn poll_inner(pool: &PgPool, force: bool, run_id: &str) -> Result<Value> {
    let base = std::sync::Arc::new(crate::runtime_config::base_registry()?);
    let mut db = pool.acquire().await?;
    let overrides = crate::runtime_config::overrides(&mut db).await?;
    let registry = crate::runtime_config::merge_registry(&base, &overrides, false)?;
    drop(db);
    let sources = feeds::scheduled_sources(&registry.to_string())?;
    let expected: HashMap<String, String> = registry
        .as_array()
        .context("Invalid feed registry")?
        .iter()
        .filter_map(|e| {
            e["id"]
                .as_str()
                .map(|id| (id.to_owned(), digest(&e.to_string())))
        })
        .collect();
    let expected = std::sync::Arc::new(expected);
    let jobs: Vec<_> = sources
        .iter()
        .map(|s| json!({"id":s.id,"url":s.url.as_str(),"minutes":s.poll_minutes}))
        .collect();
    // Bring successful schedules forward when a configured interval is shortened.
    // Preserve failure backoff and explicit Retry-After delays. Spread overdue
    // registrations across the new interval to avoid a rollout burst.
    sqlx::query(
        "UPDATE feed_poll_jobs j SET due_at=LEAST(j.due_at,GREATEST(
             h.attempted_at+i.minutes*interval '1 minute',
             clock_timestamp()+((hashtext(j.source_id)::bigint & 2147483647) % (i.minutes*60))*interval '1 second')),
             updated_at=clock_timestamp()
         FROM jsonb_to_recordset($1::jsonb) AS i(id text,url text,minutes bigint), feed_health h
         WHERE j.source_id=i.id AND h.source_id=i.id AND j.feed_url=i.url AND h.feed_url=i.url
           AND j.lease_token IS NULL AND h.state='ok' AND h.poll_interval_minutes>i.minutes
           AND h.next_poll_at<=h.attempted_at+(h.poll_interval_minutes+1)*interval '1 minute'
           AND j.due_at>clock_timestamp()+i.minutes*interval '1 minute'"
    ).bind(json!(&jobs)).execute(pool).await?;
    sqlx::query(
        "INSERT INTO feed_poll_jobs(source_id,feed_url,due_at)
         SELECT i.id,i.url,COALESCE(h.next_poll_at,clock_timestamp())
         FROM jsonb_to_recordset($1::jsonb) AS i(id text,url text)
         LEFT JOIN feed_health h ON h.source_id=i.id AND h.feed_url=i.url
         ON CONFLICT(source_id) DO UPDATE SET feed_url=EXCLUDED.feed_url,due_at=clock_timestamp(),
             lease_token=NULL,lease_until=NULL,updated_at=clock_timestamp()
         WHERE feed_poll_jobs.feed_url<>EXCLUDED.feed_url",
    )
    .bind(json!(jobs))
    .execute(pool)
    .await?;
    let due: HashSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT source_id FROM feed_poll_jobs WHERE ($1 OR due_at<=clock_timestamp())
         AND (lease_until IS NULL OR lease_until<=clock_timestamp())",
    )
    .bind(force)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let mut groups: std::collections::BTreeMap<String, Vec<feeds::Source>> = Default::default();
    for source in sources.into_iter().filter(|s| due.contains(&s.id)) {
        groups
            .entry(source.url.to_string())
            .or_default()
            .push(source);
    }
    let client = Client::builder()
        .user_agent("Red Letter RSS reader")
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(StdDuration::from_secs(6))
        .timeout(StdDuration::from_secs(15))
        .build()?;
    let mut groups = groups.into_values();
    let mut tasks = tokio::task::JoinSet::new();
    let mut outcomes = Vec::new();
    let mut operational_failures = 0;
    loop {
        while tasks.len() < 6 {
            let Some(sources) = groups.next() else { break };
            tasks.spawn(poll_endpoint(
                pool.clone(),
                client.clone(),
                sources,
                force,
                run_id.to_owned(),
                base.clone(),
                expected.clone(),
            ));
        }
        let Some(result) = tasks.join_next().await else {
            break;
        };
        match result {
            Ok(Ok(mut rows)) => {
                operational_failures += rows.iter().filter(|row| matches!(
                    row["status"].as_str(), Some("persist_error" | "lease_expired"))).count();
                outcomes.append(&mut rows);
            }
            Ok(Err(error)) => {
                operational_failures += 1;
                eprintln!("Feed endpoint failed: {error:#}");
            }
            Err(error) => {
                operational_failures += 1;
                eprintln!("Feed endpoint task failed: {error}");
            }
        }
    }
    outcomes.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    // Correlation is best effort and cannot roll back successful feed commits.
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL statement_timeout='30s'")
        .execute(&mut *tx)
        .await?;
    match link_google_sightings(&mut tx).await {
        Ok(()) => {
            if let Err(error) = tx.commit().await {
                eprintln!("Feed correlation commit failed: {error}");
            }
        }
        Err(error) => {
            eprintln!("Feed correlation deferred: {error:#}");
        }
    }
    Ok(json!({"state":"complete","runId":run_id,"feeds":outcomes,"operationalFailures":operational_failures}))
}

async fn backfill_metadata(
    db: &mut PgConnection,
    policies: &HashMap<String, DiscoveryPolicy>,
) -> Result<()> {
    let rows = sqlx::query(
        "SELECT id,url,source_id,publisher,headline,summary,source_published_at,section,discovered_at,language,original_url
         FROM feed_reports WHERE metadata_hash IS NULL OR embedding_input_hash IS NULL
         ORDER BY discovered_at DESC LIMIT 1000"
    ).fetch_all(&mut *db).await?;
    let mut records = Vec::new();
    for row in rows {
        let source_id: String = row.try_get("source_id")?;
        let url: String = row.try_get("url")?;
        let policy = policies.get(&source_id);
        let report = Report {
            publisher: row.try_get("publisher")?,
            url: url.clone(),
            headline: row.try_get("headline")?,
            summary: row.try_get("summary")?,
            published_at: row.try_get("source_published_at")?,
            section: row.try_get("section")?,
            source_id,
            public_reuse: policy.is_some_and(|p| p.public_reuse),
            synthesis_allowed: policy.is_some_and(|p| p.synthesis_allowed),
            feed_url: policy.map(|p| p.feed_url.clone()).unwrap_or_default(),
            original_url: row
                .try_get::<Option<String>, _>("original_url")?
                .unwrap_or(url),
            language: row.try_get("language")?,
            embedding_allowed: policy.is_some_and(|p| p.embedding_allowed),
            independence_group: policy.and_then(|p| p.independence_group.clone()),
            syndication_group: policy.and_then(|p| p.syndication_group.clone()),
            related_links: Vec::new(),
        };
        let seen: DateTime<Utc> = row.try_get("discovered_at")?;
        let mut record = report_record(&report, seen);
        record["id"] = json!(row.try_get::<String, _>("id")?);
        record["seen"] = json!(seen);
        records.push(record);
    }
    if records.is_empty() {
        return Ok(());
    }
    let records = json!(records);
    sqlx::query(
        "UPDATE feed_reports f SET metadata_hash=i.metadata_hash,embedding_input_hash=i.embedding_input_hash,
             metadata_updated_at=now(),original_url=i.original_url,embedding_allowed=i.embedding_allowed,
             public_reuse=i.public_reuse,synthesis_allowed=i.synthesis_allowed,independence_group=i.independence_group,
             syndication_group=i.syndication_group
         FROM jsonb_to_recordset($1::jsonb) AS i(id text,metadata_hash text,embedding_input_hash text,
             original_url text,embedding_allowed boolean,public_reuse boolean,synthesis_allowed boolean,
             independence_group text,syndication_group text)
         WHERE f.id=i.id AND (f.metadata_hash IS NULL OR f.embedding_input_hash IS NULL)"
    ).bind(&records).execute(&mut *db).await?;
    sqlx::query(
        "INSERT INTO feed_report_revisions(report_id,source_id,metadata_hash,metadata,observed_at,first_seen_at)
         SELECT id,source_id,metadata_hash,metadata,seen,seen FROM jsonb_to_recordset($1::jsonb)
             AS i(id text,source_id text,metadata_hash text,metadata jsonb,seen timestamptz)
         ON CONFLICT DO NOTHING",
    )
    .bind(records)
    .execute(db)
    .await?;
    Ok(())
}

const LOCAL_EMBEDDING: &str = "local/minilm-l6-v2";

enum EmbeddingBackend {
    Local,
    Remote {
        url: Url,
        model: String,
        key: Option<String>,
    },
}

struct EmbeddingConfig {
    backend: EmbeddingBackend,
    model_key: String,
}

impl EmbeddingConfig {
    fn from_env() -> Result<Option<Self>> {
        crate::runtime_config::read_provider_settings(|get, credential| {
            let url = get("RED_LETTER_EMBEDDING_URL");
            let model = get("RED_LETTER_EMBEDDING_MODEL");
            if model.as_deref() == Some(LOCAL_EMBEDDING) {
                return Ok(Some(Self {
                    backend: EmbeddingBackend::Local,
                    model_key: format!(
                        "{LOCAL_EMBEDDING}@1110a243fdf4-int8-{}",
                        std::env::consts::ARCH
                    ),
                }));
            }
            if url.is_none() && model.is_none() {
                return Ok(None);
            }
            let url = url.context("RED_LETTER_EMBEDDING_URL is required")?;
            let key = credential("RED_LETTER_EMBEDDING_KEY", &url)?.into_option();
            Ok(Some(Self::parse(
                &url,
                &model.context("RED_LETTER_EMBEDDING_MODEL is required")?,
                get("RED_LETTER_EMBEDDING_VERSION").as_deref(),
                key.as_deref(),
                get("RED_LETTER_EMBEDDING_ALLOW_HTTP").as_deref() == Some("1"),
            )?))
        })
    }

    fn is_local(&self) -> bool {
        matches!(self.backend, EmbeddingBackend::Local)
    }
    fn parse(
        url: &str,
        model: &str,
        version: Option<&str>,
        key: Option<&str>,
        allow_http: bool,
    ) -> Result<Self> {
        let mut url = Url::parse(url.trim()).context("Invalid embedding endpoint")?;
        let model = model.trim().to_owned();
        let key = key
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        ensure!(model.len() <= 200, "Embedding model name is too long");
        ensure!(!model.is_empty(), "Embedding model name is required");
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        ensure!(
            (url.scheme() == "https"
                || url.scheme() == "http" && key.is_none() && (local || allow_http))
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Embedding endpoint must use HTTPS or explicitly enabled keyless HTTP"
        );
        let path = url.path().trim_end_matches('/');
        let path = if path.ends_with("/embeddings") {
            path.to_owned()
        } else {
            format!("{path}/embeddings")
        };
        url.set_path(&path);
        let version = version
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&model);
        ensure!(
            !version.is_empty() && version.len() <= 200,
            "Embedding version is invalid"
        );
        let endpoint = digest(url.as_str());
        let model_key = format!("{}@{}:{}", model, version, &endpoint[..12]);
        Ok(Self {
            backend: EmbeddingBackend::Remote { url, model, key },
            model_key,
        })
    }
    async fn embed(&self, client: &Client, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let body = match &self.backend {
            EmbeddingBackend::Local => local_embedding(texts).await?,
            EmbeddingBackend::Remote { url, model, key } => {
                remote_embedding(client, url, model, key.as_deref(), texts).await?
            }
        };
        let data = body["data"]
            .as_array()
            .context("Embedding response requires data")?;
        ensure!(
            data.len() == texts.len(),
            "Embedding count does not match input count"
        );
        let mut vectors = vec![None; texts.len()];
        let mut dimension = None;
        for item in data {
            let index = item["index"]
                .as_u64()
                .context("Embedding index is missing")? as usize;
            ensure!(
                index < texts.len() && vectors[index].is_none(),
                "Invalid embedding index"
            );
            let values = item["embedding"]
                .as_array()
                .context("Embedding vector is missing")?;
            ensure!(
                !values.is_empty() && values.len() <= 16000,
                "Invalid embedding dimension"
            );
            ensure!(
                dimension.is_none_or(|n| n == values.len()),
                "Inconsistent embedding dimensions"
            );
            dimension = Some(values.len());
            vectors[index] = Some(parse_vector(values)?);
        }
        vectors
            .into_iter()
            .map(|v| v.context("Missing embedding index"))
            .collect()
    }
}

async fn remote_embedding(
    client: &Client,
    url: &Url,
    model: &str,
    key: Option<&str>,
    texts: &[String],
) -> Result<Value> {
    let mut request = client
        .post(url.clone())
        .json(&json!({"model":model,"input":texts}));
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let mut response = request
        .send()
        .await
        .context("Embedding request failed")?
        .error_for_status()
        .context("Embedding endpoint returned an error")?;
    const MAX_RESPONSE: usize = 16 * 1024 * 1024;
    ensure!(
        response
            .content_length()
            .is_none_or(|n| n <= MAX_RESPONSE as u64),
        "Embedding response too large"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            chunk.len() <= MAX_RESPONSE - bytes.len(),
            "Embedding response too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).context("Invalid embedding response")
}

async fn local_embedding(texts: &[String]) -> Result<Value> {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;
    use tokio::process::Command;
    let input = serde_json::to_vec(texts)?;
    tokio::time::timeout(StdDuration::from_secs(120), async {
        let mut child = Command::new("/opt/red-letter/embeddings/venv/bin/python")
            .arg("/opt/red-letter/embeddings/worker.py")
            .env_clear()
            .env("OMP_NUM_THREADS", "1")
            .env("OPENBLAS_NUM_THREADS", "1")
            .env("TOKENIZERS_PARALLELISM", "false")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("Start local embedding model")?;
        let mut stdin = child.stdin.take().context("Open local embedding input")?;
        stdin.write_all(&input).await?;
        drop(stdin);
        let output = child.wait_with_output().await?;
        ensure!(output.status.success(), "Local embedding model failed");
        ensure!(
            output.stdout.len() <= 1024 * 1024,
            "Local embedding response exceeds its limit"
        );
        serde_json::from_slice(&output.stdout).context("Invalid local embedding response")
    })
    .await
    .context("Local embedding model timed out")?
}

fn parse_vector(values: &[Value]) -> Result<Vec<f32>> {
    ensure!(
        !values.is_empty() && values.len() <= 16000,
        "Invalid embedding dimension"
    );
    let mut vector = Vec::with_capacity(values.len());
    let mut norm = 0_f64;
    for value in values {
        let v = value
            .as_f64()
            .context("Embedding contains a nonnumeric value")? as f32;
        ensure!(v.is_finite(), "Embedding contains a nonfinite value");
        norm += (v as f64) * (v as f64);
        vector.push(v);
    }
    ensure!(
        norm > 0.0 && norm.is_finite(),
        "Embedding vector has invalid norm"
    );
    Ok(vector)
}

fn validate_model_dimensions(previous: Option<i32>, current: usize) -> Result<()> {
    ensure!(
        previous.is_none_or(|n| n as usize == current),
        "Embedding dimensions changed for this model. Set a new RED_LETTER_EMBEDDING_VERSION"
    );
    Ok(())
}

async fn renew_embedding_lease(db: &mut PgConnection, token: &str) -> Result<()> {
    let changed = sqlx::query(
        "UPDATE discovery_work_leases SET expires_at=clock_timestamp()+interval '10 minutes'
         WHERE kind='embedding' AND token=$1 AND expires_at>clock_timestamp()",
    )
    .bind(token)
    .execute(db)
    .await?
    .rows_affected();
    ensure!(changed == 1, "Embedding lease expired");
    Ok(())
}

async fn embed_pending(pool: &PgPool, config: &EmbeddingConfig, token: &str) -> Result<usize> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(StdDuration::from_secs(10))
        .timeout(StdDuration::from_secs(60))
        .build()?;
    let pending = sqlx::query(
        "SELECT f.embedding_input_hash, f.headline, f.summary, max(COALESCE(f.metadata_updated_at,f.discovered_at)) AS activity
         FROM feed_reports f WHERE f.embedding_allowed AND f.embedding_input_hash IS NOT NULL
           AND COALESCE(f.metadata_updated_at,f.discovered_at) > now() - interval '7 days'
           AND NOT EXISTS (SELECT 1 FROM report_embeddings e WHERE e.input_hash=f.embedding_input_hash AND e.model=$1)
         GROUP BY f.embedding_input_hash,f.headline,f.summary ORDER BY activity DESC LIMIT $2"
    ).bind(&config.model_key).bind(256_i64).fetch_all(pool).await?;
    // The embedding lease serializes writers without holding a transaction
    // over a model request. Check existing dimensions before accepting vectors.
    let dimensions: (Option<i32>, Option<i32>) = sqlx::query_as(
        "SELECT min(dimensions),max(dimensions) FROM report_embeddings WHERE model=$1",
    )
    .bind(&config.model_key)
    .fetch_one(pool)
    .await?;
    ensure!(
        dimensions.0 == dimensions.1,
        "Stored embedding dimensions differ for this model"
    );
    let mut model_dimensions = dimensions.0;
    let mut completed = 0;
    for batch in pending.chunks(EMBEDDING_BATCH) {
        {
            let mut db = pool.acquire().await?;
            renew_embedding_lease(&mut db, token).await?;
        }
        let mut hashes = Vec::new();
        let mut texts = Vec::new();
        for row in batch {
            let hash: String = row.try_get("embedding_input_hash")?;
            let headline: String = row.try_get("headline")?;
            let summary: Option<String> = row.try_get("summary")?;
            let text = embedding_input(&headline, summary.as_deref());
            ensure!(
                digest(&text) == hash,
                "Stored embedding input hash does not match metadata"
            );
            hashes.push(hash);
            texts.push(text);
        }
        let vectors = config.embed(&client, &texts).await?;
        let batch_dimensions = vectors.first().context("Empty embedding batch")?.len();
        validate_model_dimensions(model_dimensions, batch_dimensions)?;
        model_dimensions = Some(batch_dimensions as i32);
        let mut tx = pool.begin().await?;
        renew_embedding_lease(&mut tx, token).await?;
        for ((hash, text), vector) in hashes.iter().zip(&texts).zip(vectors) {
            let dimensions = vector.len();
            let vector = serde_json::to_string(&vector)?;
            sqlx::query(
                "INSERT INTO report_embeddings(input_hash,model,input_text,dimensions,embedding)
                 VALUES($1,$2,$3,$4,CAST($5 AS vector)) ON CONFLICT DO NOTHING",
            )
            .bind(hash)
            .bind(&config.model_key)
            .bind(text)
            .bind(dimensions as i32)
            .bind(vector)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        completed += batch.len();
    }
    Ok(completed)
}

#[derive(Clone, Debug)]
struct Story {
    id: String,
    source_id: String,
    publisher: String,
    url: String,
    headline: String,
    summary: Option<String>,
    published: Option<DateTime<Utc>>,
    discovered: DateTime<Utc>,
    section: String,
    language: Option<String>,
    original_url: Option<String>,
    metadata_hash: String,
    input_hash: Option<String>,
    embedding_allowed: bool,
    public_reuse: bool,
    synthesis_allowed: bool,
    independence_group: Option<String>,
    syndication_group: Option<String>,
}
impl Story {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            source_id: row.try_get("source_id")?,
            publisher: row.try_get("publisher")?,
            url: row.try_get("url")?,
            headline: row.try_get("headline")?,
            summary: row.try_get("summary")?,
            published: row.try_get("source_published_at")?,
            discovered: row.try_get("discovered_at")?,
            section: row.try_get("section")?,
            language: row.try_get("language")?,
            original_url: row.try_get("original_url")?,
            metadata_hash: row.try_get("metadata_hash")?,
            input_hash: row.try_get("embedding_input_hash")?,
            embedding_allowed: row.try_get("embedding_allowed")?,
            public_reuse: row.try_get("public_reuse")?,
            synthesis_allowed: row.try_get("synthesis_allowed")?,
            independence_group: row.try_get("independence_group")?,
            syndication_group: row.try_get("syndication_group")?,
        })
    }
    fn time(&self) -> DateTime<Utc> {
        self.published.unwrap_or(self.discovered)
    }
    fn editor_json(&self) -> Value {
        json!({"id":self.id,"sourceId":self.source_id,"publisher":self.publisher,"url":self.url,
            "headline":self.headline,"summary":self.summary,"publishedAt":self.published.map(stamp),
            "discoveredAt":stamp(self.discovered),"section":self.section,"language":self.language,
            "originalUrl":self.original_url,"embeddingAllowed":self.embedding_allowed,
            "publicReuse":self.public_reuse,"synthesisAllowed":self.synthesis_allowed,
            "independenceGroup":self.independence_group,"syndicationGroup":self.syndication_group})
    }
}

fn tokens(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| {
            s.chars().count() >= 3
                && !matches!(
                    *s,
                    "the"
                        | "and"
                        | "for"
                        | "with"
                        | "after"
                        | "from"
                        | "into"
                        | "over"
                        | "this"
                        | "that"
                        | "has"
                        | "have"
                        | "are"
                        | "was"
                        | "were"
                        | "will"
                        | "its"
                        | "his"
                        | "her"
                        | "their"
                        | "says"
                        | "said"
                        | "new"
                        | "news"
                        | "latest"
                        | "live"
                        | "update"
                        | "updates"
                        | "report"
                        | "reports"
                        | "today"
                        | "more"
                        | "about"
                        | "amid"
                        | "during"
                        | "what"
                        | "when"
                        | "how"
                        | "why"
                        | "than"
                        | "could"
                        | "would"
                        | "also"
                )
        })
        .map(str::to_owned)
        .collect()
}
fn numbers(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_numeric())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
fn locations(words: &BTreeSet<String>) -> BTreeSet<&'static str> {
    const PLACES: &[(&str, &str)] = &[
        ("india", "india"),
        ("delhi", "india"),
        ("mumbai", "india"),
        ("bengaluru", "india"),
        ("kolkata", "india"),
        ("pakistan", "pakistan"),
        ("islamabad", "pakistan"),
        ("china", "china"),
        ("beijing", "china"),
        ("taiwan", "taiwan"),
        ("ukraine", "ukraine"),
        ("kyiv", "ukraine"),
        ("russia", "russia"),
        ("moscow", "russia"),
        ("israel", "israel"),
        ("gaza", "gaza"),
        ("palestine", "gaza"),
        ("iran", "iran"),
        ("tehran", "iran"),
        ("america", "us"),
        ("american", "us"),
        ("washington", "us"),
        ("california", "us"),
        ("london", "uk"),
        ("britain", "uk"),
        ("british", "uk"),
        ("england", "uk"),
        ("france", "france"),
        ("paris", "france"),
        ("germany", "germany"),
        ("berlin", "germany"),
        ("japan", "japan"),
        ("tokyo", "japan"),
        ("canada", "canada"),
        ("australia", "australia"),
        ("brazil", "brazil"),
        ("mexico", "mexico"),
        ("sudan", "sudan"),
        ("syria", "syria"),
        ("turkey", "turkey"),
        ("turkiye", "turkey"),
    ];
    PLACES
        .iter()
        .filter_map(|(word, place)| words.contains(*word).then_some(*place))
        .collect()
}
fn development(words: &BTreeSet<String>) -> BTreeSet<&'static str> {
    const ACTIONS: &[(&str, &str)] = &[
        ("approve", "approve"),
        ("approved", "approve"),
        ("approves", "approve"),
        ("passes", "approve"),
        ("passed", "approve"),
        ("reject", "reject"),
        ("rejected", "reject"),
        ("rejects", "reject"),
        ("vetoes", "reject"),
        ("blocked", "reject"),
        ("resign", "resign"),
        ("resigns", "resign"),
        ("resigned", "resign"),
        ("resignation", "resign"),
        ("arrest", "arrest"),
        ("arrests", "arrest"),
        ("arrested", "arrest"),
        ("charged", "charge"),
        ("charges", "charge"),
        ("acquitted", "acquit"),
        ("convicted", "convict"),
        ("sentenced", "sentence"),
        ("cuts", "fall"),
        ("cut", "fall"),
        ("falls", "fall"),
        ("fell", "fall"),
        ("drops", "fall"),
        ("lowered", "fall"),
        ("raises", "rise"),
        ("raised", "rise"),
        ("rises", "rise"),
        ("rose", "rise"),
        ("hikes", "rise"),
        ("increases", "rise"),
        ("wins", "win"),
        ("won", "win"),
        ("loses", "lose"),
        ("lost", "lose"),
        ("launches", "launch"),
        ("launched", "launch"),
        ("suspends", "suspend"),
        ("suspended", "suspend"),
    ];
    ACTIONS
        .iter()
        .filter_map(|(word, kind)| words.contains(*word).then_some(*kind))
        .collect()
}
fn same_event(a: &Story, b: &Story, similarity: f64, threshold: f64) -> bool {
    if !similarity.is_finite()
        || similarity < threshold
        || (a.time() - b.time()).abs() > Duration::hours(MATCH_HOURS)
    {
        return false;
    }
    let left = tokens(&a.headline);
    let right = tokens(&b.headline);
    let n1 = numbers(&a.headline);
    let n2 = numbers(&b.headline);
    if !n1.is_empty() && !n2.is_empty() && n1 != n2 {
        return false;
    }
    let l1 = locations(&left);
    let l2 = locations(&right);
    if !l1.is_empty() && !l2.is_empty() && l1.is_disjoint(&l2) {
        return false;
    }
    let d1 = development(&left);
    let d2 = development(&right);
    if !d1.is_empty() && !d2.is_empty() && d1.is_disjoint(&d2) {
        return false;
    }
    let recurring = [
        "daily",
        "weekly",
        "forecast",
        "stocks",
        "markets",
        "score",
        "standings",
        "briefing",
        "roundup",
    ];
    if recurring
        .iter()
        .any(|word| left.contains(*word) || right.contains(*word))
        && a.time().date_naive() != b.time().date_naive()
    {
        return false;
    }
    let days = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    let day_a: BTreeSet<_> = days.iter().filter(|d| left.contains(**d)).collect();
    let day_b: BTreeSet<_> = days.iter().filter(|d| right.contains(**d)).collect();
    if !day_a.is_empty() && !day_b.is_empty() && day_a.is_disjoint(&day_b) {
        return false;
    }
    // Metadata must share concrete context as well as semantic similarity.
    let overlap = left.intersection(&right).count();
    let shared_summary = match (&a.summary, &b.summary) {
        (Some(left), Some(right)) => tokens(left).intersection(&tokens(right)).count(),
        _ => 0,
    };
    overlap >= 2
        || (overlap >= 1 && similarity >= threshold.max(0.76) && shared_summary >= 3)
        || (similarity >= 0.95 && overlap >= 1 && (!l1.is_empty() && !l1.is_disjoint(&l2)))
}

fn syndicated(a: &Story, b: &Story) -> bool {
    if let (Some(x), Some(y)) = (&a.syndication_group, &b.syndication_group) {
        if x.eq_ignore_ascii_case(y) {
            return true;
        }
    }
    let x = tokens(&a.headline);
    let y = tokens(&b.headline);
    if x.len() >= 4 && x == y {
        return true;
    }
    let overlap = x.intersection(&y).count();
    let union = x.union(&y).count();
    if union >= 5 && overlap * 100 >= union * 90 {
        return true;
    }
    match (&a.summary, &b.summary) {
        (Some(x), Some(y)) if x.chars().count() >= 60 && y.chars().count() >= 60 => {
            x.trim().eq_ignore_ascii_case(y.trim())
        }
        _ => false,
    }
}
fn independence(stories: &[Story]) -> (i32, i32, bool) {
    let publishers: HashSet<_> = stories.iter().map(|s| s.publisher.to_lowercase()).collect();
    let mut parent: Vec<usize> = (0..stories.len()).collect();
    fn root(parent: &[usize], mut i: usize) -> usize {
        while parent[i] != i {
            i = parent[i];
        }
        i
    }
    let mut possible_duplicates = false;
    for i in 0..stories.len() {
        for j in 0..i {
            let a = &stories[i];
            let b = &stories[j];
            let same_publisher = a.publisher.eq_ignore_ascii_case(&b.publisher);
            let same_group = match (&a.independence_group, &b.independence_group) {
                (Some(x), Some(y)) => x.eq_ignore_ascii_case(y),
                _ => false,
            };
            let copy = syndicated(a, b);
            possible_duplicates |= copy && !same_publisher;
            if same_publisher || same_group || copy {
                let x = root(&parent, i);
                let y = root(&parent, j);
                parent[x] = y;
            }
        }
    }
    let independent = (0..stories.len())
        .map(|i| root(&parent, i))
        .collect::<HashSet<_>>()
        .len();
    (
        publishers.len() as i32,
        independent as i32,
        possible_duplicates,
    )
}

async fn cluster_incoming(db: &mut PgConnection, model: &str) -> Result<(usize, HashSet<String>)> {
    let incoming = sqlx::query(
        "SELECT f.* FROM feed_reports f JOIN report_embeddings e ON e.input_hash=f.embedding_input_hash AND e.model=$1
         WHERE f.embedding_allowed AND COALESCE(f.source_published_at,f.discovered_at) > now() - interval '7 days'
           AND NOT EXISTS (SELECT 1 FROM discovery_cluster_reports r WHERE r.report_id=f.id)
         ORDER BY f.discovered_at,f.id LIMIT $2"
    ).bind(model).bind(WORK_LIMIT).fetch_all(&mut *db).await?;
    let mut touched = HashSet::new();
    let count = incoming.len();
    let mut anchors: HashMap<String, Story> = HashMap::new();
    let threshold = crate::runtime_config::setting("RED_LETTER_CLUSTER_SIMILARITY")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.84)
        .clamp(0.70, 0.99);
    if threshold < 0.84 {
        reconcile_singles(db, model, threshold, &mut touched).await?;
    }
    for row in incoming {
        let story = Story::from_row(&row)?;
        let hash = story
            .input_hash
            .as_deref()
            .context("Missing embedding input hash")?;
        // Exact cosine search over the recent window. The dimensions guard also permits model migrations.
        let neighbors = sqlx::query(
            "WITH neighbors AS MATERIALIZED (
             SELECT f.*, c.id AS cluster_id,
                 CASE WHEN vector_dims(e.embedding)=vector_dims(target.embedding)
                      THEN 1-(e.embedding <=> target.embedding) END AS similarity
             FROM discovery_cluster_reports r JOIN discovery_clusters c ON c.id=r.cluster_id
             JOIN feed_reports f ON f.id=r.report_id
             JOIN report_embeddings e ON e.input_hash=f.embedding_input_hash AND e.model=$2
             JOIN report_embeddings target ON target.input_hash=$1 AND target.model=$2
             WHERE f.embedding_allowed
               AND COALESCE(f.source_published_at,f.discovered_at)
                   BETWEEN $3::timestamptz - interval '36 hours' AND $3::timestamptz + interval '36 hours'
             ORDER BY similarity DESC NULLS LAST LIMIT 48
             ) SELECT n.*,a.id AS representative_id,a.similarity AS anchor_similarity
             FROM neighbors n JOIN discovery_clusters c ON c.id=n.cluster_id
             JOIN report_embeddings target ON target.input_hash=$1 AND target.model=$2
             JOIN LATERAL (
                 SELECT af.id, CASE WHEN vector_dims(ae.embedding)=vector_dims(target.embedding)
                     THEN 1-(ae.embedding <=> target.embedding) END AS similarity
                 FROM discovery_cluster_reports ar JOIN feed_reports af ON af.id=ar.report_id
                 JOIN report_embeddings ae ON ae.input_hash=af.embedding_input_hash AND ae.model=$2
                 WHERE ar.cluster_id=c.id AND af.embedding_allowed
                 ORDER BY (af.id=c.anchor_report_id) DESC, af.discovered_at, af.id LIMIT 1
             ) a ON true
             ORDER BY n.similarity DESC NULLS LAST"
        ).bind(hash).bind(model).bind(story.time()).fetch_all(&mut *db).await?;
        let mut matching = None;
        for neighbor in neighbors {
            let cluster_id: String = neighbor.try_get("cluster_id")?;
            let similarity: Option<f64> = neighbor.try_get("similarity")?;
            let Some(similarity) = similarity else {
                continue;
            };
            if similarity < threshold {
                continue;
            }
            let other = Story::from_row(&neighbor)?;
            let needed = threshold
                + if story.section != other.section {
                    0.04
                } else {
                    0.0
                };
            if !same_event(&story, &other, similarity, needed) {
                continue;
            }
            let anchor_id: String = neighbor.try_get("representative_id")?;
            let Some(anchor_similarity) =
                neighbor.try_get::<Option<f64>, _>("anchor_similarity")?
            else {
                continue;
            };
            if !anchors.contains_key(&anchor_id) {
                let anchor =
                    sqlx::query("SELECT * FROM feed_reports WHERE id=$1 AND embedding_allowed")
                        .bind(&anchor_id)
                        .fetch_optional(&mut *db)
                        .await?;
                let Some(anchor) = anchor else {
                    continue;
                };
                anchors.insert(anchor_id.clone(), Story::from_row(&anchor)?);
            }
            let anchor = &anchors[&anchor_id];
            // Check the actual representative cosine to prevent gradual cluster drift.
            let anchor_needed = threshold
                + if story.section != anchor.section {
                    0.04
                } else {
                    0.0
                };
            if !same_event(&story, anchor, anchor_similarity, anchor_needed) {
                continue;
            }
            matching = Some(cluster_id);
            break;
        }
        let cluster_id = match matching {
            Some(id) => id,
            None => {
                let id = stable_id("event", &story.id);
                sqlx::query(
                    "INSERT INTO discovery_clusters(id,anchor_report_id,last_activity_at,headline,section)
                     VALUES($1,$2,$3,$4,$5) ON CONFLICT(id) DO NOTHING"
                ).bind(&id).bind(&story.id).bind(story.time()).bind(&story.headline).bind(&story.section)
                    .execute(&mut *db).await?;
                anchors.insert(story.id.clone(), story.clone());
                id
            }
        };
        let inserted = sqlx::query("INSERT INTO discovery_cluster_reports(cluster_id,report_id) VALUES($1,$2) ON CONFLICT DO NOTHING")
            .bind(&cluster_id).bind(&story.id).execute(&mut *db).await?.rows_affected();
        if inserted == 1 {
            sqlx::query("INSERT INTO discovery_membership_events(report_id,to_cluster_id,reason,model,threshold)
                        VALUES($1,$2,'classified',$3,$4)")
                .bind(&story.id).bind(&cluster_id).bind(model).bind(threshold).execute(&mut *db).await?;
        }
        touched.insert(cluster_id);
    }
    Ok((count, touched))
}

// Correct only uncommissioned memberships. Existing editorial and publication
// snapshots continue to refer to their immutable historical membership.
async fn split_changed_memberships(
    db: &mut PgConnection,
    model: &str,
    touched: &mut HashSet<String>,
) -> Result<()> {
    let threshold = crate::runtime_config::setting("RED_LETTER_CLUSTER_SIMILARITY")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.84)
        .clamp(0.70, 0.99);
    let rows = sqlx::query(
        "SELECT f.*,c.id AS cluster_id,c.anchor_report_id,a.metadata_hash AS anchor_hash,
           CASE WHEN vector_dims(e.embedding)=vector_dims(ae.embedding)
                THEN 1-(e.embedding <=> ae.embedding) END AS similarity
         FROM discovery_cluster_reports r JOIN discovery_clusters c ON c.id=r.cluster_id
         JOIN feed_reports f ON f.id=r.report_id
         JOIN feed_reports a ON a.id=c.anchor_report_id
         JOIN report_embeddings e ON e.input_hash=f.embedding_input_hash AND e.model=$1
         JOIN report_embeddings ae ON ae.input_hash=a.embedding_input_hash AND ae.model=$1
         LEFT JOIN discovery_membership_checks ck ON ck.report_id=f.id
         WHERE r.report_id<>c.anchor_report_id AND f.embedding_allowed
           AND c.last_activity_at>now()-interval '7 days'
           AND f.metadata_hash IS NOT NULL AND a.metadata_hash IS NOT NULL
           AND (ck.report_id IS NULL OR ck.cluster_id<>c.id OR ck.metadata_hash<>f.metadata_hash
                OR ck.anchor_hash<>a.metadata_hash OR ck.model<>$1 OR ck.threshold<>$3)
           AND NOT EXISTS(SELECT 1 FROM newsroom_assignments n WHERE n.cluster_id=c.id)
         ORDER BY c.id,f.id LIMIT $2",
    )
    .bind(model)
    .bind(WORK_LIMIT)
    .bind(threshold)
    .fetch_all(&mut *db)
    .await?;
    let mut anchors = HashMap::new();
    for row in rows {
        let story = Story::from_row(&row)?;
        let old: String = row.try_get("cluster_id")?;
        let anchor_id: String = row.try_get("anchor_report_id")?;
        let anchor_hash: String = row.try_get("anchor_hash")?;
        sqlx::query("INSERT INTO discovery_membership_checks(report_id,cluster_id,metadata_hash,anchor_hash,model,threshold)
                    VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(report_id) DO UPDATE SET
                    cluster_id=EXCLUDED.cluster_id,metadata_hash=EXCLUDED.metadata_hash,anchor_hash=EXCLUDED.anchor_hash,
                    model=EXCLUDED.model,threshold=EXCLUDED.threshold,checked_at=clock_timestamp()")
            .bind(&story.id).bind(&old).bind(&story.metadata_hash).bind(anchor_hash).bind(model).bind(threshold)
            .execute(&mut *db).await?;
        let Some(similarity) = row.try_get::<Option<f64>, _>("similarity")? else {
            continue;
        };
        if !anchors.contains_key(&anchor_id) {
            let anchor = sqlx::query("SELECT * FROM feed_reports WHERE id=$1")
                .bind(&anchor_id)
                .fetch_one(&mut *db)
                .await?;
            anchors.insert(anchor_id.clone(), Story::from_row(&anchor)?);
        }
        let anchor = &anchors[&anchor_id];
        let needed = threshold
            + if story.section != anchor.section {
                0.04
            } else {
                0.0
            };
        if same_event(&story, anchor, similarity, needed) {
            continue;
        }
        let new = stable_id(
            "event",
            &format!(
                "{}:split:{old}:{model}:{}:{threshold}",
                story.id, story.metadata_hash
            ),
        );
        sqlx::query(
            "INSERT INTO discovery_clusters(id,anchor_report_id,last_activity_at,headline,section)
                    VALUES($1,$2,$3,$4,$5) ON CONFLICT(id) DO NOTHING",
        )
        .bind(&new)
        .bind(&story.id)
        .bind(story.time())
        .bind(&story.headline)
        .bind(&story.section)
        .execute(&mut *db)
        .await?;
        let changed = sqlx::query("UPDATE discovery_cluster_reports SET cluster_id=$1 WHERE cluster_id=$2 AND report_id=$3")
            .bind(&new).bind(&old).bind(&story.id).execute(&mut *db).await?.rows_affected();
        if changed == 1 {
            sqlx::query("INSERT INTO discovery_membership_events(report_id,from_cluster_id,to_cluster_id,reason,model,threshold)
                        VALUES($1,$2,$3,'split',$4,$5)")
                .bind(&story.id).bind(&old).bind(&new).bind(model).bind(threshold).execute(&mut *db).await?;
            touched.extend([old, new]);
        }
    }
    Ok(())
}

// Reconcile clusters with one usable publisher report, even if several
// aggregator hints are already attached. Commissioned clusters stay frozen.
async fn reconcile_singles(
    db: &mut PgConnection,
    model: &str,
    threshold: f64,
    touched: &mut HashSet<String>,
) -> Result<()> {
    let sources = crate::retrieval::evidence_sources()?;
    let rows = sqlx::query(
        "WITH eligible AS MATERIALIZED (
            SELECT r.cluster_id,r.report_id FROM discovery_cluster_reports r
            JOIN feed_reports f ON f.id=r.report_id
            WHERE f.embedding_allowed AND f.source_id=ANY($1::text[])
         )
         SELECT f.*,c.id AS cluster_id FROM discovery_clusters c
         JOIN eligible r ON r.cluster_id=c.id JOIN feed_reports f ON f.id=r.report_id
         WHERE c.current_snapshot_id IS NOT NULL AND c.last_activity_at>now()-interval '7 days'
           AND NOT EXISTS (SELECT 1 FROM eligible x WHERE x.cluster_id=c.id AND x.report_id<>f.id)
           AND NOT EXISTS (SELECT 1 FROM newsroom_assignments a WHERE a.cluster_id=c.id)
           AND NOT EXISTS (SELECT 1 FROM discovery_membership_events e WHERE e.to_cluster_id=c.id
               AND e.reason='split' AND e.model=$2 AND e.threshold=$3)
         ORDER BY c.last_activity_at DESC,c.id LIMIT 2200",
    )
    .bind(sources)
    .bind(model)
    .bind(threshold)
    .fetch_all(&mut *db)
    .await?;
    let mut stories = HashMap::new();
    for row in rows {
        let story = Story::from_row(&row)?;
        stories.insert(
            story.id.clone(),
            (row.try_get::<String, _>("cluster_id")?, story),
        );
    }
    let ids: Vec<_> = stories.keys().cloned().collect();
    let pairs: Vec<(String,String,f64,bool)> = sqlx::query_as(
        "WITH recent AS MATERIALIZED (
            SELECT f.id,f.publisher,f.headline,e.embedding,coalesce(f.source_published_at,f.discovered_at) AS stamp
            FROM feed_reports f JOIN report_embeddings e ON e.input_hash=f.embedding_input_hash AND e.model=$1
            WHERE f.id=ANY($2::text[])
         ), latest AS MATERIALIZED (
            SELECT DISTINCT ON (report_id,source_id) report_id,source_id,metadata,observed_at
            FROM feed_report_revisions
            WHERE source_id LIKE 'google-news-%' AND observed_at>now()-interval '3 days'
              AND metadata ? 'relatedLinks'
            ORDER BY report_id,source_id,observed_at DESC,metadata_hash
         ), linked AS MATERIALIZED (
            SELECT DISTINCT v.report_id AS group_id,r.id
            FROM latest v CROSS JOIN LATERAL jsonb_array_elements(COALESCE(v.metadata->'relatedLinks','[]'::jsonb)) l
            JOIN recent r ON regexp_replace(lower(r.publisher),'^the +','')=regexp_replace(lower(l->>'publisher'),'^the +','')
                         AND lower(r.headline)=lower(l->>'headline')
            WHERE abs(extract(epoch from v.observed_at-r.stamp))<172800
         ), hinted AS MATERIALIZED (
            SELECT DISTINCT a.id AS left_id,b.id AS right_id FROM linked a JOIN linked b
              ON a.group_id=b.group_id AND a.id<b.id
         )
         SELECT a.id,b.id,1-(a.embedding <=> b.embedding) AS similarity,(h.left_id IS NOT NULL) AS hinted
         FROM recent a JOIN recent b
          ON a.id<b.id AND lower(a.publisher)<>lower(b.publisher)
         AND vector_dims(a.embedding)=vector_dims(b.embedding)
         AND abs(extract(epoch from a.stamp-b.stamp))<129600
         LEFT JOIN hinted h ON h.left_id=a.id AND h.right_id=b.id
         WHERE 1-(a.embedding <=> b.embedding)>=CASE WHEN h.left_id IS NOT NULL THEN LEAST($3,0.68) ELSE $3 END
         ORDER BY similarity DESC,a.id,b.id"
    ).bind(model).bind(ids).bind(threshold).fetch_all(&mut *db).await?;
    let mut used = HashSet::new();
    for (left, right, similarity, hinted) in pairs {
        if used.contains(&left) || used.contains(&right) {
            continue;
        }
        let (target, a) = &stories[&left];
        let (old, b) = &stories[&right];
        let base = if hinted {
            threshold.min(0.68)
        } else {
            threshold
        };
        let needed = if a.section == b.section || hinted {
            base
        } else {
            base + 0.02
        };
        if !same_event(a, b, similarity, needed)
            || syndicated(a, b)
            || independence(&[a.clone(), b.clone()]).1 < 2
        {
            continue;
        }
        sqlx::query("INSERT INTO discovery_membership_events(report_id,from_cluster_id,to_cluster_id,reason,model,threshold)
                    SELECT report_id,cluster_id,$1,'merged',$3,$4 FROM discovery_cluster_reports WHERE cluster_id=$2")
            .bind(target).bind(old).bind(model).bind(threshold).execute(&mut *db).await?;
        sqlx::query("UPDATE discovery_cluster_reports SET cluster_id=$1 WHERE cluster_id=$2")
            .bind(target)
            .bind(old)
            .execute(&mut *db)
            .await?;
        // Anchor the combined cluster to its original publisher account.
        sqlx::query("UPDATE discovery_clusters SET anchor_report_id=$2 WHERE id=$1")
            .bind(target)
            .bind(&left)
            .execute(&mut *db)
            .await?;
        touched.extend([target.clone(), old.clone()]);
        used.extend([left, right]);
    }
    Ok(())
}

async fn snapshot(db: &mut PgConnection, cluster_id: &str) -> Result<bool> {
    let anchor: String =
        sqlx::query_scalar("SELECT anchor_report_id FROM discovery_clusters WHERE id=$1")
            .bind(cluster_id)
            .fetch_one(&mut *db)
            .await?;
    let rows = sqlx::query(
        "SELECT f.* FROM discovery_cluster_reports r JOIN feed_reports f ON f.id=r.report_id
         WHERE r.cluster_id=$1 AND f.embedding_allowed ORDER BY (f.id=$2) DESC, f.id",
    )
    .bind(cluster_id)
    .bind(&anchor)
    .fetch_all(&mut *db)
    .await?;
    let stories: Vec<Story> = rows.iter().map(Story::from_row).collect::<Result<_>>()?;
    // Keep historical snapshots, but do not expose a cluster with no eligible reports.
    if stories.is_empty() {
        sqlx::query("UPDATE discovery_clusters SET current_snapshot_id=NULL WHERE id=$1")
            .bind(cluster_id)
            .execute(db)
            .await?;
        return Ok(false);
    }
    let fingerprint = digest(
        &json!(
            stories
                .iter()
                .map(|s| json!({"metadataHash":s.metadata_hash,"report":s.editor_json()}))
                .collect::<Vec<_>>()
        )
        .to_string(),
    );
    let previous: Option<(i32, String)> = sqlx::query_as(
        "SELECT s.version,s.fingerprint FROM discovery_clusters c
         JOIN discovery_cluster_snapshots s ON s.id=c.current_snapshot_id WHERE c.id=$1",
    )
    .bind(cluster_id)
    .fetch_optional(&mut *db)
    .await?;
    if previous.as_ref().is_some_and(|(_, f)| *f == fingerprint) {
        return Ok(false);
    }
    // A cluster can be withdrawn and later restored. Keep its version sequence monotonic.
    let version: i32 = sqlx::query_scalar(
        "SELECT COALESCE(max(version),0)+1 FROM discovery_cluster_snapshots WHERE cluster_id=$1",
    )
    .bind(cluster_id)
    .fetch_one(&mut *db)
    .await?;
    let snapshot_id = stable_id("snapshot", &format!("{cluster_id}:{version}:{fingerprint}"));
    let representative = &stories[0];
    let last_activity = stories.iter().map(Story::time).max().unwrap();
    let (publishers, independent, duplicates) = independence(&stories);
    sqlx::query(
        "INSERT INTO discovery_cluster_snapshots(id,cluster_id,version,fingerprint,headline,description,section,
             last_activity_at,publisher_count,independent_count,possible_duplicates)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)"
    ).bind(&snapshot_id).bind(cluster_id).bind(version).bind(&fingerprint).bind(&representative.headline)
        .bind(&representative.summary).bind(&representative.section).bind(last_activity)
        .bind(publishers).bind(independent).bind(duplicates).execute(&mut *db).await?;
    let reports = json!(stories.iter().enumerate().map(|(position,s)|
        json!({"report_id":s.id,"position":position,"metadata_hash":s.metadata_hash,"report":s.editor_json()}))
        .collect::<Vec<_>>());
    sqlx::query(
        "INSERT INTO discovery_snapshot_reports(snapshot_id,report_id,position,metadata_hash,report)
         SELECT $1,report_id,position,metadata_hash,report FROM jsonb_to_recordset($2::jsonb)
             AS i(report_id text,position integer,metadata_hash text,report jsonb)"
    ).bind(&snapshot_id).bind(reports).execute(&mut *db).await?;
    sqlx::query(
        "UPDATE discovery_clusters SET current_snapshot_id=$2,headline=$3,section=$4,last_activity_at=$5 WHERE id=$1"
    ).bind(cluster_id).bind(snapshot_id).bind(&representative.headline).bind(&representative.section)
        .bind(last_activity).execute(db).await?;
    Ok(true)
}

async fn cluster_with_lease(
    pool: &PgPool,
    config: Option<&EmbeddingConfig>,
    token: &str,
) -> Result<Value> {
    let policies = feeds::discovery_policies(&registry()?)?;
    // Reconcile configuration under the cluster lock, then release it before
    // any embedding request. Editorial work can proceed while a provider runs.
    {
        let mut tx = pool.begin().await?;
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
            .bind(CLUSTER_LOCK)
            .fetch_one(&mut *tx)
            .await?;
        if !locked {
            return Ok(json!({"state":"cluster_running"}));
        }
        sync_policies(&mut tx, &policies).await?;
        backfill_metadata(&mut tx, &policies).await?;
        tx.commit().await?;
    }
    let Some(config) = config else {
        return Ok(
            json!({"state":"embedding_unconfigured","reportsClustered":0,"snapshotsCreated":0}),
        );
    };
    let embedded = embed_pending(pool, config, token).await?;
    let mut tx = pool.begin().await?;
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
        .bind(CLUSTER_LOCK)
        .fetch_one(&mut *tx)
        .await?;
    if !locked {
        return Ok(json!({"state":"cluster_running","embeddingsCreated":embedded}));
    }
    renew_embedding_lease(&mut tx, token).await?;
    sqlx::query("SET LOCAL statement_timeout='45s'")
        .execute(&mut *tx)
        .await?;
    let mut touched = HashSet::new();
    split_changed_memberships(&mut tx, &config.model_key, &mut touched).await?;
    let (count, incoming) = cluster_incoming(&mut tx, &config.model_key).await?;
    touched.extend(incoming);
    let changed: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT c.id FROM discovery_clusters c
         JOIN discovery_cluster_reports r ON r.cluster_id=c.id JOIN feed_reports f ON f.id=r.report_id
         LEFT JOIN discovery_snapshot_reports s ON s.snapshot_id=c.current_snapshot_id AND s.report_id=f.id
         WHERE (f.embedding_allowed AND (s.report_id IS NULL OR s.metadata_hash IS DISTINCT FROM f.metadata_hash
                 OR s.report->>'publicReuse' IS DISTINCT FROM f.public_reuse::text
                 OR s.report->>'synthesisAllowed' IS DISTINCT FROM f.synthesis_allowed::text
                 OR s.report->>'independenceGroup' IS DISTINCT FROM f.independence_group
                 OR s.report->>'syndicationGroup' IS DISTINCT FROM f.syndication_group))
            OR (NOT f.embedding_allowed AND s.report_id IS NOT NULL)"
    ).fetch_all(&mut *tx).await?;
    touched.extend(changed);
    let mut snapshots = 0;
    for id in touched {
        if snapshot(&mut tx, &id).await? {
            snapshots += 1;
        }
    }
    tx.commit().await?;
    Ok(
        json!({"state":"complete","embeddingsCreated":embedded,"reportsClustered":count,"snapshotsCreated":snapshots}),
    )
}

pub async fn cluster(pool: &PgPool) -> Result<Value> {
    let config = EmbeddingConfig::from_env()?;
    let paused = crate::runtime_config::setting("RED_LETTER_EMBEDDING_PAUSED").as_deref()
        == Some("true")
        || (crate::runtime_config::setting("RED_LETTER_MODEL_PAUSED").as_deref() == Some("true")
            && config.as_ref().is_none_or(|config| !config.is_local()));
    if paused {
        return Ok(json!({"state":"paused"}));
    }
    let token = claim_token()?;
    let claimed: Option<String> = sqlx::query_scalar(
        "INSERT INTO discovery_work_leases(kind,token,expires_at)
         VALUES('embedding',$1,clock_timestamp()+interval '10 minutes')
         ON CONFLICT(kind) DO UPDATE SET token=EXCLUDED.token,expires_at=EXCLUDED.expires_at
         WHERE discovery_work_leases.expires_at<=clock_timestamp() RETURNING token",
    )
    .bind(&token)
    .fetch_optional(pool)
    .await?;
    if claimed.is_none() {
        return Ok(json!({"state":"cluster_running"}));
    }
    let result = cluster_with_lease(pool, config.as_ref(), &token).await;
    if let Err(error) =
        sqlx::query("DELETE FROM discovery_work_leases WHERE kind='embedding' AND token=$1")
            .bind(&token)
            .execute(pool)
            .await
    {
        eprintln!("Embedding lease release deferred: {error}");
    }
    result
}

// Rank and validate each current snapshot in one pass. Fetch the report JSON
// only for the selected clusters after the limit has been applied.
const EDITOR_CLUSTERS_QUERY: &str = "
    WITH recent AS MATERIALIZED (
        SELECT c.id, c.current_snapshot_id, c.last_activity_at
        FROM discovery_clusters c
        WHERE c.last_activity_at > now() - ($1::bigint * interval '1 hour')
          AND c.current_snapshot_id IS NOT NULL
          AND c.current_snapshot_id <> ALL($4::text[])
    ), ranked AS MATERIALIZED (
        SELECT c.id, c.current_snapshot_id, c.last_activity_at,
               count(DISTINCT COALESCE(r.report->>'independenceGroup', lower(r.report->>'publisher')))
                   FILTER (WHERE r.report->>'sourceId' = ANY($3::text[])) AS source_count
        FROM recent c
        JOIN discovery_snapshot_reports r ON r.snapshot_id = c.current_snapshot_id
        JOIN feed_reports f ON f.id = r.report_id
        GROUP BY c.id, c.current_snapshot_id, c.last_activity_at
        HAVING bool_or(r.report->>'sourceId' = ANY($3::text[]))
           AND bool_and(f.embedding_allowed
               AND r.metadata_hash IS NOT DISTINCT FROM f.metadata_hash
               AND r.report->>'publicReuse' IS NOT DISTINCT FROM f.public_reuse::text
               AND r.report->>'synthesisAllowed' IS NOT DISTINCT FROM f.synthesis_allowed::text
               AND r.report->>'independenceGroup' IS NOT DISTINCT FROM f.independence_group
               AND r.report->>'syndicationGroup' IS NOT DISTINCT FROM f.syndication_group)
        ORDER BY source_count DESC, c.last_activity_at DESC, c.id
        LIMIT $2
    )
    SELECT jsonb_build_object(
        'id',c.id,'snapshotId',s.id,'version',s.version,'headline',s.headline,'summary',s.description,
        'section',s.section,'lastActivityAt',s.last_activity_at,'publisherCount',s.publisher_count,
        'independentCount',s.independent_count,'possibleDuplicates',s.possible_duplicates,
        'reports',COALESCE((SELECT jsonb_agg(r.report ORDER BY r.position)
                          FROM discovery_snapshot_reports r WHERE r.snapshot_id=s.id),'[]'::jsonb))
    FROM ranked c JOIN discovery_cluster_snapshots s ON s.id=c.current_snapshot_id
    ORDER BY c.source_count DESC,c.last_activity_at DESC,c.id";

pub async fn clusters_for_editor(
    pool: &PgPool,
    limit: i64,
    sources: &[String],
    considered: &[String],
) -> Result<Vec<Value>> {
    let limit = limit.clamp(0, 500);
    let hours = crate::runtime_config::setting("RED_LETTER_DISCOVERY_HOURS")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(72)
        .clamp(12, 168);
    let rows: Vec<Value> = sqlx::query_scalar(EDITOR_CLUSTERS_QUERY)
        .bind(hours)
        .bind(limit)
        .bind(sources)
        .bind(considered)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Connection;

    // Run only against an explicitly supplied disposable PostgreSQL database.
    // All fixture tables are temporary and scoped to a rolled-back transaction.
    #[tokio::test]
    #[ignore = "requires TEST_EDITOR_DATABASE_URL pointing to a disposable PostgreSQL database"]
    async fn editor_query_matches_previous_query() -> Result<()> {
        let url =
            std::env::var("TEST_EDITOR_DATABASE_URL").context("set TEST_EDITOR_DATABASE_URL")?;
        let mut conn = PgConnection::connect(&url).await?;
        let mut tx = conn.begin().await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE discovery_clusters (
                id text PRIMARY KEY, current_snapshot_id text, last_activity_at timestamptz);
             CREATE TEMP TABLE discovery_cluster_snapshots (
                id text PRIMARY KEY, version integer, headline text, description text, section text,
                last_activity_at timestamptz, publisher_count integer, independent_count integer,
                possible_duplicates boolean);
             CREATE TEMP TABLE feed_reports (
                id text PRIMARY KEY, metadata_hash text, embedding_allowed boolean,
                public_reuse boolean, synthesis_allowed boolean, independence_group text, syndication_group text);
             CREATE TEMP TABLE discovery_snapshot_reports (
                snapshot_id text, report_id text, position integer, metadata_hash text, report jsonb);
             SET LOCAL search_path = pg_temp, pg_catalog;
             INSERT INTO discovery_clusters
               SELECT 'c' || n, CASE WHEN n=8 THEN NULL ELSE 's' || n END,
                 now() - CASE WHEN n=7 THEN interval '100 hours' ELSE interval '1 hour' * n END
               FROM generate_series(1,8) n;
             INSERT INTO discovery_cluster_snapshots
               SELECT 's' || n, 1, 'Headline ' || n, NULL, 'world', now(), 2, 2, false
               FROM generate_series(1,8) n;
             INSERT INTO feed_reports
               SELECT 'r' || n, 'hash', n<>5 AND n<>12, true, false,
                 CASE WHEN n=3 THEN NULL ELSE 'g' || n END, NULL
               FROM generate_series(1,12) n;
             INSERT INTO discovery_snapshot_reports
               SELECT 's' || n, 'r' || n, 0, CASE WHEN n=6 THEN 'old' ELSE 'hash' END,
                 jsonb_build_object('sourceId', CASE WHEN n=4 THEN 'other' ELSE 'source' END,
                    'publisher','Publisher', 'independenceGroup', CASE WHEN n=3 THEN NULL ELSE 'g' || n END,
                    'publicReuse',true,'synthesisAllowed',false)
               FROM generate_series(1,8) n;
             INSERT INTO discovery_snapshot_reports VALUES
               ('s1','r9',1,'hash','{\"sourceId\":\"source\",\"publisher\":\"Second\",\"independenceGroup\":\"g9\",\"publicReuse\":true,\"synthesisAllowed\":false}'),
               ('s2','r10',1,'hash','{\"sourceId\":\"other\",\"publisher\":\"Other\",\"independenceGroup\":\"g10\",\"publicReuse\":true,\"synthesisAllowed\":false}'),
               ('s4','r11',1,'old','{\"sourceId\":\"other\",\"publisher\":\"Other\",\"independenceGroup\":\"g11\",\"publicReuse\":true,\"synthesisAllowed\":false}'),
               ('s3','r12',1,'hash','{\"sourceId\":\"other\",\"publisher\":\"Other\",\"independenceGroup\":\"g12\",\"publicReuse\":true,\"synthesisAllowed\":false}');"
        ).execute(&mut *tx).await?;
        const PREVIOUS_QUERY: &str = "
            SELECT jsonb_build_object(
                'id',c.id,'snapshotId',s.id,'version',s.version,'headline',s.headline,'summary',s.description,
                'section',s.section,'lastActivityAt',s.last_activity_at,'publisherCount',s.publisher_count,
                'independentCount',s.independent_count,'possibleDuplicates',s.possible_duplicates,
                'reports',COALESCE((SELECT jsonb_agg(r.report ORDER BY r.position)
                                  FROM discovery_snapshot_reports r WHERE r.snapshot_id=s.id),'[]'::jsonb))
            FROM discovery_clusters c JOIN discovery_cluster_snapshots s ON s.id=c.current_snapshot_id
            WHERE c.last_activity_at > now() - ($1::bigint * interval '1 hour')
              AND NOT EXISTS (SELECT 1 FROM discovery_snapshot_reports sr JOIN feed_reports f ON f.id=sr.report_id
                              WHERE sr.snapshot_id=s.id AND (NOT f.embedding_allowed
                                OR sr.metadata_hash IS DISTINCT FROM f.metadata_hash
                                OR sr.report->>'publicReuse' IS DISTINCT FROM f.public_reuse::text
                                OR sr.report->>'synthesisAllowed' IS DISTINCT FROM f.synthesis_allowed::text
                                OR sr.report->>'independenceGroup' IS DISTINCT FROM f.independence_group
                                OR sr.report->>'syndicationGroup' IS DISTINCT FROM f.syndication_group))
              AND s.id <> ALL($4::text[])
              AND EXISTS (SELECT 1 FROM discovery_snapshot_reports candidate
                          WHERE candidate.snapshot_id=s.id AND candidate.report->>'sourceId'=ANY($3::text[]))
            ORDER BY (SELECT count(DISTINCT COALESCE(r.report->>'independenceGroup',lower(r.report->>'publisher')))
                      FROM discovery_snapshot_reports r WHERE r.snapshot_id=s.id AND r.report->>'sourceId'=ANY($3::text[])) DESC,
                     c.last_activity_at DESC,c.id LIMIT $2";
        for (hours, limit, sources, considered) in [
            (72_i64, 500_i64, vec!["source".to_owned()], vec![]),
            (72, 1, vec!["source".to_owned()], vec![]),
            (
                72,
                500,
                vec!["source".to_owned(), "other".to_owned()],
                vec!["s1".to_owned()],
            ),
            (12, 500, vec!["other".to_owned()], vec![]),
            (72, 500, vec![], vec![]),
            (72, 0, vec!["source".to_owned()], vec![]),
        ] {
            let previous: Vec<Value> = sqlx::query_scalar(PREVIOUS_QUERY)
                .bind(hours)
                .bind(limit)
                .bind(&sources)
                .bind(&considered)
                .fetch_all(&mut *tx)
                .await?;
            let current: Vec<Value> = sqlx::query_scalar(EDITOR_CLUSTERS_QUERY)
                .bind(hours)
                .bind(limit)
                .bind(&sources)
                .bind(&considered)
                .fetch_all(&mut *tx)
                .await?;
            assert_eq!(current, previous);
        }
        tx.rollback().await?;
        Ok(())
    }
    fn story(headline: &str, hours: i64) -> Story {
        let time = DateTime::parse_from_rfc3339("2026-12-01T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
            + Duration::hours(hours);
        Story {
            id: "report".into(),
            source_id: "source".into(),
            publisher: "Publisher".into(),
            url: "https://example.org/story".into(),
            headline: headline.into(),
            summary: None,
            published: Some(time),
            discovered: time,
            section: "world".into(),
            language: None,
            original_url: None,
            metadata_hash: "hash".into(),
            input_hash: None,
            embedding_allowed: true,
            public_reuse: false,
            synthesis_allowed: false,
            independence_group: None,
            syndication_group: None,
        }
    }
    #[test]
    fn host_deferral_respects_retry_after_without_losing_a_full_poll_cycle() {
        for key in ["in", "nz", "gb", "us", "za"] {
            let wait = poll_delay(key, 15, true, Some("host_backoff"), Some(120));
            assert!((120..180).contains(&wait));
            assert_eq!(poll_delay(key, 15, true, None, None), 900);
            assert_eq!(poll_delay(key, 15, true, Some("http_429"), Some(2400)), 2400);
            assert!(poll_delay(key, 15, true, Some("host_backoff"), Some(3600)) >= 3600);
        }
    }

    #[test]
    fn same_event_requires_context_and_recency() {
        let a = story("India central bank cuts interest rates", 0);
        let b = story("India central bank lowers interest rates", 2);
        assert!(same_event(&a, &b, 0.91, 0.84));
        assert!(!same_event(&a, &b, 0.75, 0.84));
        assert!(!same_event(
            &a,
            &story("India central bank raises interest rates", 2),
            0.95,
            0.84
        ));
        assert!(!same_event(
            &a,
            &story("India central bank lowers interest rates", 48),
            0.99,
            0.84
        ));
    }
    #[test]
    fn distinguishes_recurrence_places_numbers_and_days() {
        let a = story("India markets fall on Monday", 0);
        assert!(!same_event(
            &a,
            &story("India markets fall on Tuesday", 24),
            0.98,
            0.84
        ));
        assert!(!same_event(
            &a,
            &story("Pakistan markets fall on Monday", 1),
            0.98,
            0.84
        ));
        assert!(!same_event(
            &story("India flood death toll reaches 12", 0),
            &story("India flood death toll reaches 20", 1),
            0.98,
            0.84
        ));
        assert!(!same_event(
            &story("India markets close lower", 0),
            &story("India markets close lower", 24),
            0.99,
            0.84
        ));
    }
    #[test]
    fn count_syndication_separately_from_publishers() {
        let a = story("India central bank cuts interest rates", 0);
        let mut b = a.clone();
        b.publisher = "Second outlet".into();
        let mut c = story("Reserve Bank reduces borrowing costs", 1);
        c.publisher = "Third outlet".into();
        assert_eq!(independence(&[a, b, c]), (3, 2, true));
    }
    #[test]
    fn metadata_input_and_ids_are_deterministic() {
        assert_eq!(
            embedding_input("Headline", Some("  Description  ")),
            "Headline\nDescription"
        );
        assert_eq!(embedding_input("Headline", Some(" ")), "Headline");
        assert_ne!(digest("Headline"), digest("Headline\nDescription"));
        assert_eq!(stable_id("event", "a"), stable_id("event", "a"));
    }
    #[test]
    fn schedule_uses_backoff_and_activity() {
        assert_eq!(next_interval(20, 20, 0, 0, 1, false), 20);
        assert_eq!(next_interval(20, 20, 0, 0, 4, false), 160);
        assert_eq!(next_interval(20, 10, 50, 1, 0, false), 10);
        assert_eq!(next_interval(60, 60, 50, 1, 0, false), 60);
        assert_eq!(next_interval(60, 30, 50, 1, 0, false), 30);
        assert_eq!(next_interval(20, 20, 10, 0, 0, false), 40);
        assert_eq!(next_interval(60, 60, 0, 0, 0, true), 60);
        assert_eq!(next_interval(60, 60, 0, 0, 2, true), 120);
    }
    #[test]
    fn embedding_configuration_rejects_plaintext_keys_and_defaults_blank_values() {
        let config = EmbeddingConfig::parse(
            "http://mock:8080/v1/",
            "model",
            Some("  "),
            Some("  "),
            true,
        )
        .unwrap();
        let default =
            EmbeddingConfig::parse("http://mock:8080/v1", "model", None, None, true).unwrap();
        assert_eq!(config.model_key, default.model_key);
        assert!(
            matches!(config.backend, EmbeddingBackend::Remote { url, key: None, .. } if url.as_str() == "http://mock:8080/v1/embeddings")
        );
        assert!(EmbeddingConfig::parse("http://mock:8080/v1", "model", None, None, false).is_err());
        assert!(
            EmbeddingConfig::parse("http://localhost/v1", "model", None, Some("secret"), true)
                .is_err()
        );
        assert!(
            EmbeddingConfig::parse(
                "https://example.org/v1",
                "model",
                Some("v2"),
                Some("secret"),
                false
            )
            .is_ok()
        );
    }
    #[test]
    fn vectors_are_valid_after_float_conversion_and_consistent_with_model() {
        assert_eq!(
            parse_vector(&[json!(0.5), json!(0.25)]).unwrap(),
            vec![0.5_f32, 0.25]
        );
        assert!(parse_vector(&[json!(1e-100)]).is_err());
        assert!(parse_vector(&[json!(1e100)]).is_err());
        assert!(parse_vector(&[json!("0.5")]).is_err());
        assert!(validate_model_dimensions(None, 3).is_ok());
        assert!(validate_model_dimensions(Some(3), 3).is_ok());
        assert!(validate_model_dimensions(Some(3), 4).is_err());
    }
    #[test]
    fn anchor_similarity_must_independently_pass_the_threshold() {
        let anchor = story("India central bank cuts interest rates", 0);
        let neighbor = story("India central bank lowers interest rates", 1);
        let incoming = story("India central bank reduces interest rates", 2);
        assert!(same_event(&incoming, &neighbor, 0.96, 0.84));
        assert!(!same_event(&incoming, &anchor, 0.79, 0.84));
    }
}
