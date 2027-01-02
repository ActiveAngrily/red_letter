use crate::{
    SECTIONS, contract::Contract, coverage::Coverage, discovery, model, publication, retrieval,
    slot, timestamp,
};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use std::{
    collections::{HashMap, HashSet},
    time::Duration as StdDuration,
};
use tokio::task::JoinSet;

const SECS: [&str; 7] = [
    "world", "india", "politics", "business", "tech", "sports", "culture",
];
const MAX_ATTEMPTS: i32 = 5;
const MAX_CLAIMS: i32 = 256;
const MAX_JOB_AGE_HOURS: i64 = 48;
const MAX_SNAPSHOT_VERSIONS: i32 = 2;
const EDITORIAL_POLICY: &str = "claims-v1";
pub(crate) const EDITOR_LOCK: i64 = 20541011;

fn setting(key: &str) -> Option<String> {
    crate::runtime_config::setting(key)
}
fn number(key: &str, default: usize, min: usize, max: usize) -> usize {
    setting(key)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
        .clamp(min, max)
}
fn mode() -> Result<String> {
    let mode = setting("RED_LETTER_NEWSROOM_MODE")
        .or_else(|| setting("RED_LETTER_NEWS_MODE"))
        .unwrap_or_else(|| "shadow".into());
    ensure!(
        matches!(mode.as_str(), "shadow" | "publish"),
        "Newsroom mode must be shadow or publish"
    );
    Ok(mode)
}
fn id(prefix: &str, value: &str) -> String {
    let hash = Sha256::digest(value.as_bytes());
    format!("{prefix}_{:x}", hash)[..prefix.len() + 1 + 32].to_owned()
}
fn arr(value: &Value) -> Result<&Vec<Value>> {
    value.as_array().context("Expected an array")
}
fn text(value: &Value, max: usize) -> Result<String> {
    let s = value.as_str().context("Expected text")?.trim();
    ensure!(
        !s.is_empty() && s.chars().count() <= max && !s.chars().any(|c| c == '\0'),
        "Text is empty or exceeds its limit"
    );
    Ok(s.to_owned())
}
fn strings(value: &Value, max: usize) -> Result<Vec<String>> {
    unique_texts(value, max, 200)
}
fn unique_texts(value: &Value, max: usize, max_chars: usize) -> Result<Vec<String>> {
    let a = arr(value)?;
    ensure!(a.len() <= max, "Too many values");
    let out: Vec<_> = a
        .iter()
        .map(|v| text(v, max_chars))
        .collect::<Result<_>>()?;
    ensure!(
        out.iter().collect::<HashSet<_>>().len() == out.len(),
        "Repeated values"
    );
    Ok(out)
}
fn sections(value: &Value) -> Result<Vec<String>> {
    let out = strings(value, 7)?;
    ensure!(
        !out.is_empty() && out.iter().all(|s| SECS.contains(&s.as_str())),
        "Invalid sections"
    );
    Ok(out)
}
fn dt(value: &Value) -> Result<DateTime<Utc>> {
    value
        .as_str()
        .and_then(|s| s.parse().ok())
        .context("Invalid timestamp")
}
fn next_slot(now: DateTime<Utc>) -> DateTime<Utc> {
    slot(now) + Duration::hours(12)
}
fn issue_id(at: DateTime<Utc>) -> String {
    format!("issue_{}", at.format("%Y%m%d_%H"))
}
async fn event(
    db: &mut PgConnection,
    assignment: Option<&str>,
    job: Option<&str>,
    name: &str,
    detail: &Value,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO newsroom_events(assignment_id,job_key,event,detail) VALUES($1,$2,$3,$4)",
    )
    .bind(assignment)
    .bind(job)
    .bind(name)
    .bind(detail)
    .execute(db)
    .await?;
    Ok(())
}
async fn lock_job(db: &mut PgConnection, job: &Job) -> Result<()> {
    let active: Option<String> = sqlx::query_scalar(
        "SELECT j.key FROM newsroom_jobs j JOIN newsroom_assignments a ON a.id=j.assignment_id
         WHERE j.key=$1 AND j.lease_token=$2 AND j.lease_generation=$3
           AND j.state='running' AND j.lease_until > clock_timestamp()
           AND a.current_version=j.version FOR UPDATE OF j,a",
    )
    .bind(&job.key)
    .bind(&job.token)
    .bind(job.generation)
    .fetch_optional(db)
    .await?;
    ensure!(active.is_some(), "Job lease or assignment version expired");
    Ok(())
}
async fn set_status(pool: &PgPool, job: &Job, status: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    lock_job(&mut tx, job).await?;
    sqlx::query("UPDATE newsroom_assignment_versions SET status=$3,updated_at=now() WHERE assignment_id=$1 AND version=$2")
        .bind(&job.assignment).bind(job.version).bind(status).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

fn report_groups(report: &Value) -> (String, Option<String>) {
    let group = report["independenceGroup"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| report["sourceId"].as_str())
        .unwrap_or("")
        .to_owned();
    let syndication = report["syndicationGroup"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    (group, syndication)
}
// Reports sharing a publisher group or a syndication group constitute one source.
fn independent_count(reports: &[Value]) -> usize {
    let mut groups: Vec<(HashSet<String>, HashSet<String>)> = Vec::new();
    for report in reports {
        let (group, syndication) = report_groups(report);
        if group.is_empty() {
            continue;
        }
        let mut mine = (HashSet::from([group.to_lowercase()]), HashSet::new());
        if let Some(publisher) = report["publisher"].as_str() {
            if !publisher.trim().is_empty() {
                mine.0
                    .insert(format!("publisher:{}", publisher.trim().to_lowercase()));
            }
        }
        if let Some(s) = syndication {
            mine.1.insert(s.to_lowercase());
        }
        if let Some(summary) = report["summary"]
            .as_str()
            .filter(|s| s.chars().count() >= 60)
        {
            mine.1
                .insert(format!("summary:{}", summary.trim().to_lowercase()));
        }
        let mut i = 0;
        while i < groups.len() {
            if !mine.0.is_disjoint(&groups[i].0) || !mine.1.is_disjoint(&groups[i].1) {
                let (a, b) = groups.swap_remove(i);
                mine.0.extend(a);
                mine.1.extend(b);
                i = 0;
            } else {
                i += 1;
            }
        }
        groups.push(mine);
    }
    groups.len()
}
fn report_available(report: &Value, cutoff: DateTime<Utc>) -> bool {
    let Some(source) = report["sourceId"].as_str() else {
        return false;
    };
    let Some(url) = report["url"].as_str() else {
        return false;
    };
    dt(&report["discoveredAt"]).is_ok_and(|t| t <= cutoff)
        && (report["publishedAt"].is_null()
            || dt(&report["publishedAt"]).is_ok_and(|t| t <= cutoff))
        && retrieval::report_evidence_allowed(
            source,
            url,
            report["headline"].as_str().unwrap_or(""),
            report["summary"].as_str(),
        )
}
fn compact_candidate(mut c: Value, cutoff: DateTime<Utc>) -> Value {
    if let Some(reports) = c["reports"].as_array_mut() {
        for r in reports {
            let allowed = report_available(r, cutoff);
            r["eligibleForArticle"] = json!(allowed);
            r["hasReferenceImage"] = json!(
                allowed
                    && retrieval::has_reference_image(
                        r["sourceId"].as_str().unwrap_or(""),
                        r["url"].as_str().unwrap_or("")
                    )
            );

            r["primarySource"] = json!(
                allowed
                    && r["sourceId"]
                        .as_str()
                        .is_some_and(retrieval::primary_source)
            );
        }
    }
    c
}
fn validate_decision(d: &Value, candidate: &Value, cutoff: DateTime<Utc>) -> Result<Option<Value>> {
    let decision = text(&d["decision"], 32)?;
    ensure!(
        matches!(
            decision.as_str(),
            "commission" | "defer" | "request_sources" | "dismiss"
        ),
        "Invalid editorial decision"
    );
    ensure!(
        d["clusterId"] == candidate["id"] && d["snapshotId"] == candidate["snapshotId"],
        "Unknown cluster snapshot"
    );
    if decision != "commission" {
        return Ok(None);
    }
    let selected = strings(&d["selectedReportIds"], 6)?;
    let alternates = strings(&d["alternateReportIds"], 6)?;
    ensure!(!selected.is_empty(), "No selected reports");
    let all: Vec<_> = selected.iter().chain(&alternates).collect();
    ensure!(
        all.iter().collect::<HashSet<_>>().len() == all.len(),
        "Repeated report"
    );
    let reports = arr(&candidate["reports"])?;
    let mut chosen = Vec::new();
    for id in &all {
        let report = reports
            .iter()
            .find(|r| r["id"].as_str() == Some(id.as_str()))
            .context("Report does not belong to cluster snapshot")?;
        ensure!(
            report_available(report, cutoff),
            "Selected report is ineligible"
        );
        chosen.push(report.clone());
    }
    let primary = if independent_count(&chosen) < 2 {
        let report_id = text(&d["primaryReportId"], 128)?;
        let claim_type = text(&d["primaryClaimType"], 32)?;
        ensure!(
            matches!(claim_type.as_str(), "announcement" | "decision" | "result"),
            "Invalid primary scope"
        );
        ensure!(
            chosen.iter().any(|r| r["id"] == report_id
                && r["sourceId"]
                    .as_str()
                    .is_some_and(retrieval::primary_source)),
            "Single-source commission needs an explicitly eligible primary source"
        );
        Some((report_id, claim_type))
    } else {
        None
    };
    let kind = text(&d["kind"], 20)?;
    ensure!(
        matches!(kind.as_str(), "news" | "urgent" | "opinion"),
        "Invalid coverage type"
    );
    ensure!(
        primary.is_none() || kind != "opinion",
        "Opinion requires independent sources"
    );
    let priority = d["priority"]
        .as_i64()
        .filter(|n| (1..=100).contains(n))
        .context("Invalid priority")?;
    let section = sections(&d["sections"])?;
    let angle_key = match d.get("angleKey") {
        None | Some(Value::Null) => "primary".to_owned(),
        Some(v) => {
            let key = text(v, 80)?;
            ensure!(
                key.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
                "Invalid angle key"
            );
            key
        }
    };
    Ok(Some(
        json!({"clusterId":candidate["id"],"snapshotId":candidate["snapshotId"],
        "headline":text(&d["headline"],500)?,"angle":text(&d["angle"],2000)?,
        "selectedReportIds":selected,"alternateReportIds":alternates,"kind":kind,
        "sections":section,"priority":priority,"reason":text(&d["reason"],2000)?,
        "expectedEvidence":text(&d["expectedEvidence"],2000)?,"angleKey":angle_key,"reports":chosen,
        "primaryReportId":primary.as_ref().map(|p|&p.0),"primaryClaimType":primary.as_ref().map(|p|&p.1)}),
    ))
}
// Rank retrieval prospects only. A past full article can never stand in
// for the current article, independent sourcing or a fresh review.
async fn body_history(pool: &PgPool) -> Result<HashMap<String, bool>> {
    let rows: Vec<(String, bool)> = sqlx::query_as(
        "WITH recent AS (
            SELECT DISTINCT ON (report_id) source_id,report_id,retrieval_method
            FROM source_snapshots
            WHERE fetched_at > now() - interval '72 hours' AND completeness='complete'
              AND body_model_allowed AND article_evidence_allowed
            ORDER BY report_id,fetched_at DESC,id DESC
         )
         SELECT source_id,bool_or(retrieval_method IN ('static_html','publisher_api'))
         FROM recent GROUP BY source_id HAVING count(*)>=3 OR bool_or(retrieval_method IN ('static_html','publisher_api'))",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

fn evidence_priority(candidate: &Value, history: &HashMap<String, bool>) -> u8 {
    let mut rank = 2;
    for report in candidate["reports"].as_array().into_iter().flatten() {
        if report["eligibleForArticle"] != true {
            continue;
        }
        match report["sourceId"].as_str().and_then(|s| history.get(s)) {
            Some(true) => return 0,
            None => rank = 1,
            Some(false) => {}
        }
    }
    rank
}

async fn queue_recovered_hold(
    db: &mut PgConnection,
    key: &str,
    assignment: &str,
    version: i32,
    status: &str,
) -> Result<bool> {
    let updated = sqlx::query(
        "UPDATE newsroom_jobs SET state='pending',attempts=0,failure_count=0,
         first_started_at=NULL,lease_token=NULL,lease_until=NULL,due_at=now(),reason=NULL,updated_at=now()
         WHERE key=$1 AND state='held'",
    )
    .bind(key)
    .execute(&mut *db)
    .await?;
    if updated.rows_affected() != 1 {
        return Ok(false);
    }
    let updated = sqlx::query(
        "UPDATE newsroom_assignment_versions SET status=$3,updated_at=now()
         WHERE assignment_id=$1 AND version=$2 AND status='held'",
    )
    .bind(assignment)
    .bind(version)
    .bind(status)
    .execute(&mut *db)
    .await?;
    ensure!(updated.rows_affected() == 1, "Recovery assignment changed");
    Ok(true)
}

// Revisit current holds once per verified retrieval or response-contract fix.
async fn recover_evidence_holds(pool: &PgPool, edition_slot: DateTime<Utc>, target: usize) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(EDITOR_LOCK)
        .execute(&mut *tx)
        .await?;
    let existing: Vec<(String, Value)> = sqlx::query_as(
        "SELECT v.kind,v.commission FROM newsroom_assignment_versions v
         JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
         WHERE v.edition_slot=$1 AND v.status NOT IN ('held','superseded')",
    )
    .bind(edition_slot)
    .fetch_all(&mut *tx)
    .await?;
    let mut room = target
        .saturating_sub(existing.iter().filter(|(kind, _)| kind != "urgent").count())
        .min(24);
    if room == 0 {
        tx.commit().await?;
        return Ok(());
    }
    let mut coverage: Vec<_> = existing.iter().map(|(_, c)| Coverage::new(c)).collect();
    let candidates: Vec<(String, String, i32, Value, Value, bool, bool)> = sqlx::query_as(
        "SELECT j.key,j.assignment_id,j.version,v.commission,
           jsonb_agg(jsonb_build_object('reportId',s.report_id,'url',p.requested_url,
                 'extractor',p.extraction_version,'unavailable',p.http_metadata->>'pageUnavailable',
                 'outcome',s.outcome)),
           EXISTS (SELECT FROM newsroom_events e WHERE e.job_key=j.key
                AND e.event='extractor_recovery_queued' AND e.detail->>'extractor'=$2),
           EXISTS (SELECT FROM newsroom_events e WHERE e.job_key=j.key
                AND e.event='extractor_recovery_queued' AND e.detail->>'extractor'='bbc-rss-canonical-1')
         FROM newsroom_jobs j JOIN newsroom_assignment_versions v USING(assignment_id,version)
         JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
         JOIN newsroom_assignment_sources s ON s.assignment_id=j.assignment_id AND s.version=j.version
         LEFT JOIN source_snapshots p ON p.id=s.snapshot_id
         WHERE j.kind='writer' AND j.state='held' AND j.reason='Insufficient independent retrieved sources'
           AND v.status='held' AND v.kind<>'urgent' AND v.edition_slot=$1
           AND v.deadline>now() AND v.evidence IS NULL
           AND s.outcome IN ('usable','usable_alternate','article_mismatch')
           AND NOT EXISTS (SELECT FROM newsroom_drafts d WHERE d.assignment_id=j.assignment_id AND d.version=j.version)
         GROUP BY j.key,j.assignment_id,j.version,v.commission,v.priority
         HAVING bool_or(s.outcome='article_mismatch') OR (
            count(*) FILTER (WHERE s.outcome IN ('usable','usable_alternate'))>=2
            AND count(*) FILTER (WHERE p.retrieval_method IN ('static_html','publisher_api'))=0
            AND bool_or(p.retrieval_method='publisher_feed' AND p.http_metadata->>'pageUnavailable'='incomplete'
                         AND p.extraction_version<>$2))
         ORDER BY v.priority DESC,j.key",
    )
    .bind(edition_slot)
    .bind(retrieval::SCOPED_VERSION)
    .fetch_all(&mut *tx)
    .await?;
    for (key, assignment, version, commission, evidence, scoped_retried, bbc_retried) in candidates {
        if room == 0 {
            break;
        }
        let sources = arr(&evidence)?;
        let Some(reports) = commission["reports"].as_array() else {
            continue;
        };
        let bbc_mismatch = |report: &Value| {
            report["url"].as_str().and_then(|url| url::Url::parse(url).ok())
                .is_some_and(|url| retrieval::bbc_rss_tracking(&url))
                && sources.iter().any(|s| s["reportId"] == report["id"] && s["outcome"] == "article_mismatch")
        };
        let recovery = if !bbc_retried && reports.iter().any(bbc_mismatch) {
            "bbc-rss-canonical-1"
        } else if !scoped_retried && sources.iter().any(|s| {
            s["unavailable"] == "incomplete"
                && retrieval::improved_publisher_extractor(
                    s["url"].as_str().unwrap_or(""), s["extractor"].as_str().unwrap_or(""),
                )
        }) {
            retrieval::SCOPED_VERSION
        } else {
            continue;
        };
        let usable: Vec<_> = reports.iter()
            .filter(|r| report_available(r, edition_slot)
                && (sources.iter().any(|s| s["reportId"] == r["id"]
                    && matches!(s["outcome"].as_str(), Some("usable" | "usable_alternate")))
                    || (recovery == "bbc-rss-canonical-1" && bbc_mismatch(r))))
            .cloned()
            .collect();
        let signature = Coverage::new(&commission);
        if independent_count(&usable) < 2 || coverage.iter().any(|c| signature.same_as(c)) {
            continue;
        }
        if !queue_recovered_hold(&mut tx, &key, &assignment, version, "commissioned").await? {
            continue;
        }
        event(&mut tx, Some(&assignment), Some(&key), "extractor_recovery_queued",
              &json!({"extractor":recovery,"editionSlot":timestamp(edition_slot)})).await?;
        coverage.push(signature);
        room -= 1;
    }
    // The new claim-only response contract can repair citation-structure holds.
    // Retry each affected assignment once, preserving its frozen evidence.
    if room > 0 {
        let structurally_held: Vec<(String, String, i32, Value)> = sqlx::query_as(
            "SELECT j.key,j.assignment_id,j.version,v.commission
             FROM newsroom_jobs j JOIN newsroom_assignment_versions v USING(assignment_id,version)
             JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
             WHERE j.kind='writer' AND j.state='held' AND v.status='held'
               AND v.kind<>'urgent' AND v.edition_slot=$1 AND v.deadline>now() AND v.evidence IS NOT NULL
               AND j.reason IN ('Claim evidence is absent from paragraph citations',
                   'Paragraph citation sources differ from claims','Paragraph citation order or blocks differ from claims',
                   'Repeated paragraph source','Invalid claim target','Expected text','Expected an array')
               AND NOT EXISTS (SELECT FROM newsroom_drafts d WHERE d.assignment_id=j.assignment_id AND d.version=j.version)
               AND NOT EXISTS (SELECT FROM newsroom_events e WHERE e.job_key=j.key AND e.event='writer_contract_recovery_queued')
             ORDER BY v.priority DESC,j.key",
        )
        .bind(edition_slot)
        .fetch_all(&mut *tx)
        .await?;
        for (key, assignment, version, commission) in structurally_held {
            if room == 0 {
                break;
            }
            let signature = Coverage::new(&commission);
            if coverage.iter().any(|c| signature.same_as(c)) {
                continue;
            }
            if !queue_recovered_hold(&mut tx, &key, &assignment, version, "drafting").await? {
                continue;
            }
            event(&mut tx, Some(&assignment), Some(&key), "writer_contract_recovery_queued",
                &json!({"editionSlot":timestamp(edition_slot),"contract":"claims-only-1"})).await?;
            coverage.push(signature);
            room -= 1;
        }
    }
    tx.commit().await?;
    Ok(())
}

fn balanced_editor_candidates(
    mut available: Vec<(bool, Value)>,
    counts: &HashMap<String, i64>,
    limit: usize,
) -> Vec<Value> {
    let mut offered = counts.clone();
    let mut selected = Vec::new();
    while !available.is_empty() && selected.len() < limit {
        let position = available
            .iter()
            .enumerate()
            .min_by_key(|(index, (multiple, candidate))| {
                let section = candidate["section"].as_str().unwrap_or("");
                let count = offered.get(section).copied().unwrap_or(0);
                (count != 0, !*multiple, count, *index)
            })
            .unwrap()
            .0;
        let (_, candidate) = available.remove(position);
        if let Some(section) = candidate["section"].as_str() {
            *offered.entry(section.to_owned()).or_default() += 1;
        }
        selected.push(candidate);
    }
    selected
}

fn replacement_ceiling(requested: usize, deficit: i64) -> usize {
    model::commission_target(requested.saturating_add(deficit.clamp(0, 5) as usize))
}

// A manual launch late in a slot already used the upcoming reporting window.
// Leave the published issue visible while the next full shift gathers evidence.
async fn consumed_by_launch(pool: &PgPool, at: DateTime<Utc>) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM editions e JOIN newsroom_edition_plans p ON p.slot=e.scheduled_at
         WHERE e.scheduled_at=$1::timestamptz - interval '12 hours' AND e.published_at > $1::timestamptz - interval '6 hours'
           AND p.detail->>'launchCutoff' IS NOT NULL)",
    )
    .bind(at)
    .fetch_one(pool)
    .await?)
}

async fn editor(pool: &PgPool, current: bool, launch: bool) -> Result<Value> {
    let now = Utc::now();
    let edition_slot = if current || launch {
        slot(now)
    } else {
        next_slot(now)
    };
    let edition_slot = if !current && !launch && consumed_by_launch(pool, edition_slot).await? {
        next_slot(edition_slot)
    } else {
        edition_slot
    };
    let cutoff = if launch { now } else { edition_slot };
    // Launch work may retrieve sources until the end of this slot. Staging
    // independently checks every evidence timestamp against its own cutoff.
    let deadline = if launch { next_slot(now) } else { cutoff };
    let requested = number(
        "RED_LETTER_EDITOR_TARGET",
        number("RED_LETTER_ARTICLE_TARGET", 100, 1, 1000),
        1,
        1000,
    );
    let target = model::commission_target(requested);
    // A plan can have fewer distinct stories than approved assignments.
    // Replace only measured losses, within the existing provider ceiling.
    let deficit: Option<i64> = sqlx::query_scalar(
        "SELECT greatest(0, (detail->'capacity'->>'reviewedAssignments')::bigint -
                            (detail->'capacity'->>'approvedNew')::bigint)
         FROM newsroom_edition_plans WHERE slot=$1 AND state IN ('held','staged')
           AND updated_at > now()-interval '10 minutes'
           AND detail->'capacity'->>'requested'=$2
           AND detail->'capacity' ? 'reviewedAssignments'
           AND (detail->'capacity'->>'approvedNew')::bigint < $3",
    )
    .bind(edition_slot)
    .bind(requested.to_string())
    .bind(target as i64)
    .fetch_optional(pool)
    .await?;
    let target = replacement_ceiling(requested, deficit.unwrap_or(0));
    // Recovery is independent of a new model decision or current API quota.
    recover_evidence_holds(pool, edition_slot, target).await?;
    let occupied: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM newsroom_assignment_versions v JOIN newsroom_assignments a
         ON a.id=v.assignment_id AND a.current_version=v.version
         WHERE v.edition_slot=$1 AND v.status NOT IN ('held','superseded','published') AND v.kind <> 'urgent'",
    )
    .bind(edition_slot)
    .fetch_one(pool)
    .await?;
    let remaining = target.saturating_sub(occupied as usize);
    let urgent_budget = if model::free_profile() {
        0
    } else {
        number("RED_LETTER_URGENT_TARGET", 5, 0, 100)
    };
    let urgent_used: i64 = sqlx::query_scalar("SELECT count(*) FROM newsroom_assignment_versions v JOIN newsroom_assignments a
        ON a.id=v.assignment_id AND a.current_version=v.version WHERE v.kind='urgent' AND v.edition_slot=$1
        AND v.status NOT IN ('held','superseded')").bind(edition_slot).fetch_one(pool).await?;
    let urgent_remaining = urgent_budget.saturating_sub(urgent_used as usize);
    if remaining == 0 && urgent_remaining == 0 {
        return Ok(json!({"state":"target_reached","editionSlot":timestamp(edition_slot)}));
    }
    let prior: Vec<(String, String, String, i32, String)> = sqlx::query_as(
        "SELECT a.cluster_id,a.angle_key,v.cluster_snapshot_id,a.current_version,v.status
         FROM newsroom_assignments a JOIN newsroom_assignment_versions v
         ON v.assignment_id=a.id AND v.version=a.current_version",
    )
    .fetch_all(pool)
    .await?;
    let review_revision =
        setting("RED_LETTER_EDITOR_REVIEW_REVISION").unwrap_or_else(|| "initial".into());
    let sources = retrieval::evidence_sources()?;
    let considered: Vec<String> = sqlx::query_scalar(
        "WITH decisions AS MATERIALIZED (
           SELECT DISTINCT detail->>'snapshotId' AS id FROM newsroom_events
           WHERE event='editor_decision' AND detail->>'editionSlot'=$1
             AND detail->>'decision' IN ('commission','defer','request_sources','dismiss')
             AND COALESCE((detail->>'launch')::boolean,false)=$2
             AND COALESCE(detail->>'reviewRevision','initial')=$3
         )
         SELECT id FROM decisions WHERE id IS NOT NULL
         UNION
         SELECT c.current_snapshot_id
         FROM decisions d JOIN discovery_cluster_snapshots old ON old.id=d.id
         JOIN discovery_clusters c ON c.id=old.cluster_id
         WHERE c.current_snapshot_id IS NOT NULL
           AND NOT EXISTS (
             SELECT FROM discovery_snapshot_reports r
             WHERE r.snapshot_id=c.current_snapshot_id AND r.report->>'sourceId'=ANY($4::text[])
               AND NOT EXISTS (
                 SELECT FROM discovery_snapshot_reports prior
                 WHERE prior.snapshot_id=old.id AND prior.report_id=r.report_id
                   AND prior.metadata_hash IS NOT DISTINCT FROM r.metadata_hash
                   AND prior.report IS NOT DISTINCT FROM r.report
               )
           )",
    )
    .bind(timestamp(edition_slot))
    .bind(launch)
    .bind(&review_revision)
    .bind(&sources)
    .fetch_all(pool)
    .await?;
    let counts: Vec<(String,i64)> = sqlx::query_as(
        "SELECT s,count(*) FROM newsroom_assignment_versions v JOIN newsroom_assignments a
         ON a.id=v.assignment_id AND a.current_version=v.version CROSS JOIN LATERAL unnest(v.sections) s
         WHERE v.edition_slot=$1 AND v.status NOT IN ('held','superseded','published') GROUP BY s"
    ).bind(edition_slot).fetch_all(pool).await?;
    let counts: HashMap<_, _> = counts.into_iter().collect();
    let raw = discovery::clusters_for_editor(pool, 500, &sources, &considered).await?;
    let limit = number("RED_LETTER_EDITOR_BATCH", 40, 1, 100)
        .min((remaining + urgent_remaining).saturating_mul(3).max(1));
    let history = body_history(pool).await?;
    let mut available = Vec::new();
    let mut represented = HashSet::new();
    let mut promising = 0usize;
    for c in raw {
        let cluster = c["id"].as_str().unwrap_or("");
        let snapshot = c["snapshotId"].as_str().unwrap_or("");
        if cluster.is_empty() || snapshot.is_empty() {
            continue;
        }
        let c = compact_candidate(c, cutoff);
        let eligible = c["reports"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["eligibleForArticle"] == true)
            .cloned()
            .collect::<Vec<_>>();
        let multiple = independent_count(&eligible) >= 2;
        if !multiple && !eligible.iter().any(|r| r["primarySource"] == true) {
            continue;
        }
        if let Some(section) = c["section"].as_str() {
            represented.insert(section.to_owned());
        }
        if evidence_priority(&c, &history) < 2 {
            promising += 1;
        }
        available.push((multiple, c));
        if promising >= limit.saturating_mul(8)
            && SECS.iter().all(|section| {
                counts.get(*section).copied().unwrap_or(0) > 0 || represented.contains(*section)
            })
        {
            break;
        }
    }
    // Desk balance and corroboration still apply within each tier.
    available.sort_by_cached_key(|(_, c)| evidence_priority(c, &history));
    let split = available.partition_point(|(_, c)| evidence_priority(c, &history) < 2);
    let briefs = available.split_off(split);
    let mut candidates = balanced_editor_candidates(available, &counts, limit);
    if candidates.len() < limit {
        let mut offered = counts.clone();
        for c in &candidates {
            if let Some(section) = c["section"].as_str() {
                *offered.entry(section.to_owned()).or_default() += 1;
            }
        }
        candidates.extend(balanced_editor_candidates(briefs, &offered, limit - candidates.len()));
    }
    for candidate in &mut candidates {
        if let Some(reports) = candidate["reports"].as_array_mut() {
            for report in reports {
                if let Some(full) = report["sourceId"].as_str().and_then(|id| history.get(id)) {
                    report["recentFullPageSuccess"] = json!(full);
                }
            }
        }
    }
    if candidates.is_empty() {
        return Ok(json!({"state":"no_candidates","editionSlot":timestamp(edition_slot)}));
    }
    let recent_coverage: Vec<String> = sqlx::query_scalar(
        "SELECT v.commission->>'headline' FROM newsroom_assignment_versions v
         JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
         WHERE v.edition_slot BETWEEN $1 - interval '12 hours' AND $1 AND v.status NOT IN ('held','superseded')
         ORDER BY v.edition_slot DESC,v.priority DESC LIMIT 150")
        .bind(edition_slot).fetch_all(pool).await?;
    let input = json!({"role":"editor","editionSlot":timestamp(edition_slot),"cutoff":timestamp(cutoff),
        "mode":mode()?,"target":target,"remaining":remaining,"urgentRemaining":urgent_remaining,"sections":SECS,"sectionCounts":counts,
        "sectionTarget":(target+6)/7,"priorCoverage":prior.iter().filter(|p| candidates.iter().any(|c| c["id"] == p.0))
            .map(|(c,a,s,v,status)| json!({"clusterId":c,"angleKey":a,"snapshotId":s,"version":v,"status":status})).collect::<Vec<_>>(),
        "recentCoverage":recent_coverage,"candidates":candidates});
    let (response, model_call) = model::call_tracked(pool, "editor", None, &input).await?;
    let decisions = arr(&response["decisions"])?;
    ensure!(
        decisions.len() <= candidates.len(),
        "Too many editorial decisions"
    );
    let mut seen = HashSet::new();
    let mut prepared = Vec::new();
    let mut rejected = Vec::new();
    for d in decisions {
        let checked = (|| -> Result<Option<Value>> {
            let cluster = text(&d["clusterId"], 128)?;
            ensure!(seen.insert(cluster.clone()), "Repeated editorial decision");
            let candidate = candidates
                .iter()
                .find(|c| c["id"].as_str() == Some(cluster.as_str()))
                .context("Unknown editorial cluster")?;
            validate_decision(d, candidate, cutoff)
        })();
        match checked {
            Ok(commission) => prepared.push((d.clone(), commission)),
            Err(error) => rejected.push(json!({
                "clusterId":d["clusterId"],"snapshotId":d["snapshotId"],
                "editionSlot":timestamp(edition_slot),"reason":format!("{error:#}")
            })),
        }
    }
    // The model runs outside the lock. Recheck capacity and uniqueness at commit.
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(EDITOR_LOCK)
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(discovery::CLUSTER_LOCK)
        .execute(&mut *tx)
        .await?;
    for detail in &rejected {
        event(&mut tx, None, None, "editor_decision_rejected", detail).await?;
    }
    let occupied: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM newsroom_assignment_versions v JOIN newsroom_assignments a
         ON a.id=v.assignment_id AND a.current_version=v.version
         WHERE v.edition_slot=$1 AND v.status NOT IN ('held','superseded','published') AND v.kind <> 'urgent'",
    )
    .bind(edition_slot)
    .fetch_one(&mut *tx)
    .await?;
    let mut room = target.saturating_sub(occupied as usize);
    let urgent_used: i64 = sqlx::query_scalar("SELECT count(*) FROM newsroom_assignment_versions v JOIN newsroom_assignments a
        ON a.id=v.assignment_id AND a.current_version=v.version WHERE v.kind='urgent' AND v.edition_slot=$1
        AND v.status NOT IN ('held','superseded')").bind(edition_slot).fetch_one(&mut *tx).await?;
    let mut urgent_room = urgent_budget.saturating_sub(urgent_used as usize);
    prepared.sort_by_key(|(_, v)| {
        std::cmp::Reverse(v.as_ref().and_then(|c| c["priority"].as_i64()).unwrap_or(0))
    });
    let existing: Vec<Value> = sqlx::query_scalar(
        "SELECT v.commission FROM newsroom_assignment_versions v
         JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
         WHERE v.edition_slot=$1 AND v.status NOT IN ('held','superseded')",
    )
    .bind(edition_slot)
    .fetch_all(&mut *tx)
    .await?;
    let mut coverage: Vec<_> = existing.iter().map(Coverage::new).collect();
    let mut commissioned = 0;
    let mut accepted = 0;
    for (decision, commission) in prepared {
        let cluster = decision["clusterId"].as_str().unwrap();
        let Some(c) = commission else {
            event(
                &mut tx,
                None,
                None,
                "editor_decision",
                &json!({"clusterId":cluster,"snapshotId":decision["snapshotId"],
                "editionSlot":timestamp(edition_slot),"launch":launch,"reviewRevision":review_revision,"decision":decision["decision"]}),
            )
            .await?;
            accepted += 1;
            continue;
        };
        if (c["kind"] == "urgent" && urgent_room == 0) || (c["kind"] != "urgent" && room == 0) {
            continue;
        }
        let current_snapshot: Option<String> =
            sqlx::query_scalar("SELECT current_snapshot_id FROM discovery_clusters WHERE id=$1")
                .bind(cluster)
                .fetch_one(&mut *tx)
                .await?;
        if current_snapshot.as_deref() != c["snapshotId"].as_str() {
            continue;
        }
        let signature = Coverage::new(&c);
        if coverage.iter().any(|other| signature.same_as(other)) {
            event(&mut tx, None, None, "editor_decision",
                &json!({"clusterId":cluster,"snapshotId":c["snapshotId"],
                "editionSlot":timestamp(edition_slot),"launch":launch,"reviewRevision":review_revision,
                "decision":"dismiss","reason":"Overlapping coverage in this edition"})).await?;
            continue;
        }
        let angle = c["angleKey"].as_str().unwrap();
        let previous: Option<(i32,String,String)> = sqlx::query_as(
            "SELECT a.current_version,v.status,v.cluster_snapshot_id FROM newsroom_assignments a
             JOIN newsroom_assignment_versions v ON v.assignment_id=a.id AND v.version=a.current_version
             WHERE a.cluster_id=$1 AND a.angle_key=$2 FOR UPDATE OF a"
        ).bind(cluster).bind(angle).fetch_optional(&mut *tx).await?;
        if previous.as_ref().is_some_and(|(_, status, snap)| {
            status != "held" || snap == c["snapshotId"].as_str().unwrap()
        }) {
            continue;
        }
        let identity = format!("{cluster}:{angle}");
        let assignment = id("assign", &identity);
        let article = id("story", &identity);
        let version = previous.as_ref().map_or(1, |(v, _, _)| v + 1);
        if version == 1 {
            sqlx::query("INSERT INTO newsroom_assignments(id,article_id,cluster_id,angle_key,current_version) VALUES($1,$2,$3,$4,1)")
                .bind(&assignment).bind(&article).bind(cluster).bind(angle).execute(&mut *tx).await?;
        } else {
            sqlx::query("UPDATE newsroom_assignment_versions SET status='superseded',updated_at=now() WHERE assignment_id=$1 AND version=$2")
                .bind(&assignment).bind(version-1).execute(&mut *tx).await?;
            sqlx::query("UPDATE newsroom_assignments SET current_version=$2 WHERE id=$1")
                .bind(&assignment)
                .bind(version)
                .execute(&mut *tx)
                .await?;
        }
        let section = sections(&c["sections"])?;
        sqlx::query("INSERT INTO newsroom_assignment_versions(assignment_id,version,cluster_snapshot_id,edition_slot,deadline,kind,priority,sections,commission,status)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,'commissioned')")
            .bind(&assignment).bind(version).bind(c["snapshotId"].as_str().unwrap()).bind(edition_slot).bind(deadline)
            .bind(c["kind"].as_str().unwrap()).bind(c["priority"].as_i64().unwrap() as i32).bind(&section).bind(&c)
            .execute(&mut *tx).await?;
        let selected = strings(&c["selectedReportIds"], 6)?;
        let alternate = strings(&c["alternateReportIds"], 6)?;
        for (position, report) in selected.iter().chain(&alternate).enumerate() {
            sqlx::query("INSERT INTO newsroom_assignment_sources(assignment_id,version,report_id,position,selected) VALUES($1,$2,$3,$4,$5)")
                .bind(&assignment).bind(version).bind(report).bind(position as i32).bind(position < selected.len())
                .execute(&mut *tx).await?;
        }
        let key = format!("writer:{assignment}:{version}");
        sqlx::query("INSERT INTO newsroom_jobs(key,kind,assignment_id,version,state,priority) VALUES($1,'writer',$2,$3,'pending',$4)")
            .bind(&key).bind(&assignment).bind(version).bind(c["priority"].as_i64().unwrap() as i32)
            .execute(&mut *tx).await?;
        event(&mut tx, Some(&assignment), Some(&key), "commissioned", &c).await?;
        event(
            &mut tx,
            Some(&assignment),
            Some(&key),
            "editor_decision",
            &json!({"clusterId":cluster,"snapshotId":c["snapshotId"],
            "editionSlot":timestamp(edition_slot),"launch":launch,"reviewRevision":review_revision,"decision":"commission"}),
        )
        .await?;
        if c["kind"] != "urgent" {
            room = room.saturating_sub(1);
        } else {
            urgent_room = urgent_room.saturating_sub(1);
        }
        coverage.push(signature);
        commissioned += 1;
        accepted += 1;
    }
    model::decision(&mut tx, model_call, accepted).await?;
    tx.commit().await?;
    Ok(
        json!({"state":"complete","commissioned":commissioned,"rejected":rejected.len(),"editionSlot":timestamp(edition_slot)}),
    )
}

struct Job {
    key: String,
    kind: String,
    assignment: String,
    version: i32,
    token: String,
    generation: i64,
    attempts: i32,
}
async fn claim(pool: &PgPool) -> Result<Option<Job>> {
    // Bound the number of exhausted jobs drained in one pass.
    for _ in 0..100 {
        let mut tx = pool.begin().await?;
        let row: Option<(String,String,String,i32,i32,i32,i64,bool)> = sqlx::query_as(
            "SELECT j.key,j.kind,j.assignment_id,j.version,j.attempts,j.failure_count,j.lease_generation,
                    j.state='running'
             FROM newsroom_jobs j JOIN newsroom_assignment_versions v
               ON v.assignment_id=j.assignment_id AND v.version=j.version
             WHERE ((j.state='pending' AND j.due_at <= clock_timestamp())
                OR (j.state='running' AND j.lease_until <= clock_timestamp()))
               AND (j.kind='revalidate' OR CASE WHEN v.status='validating' THEN $3 ELSE $2 END)
             ORDER BY CASE
               WHEN NOT $1 OR j.kind='revalidate' OR v.kind='urgent' THEN 0
               WHEN EXISTS (
                  SELECT 1 FROM unnest(v.sections) section
                  WHERE NOT EXISTS (
                    SELECT 1 FROM newsroom_assignment_versions ready
                    JOIN newsroom_assignments a ON a.id=ready.assignment_id AND a.current_version=ready.version
                    WHERE ready.edition_slot <= v.edition_slot
                      AND ready.status IN ('ready','staged','published') AND section=ANY(ready.sections)
                  )
               ) THEN 1 ELSE 2 END,
               j.attempts,j.priority DESC,j.due_at,j.key FOR UPDATE OF j SKIP LOCKED LIMIT 1"
        ).bind(model::free_profile()).bind(model::ready_for("writer"))
         .bind(model::ready_for("validator")).fetch_optional(&mut *tx).await?;
        let Some((key, kind, assignment, version, attempts, mut failures, generation, reclaimed)) =
            row
        else {
            return Ok(None);
        };
        if reclaimed {
            failures += 1;
            sqlx::query("UPDATE newsroom_job_attempts SET outcome='abandoned',finished_at=clock_timestamp(),
                         reason='lease_expired' WHERE job_key=$1 AND generation=$2 AND outcome='running'")
                .bind(&key).bind(generation).execute(&mut *tx).await?;
        }
        let too_old: bool = sqlx::query_scalar(
            "SELECT COALESCE(first_started_at <= clock_timestamp()-$2*interval '1 hour',false)
             FROM newsroom_jobs WHERE key=$1",
        )
        .bind(&key)
        .bind(MAX_JOB_AGE_HOURS)
        .fetch_one(&mut *tx)
        .await?;
        if failures >= MAX_ATTEMPTS || attempts >= MAX_CLAIMS || too_old {
            let reason = if too_old {
                "job_age_exhausted"
            } else if attempts >= MAX_CLAIMS {
                "job_claims_exhausted"
            } else {
                "job_failures_exhausted"
            };
            sqlx::query("UPDATE newsroom_jobs SET state='held',reason=$2,lease_token=NULL,
                         lease_until=NULL,failure_count=$3,updated_at=clock_timestamp() WHERE key=$1")
                .bind(&key).bind(reason).bind(failures).execute(&mut *tx).await?;
            sqlx::query("UPDATE newsroom_assignment_versions SET status='held',
                         failures=failures || $3::jsonb,updated_at=clock_timestamp()
                         WHERE assignment_id=$1 AND version=$2 AND status NOT IN ('published','superseded')")
                .bind(&assignment).bind(version).bind(json!([reason])).execute(&mut *tx).await?;
            event(
                &mut tx,
                Some(&assignment),
                Some(&key),
                "held",
                &json!({"reason":reason}),
            )
            .await?;
            tx.commit().await?;
            continue;
        }
        let token = id(
            "lease",
            &format!(
                "{key}:{}:{}",
                generation + 1,
                Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ),
        );
        let new_generation = generation + 1;
        sqlx::query("UPDATE newsroom_jobs SET state='running',attempts=attempts+1,
                     lease_generation=$3,lease_token=$2,lease_until=clock_timestamp()+interval '3 minutes',
                     first_started_at=COALESCE(first_started_at,clock_timestamp()),
                     failure_count=$4,updated_at=clock_timestamp() WHERE key=$1")
            .bind(&key).bind(&token).bind(new_generation).bind(failures).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO newsroom_job_attempts(job_key,generation) VALUES($1,$2)")
            .bind(&key)
            .bind(new_generation)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Some(Job {
            key,
            kind,
            assignment,
            version,
            token,
            generation: new_generation,
            attempts: attempts + 1,
        }));
    }
    Ok(None)
}
async fn owned(pool: &PgPool, job: &Job) -> Result<()> {
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM newsroom_jobs j JOIN newsroom_assignments a ON a.id=j.assignment_id
          WHERE j.key=$1 AND j.state='running' AND j.lease_token=$2 AND j.lease_generation=$3
            AND j.lease_until > clock_timestamp() AND a.current_version=j.version)"
    ).bind(&job.key).bind(&job.token).bind(job.generation).fetch_one(pool).await?;
    ensure!(active, "Job lease expired");
    Ok(())
}
async fn finish_job(pool: &PgPool, job: &Job, result: &Result<()>) -> Result<()> {
    let deferred = result
        .as_ref()
        .err()
        .and_then(|error| error.downcast_ref::<model::Deferred>());
    let mut tx = pool.begin().await?;
    let job_state: Option<(i32, String)> = sqlx::query_as(
        "SELECT j.failure_count,v.status FROM newsroom_jobs j
         JOIN newsroom_assignment_versions v ON v.assignment_id=j.assignment_id AND v.version=j.version
         WHERE j.key=$1 AND j.lease_token=$2 AND j.lease_generation=$3
           AND j.state='running' AND j.lease_until > clock_timestamp() FOR UPDATE OF j"
    ).bind(&job.key).bind(&job.token).bind(job.generation).fetch_optional(&mut *tx).await?;
    let Some((failures, assignment_status)) = job_state else {
        return Ok(());
    };
    let (state, outcome, reason, delay, new_failures) = match result {
        Ok(()) if assignment_status == "held" => ("held", "held", None, 0_i64, failures),
        Ok(()) => ("succeeded", "succeeded", None, 0_i64, failures),
        Err(error) if deferred.is_some() => (
            "pending",
            "deferred",
            Some(error.to_string()),
            deferred.unwrap().seconds.clamp(30, 25 * 3600),
            failures,
        ),
        Err(error) => {
            let reason = format!("{error:#}").chars().take(500).collect::<String>();
            let count = failures + 1;
            if count >= MAX_ATTEMPTS {
                ("held", "held", Some(reason), 0, count)
            } else {
                (
                    "pending",
                    "retry",
                    Some(reason),
                    60_i64 * (1_i64 << (count - 1).clamp(0, 5)),
                    count,
                )
            }
        }
    };
    sqlx::query("UPDATE newsroom_jobs SET state=$2,reason=$3,due_at=clock_timestamp()+$4*interval '1 second',
                 lease_token=NULL,lease_until=NULL,failure_count=$5,updated_at=clock_timestamp() WHERE key=$1")
        .bind(&job.key).bind(state).bind(&reason).bind(delay).bind(new_failures).execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE newsroom_job_attempts SET outcome=$3,reason=$4,finished_at=clock_timestamp()
                 WHERE job_key=$1 AND generation=$2 AND outcome='running'",
    )
    .bind(&job.key)
    .bind(job.generation)
    .bind(outcome)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if state == "held" && reason.is_some() {
        sqlx::query("UPDATE newsroom_assignment_versions SET status='held',failures=failures || $3::jsonb,updated_at=clock_timestamp()
                     WHERE assignment_id=$1 AND version=$2 AND status NOT IN ('published','superseded')")
            .bind(&job.assignment).bind(job.version).bind(json!([reason])).execute(&mut *tx).await?;
    }
    event(
        &mut tx,
        Some(&job.assignment),
        Some(&job.key),
        outcome,
        &json!({"reason":reason,"attempt":job.attempts,"generation":job.generation}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
async fn retrieve_for_cutoff(pool: &PgPool, report: &str, cutoff: DateTime<Utc>) -> Result<Value> {
    if cutoff <= Utc::now() {
        let snapshots: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM source_snapshots WHERE report_id=$1 AND fetched_at <= $2
             AND (published_at IS NULL OR published_at <= $2) AND (modified_at IS NULL OR modified_at <= $2)
             ORDER BY fetched_at DESC,id LIMIT 10"
        ).bind(report).bind(cutoff).fetch_all(pool).await?;
        for snapshot in snapshots {
            if retrieval::evidence_allowed(pool, &snapshot).await? {
                if let Ok(pack) = retrieval::load_snapshot(pool, &snapshot).await {
                    return Ok(pack);
                }
            }
        }
        bail!("No eligible source snapshot was received by the edition cutoff");
    }
    retrieval::retrieve(pool, report).await
}
async fn retrieve_reports(
    pool: &PgPool,
    job: &Job,
    commission: &Value,
    cutoff: DateTime<Utc>,
) -> Result<(Vec<Value>, Vec<Value>)> {
    let selected = strings(&commission["selectedReportIds"], 6)?;
    let alternates = strings(&commission["alternateReportIds"], 6)?;
    let mut packs = Vec::new();
    let mut failures = Vec::new();
    let mut failed_selected = 0usize;
    // Retrieval has its own global concurrency and per-host limits.
    let mut tasks = JoinSet::new();
    for (position, report) in selected.iter().cloned().enumerate() {
        let pool = pool.clone();
        tasks.spawn(async move {
            let result = retrieve_for_cutoff(&pool, &report, cutoff).await;
            (position, report, result)
        });
    }
    let mut results = Vec::new();
    while let Some(task) = tasks.join_next().await {
        results.push(task.context("Retrieval task failed")?);
    }
    results.sort_by_key(|(position, _, _)| *position);
    async fn record(
        pool: &PgPool,
        job: &Job,
        report: &str,
        snapshot: Option<&str>,
        outcome: &str,
    ) -> Result<()> {
        let mut tx = pool.begin().await?;
        lock_job(&mut tx, job).await?;
        sqlx::query(
            "UPDATE newsroom_assignment_sources SET snapshot_id=$4,outcome=$5
            WHERE assignment_id=$1 AND version=$2 AND report_id=$3",
        )
        .bind(&job.assignment)
        .bind(job.version)
        .bind(report)
        .bind(snapshot)
        .bind(outcome)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
    fn acceptable(pack: &Value, cutoff: DateTime<Utc>) -> bool {
        pack["eligibleForArticle"] == true
            && dt(&pack["fetchedAt"]).is_ok_and(|t| t <= cutoff)
            && ["publishedAt", "modifiedAt"]
                .iter()
                .all(|k| pack[*k].is_null() || dt(&pack[*k]).is_ok_and(|t| t <= cutoff))
            && pack["blocks"].as_array().is_some_and(|a| !a.is_empty())
    }
    for (_, report, result) in results {
        match result {
            Ok(pack) if acceptable(&pack, cutoff) => {
                let snapshot = text(&pack["snapshotId"], 128)?;
                if retrieval::evidence_allowed(pool, &snapshot).await? {
                    record(pool, job, &report, Some(&snapshot), "usable").await?;
                    packs.push(pack);
                } else {
                    record(pool, job, &report, Some(&snapshot), "ineligible").await?;
                    failures.push(json!({"reportId":report,"reason":"ineligible"}));
                    failed_selected += 1;
                }
            }
            other => {
                let reason = match other {
                    Err(e) => e
                        .downcast_ref::<retrieval::RetrievalError>()
                        .map(|e| e.0)
                        .unwrap_or("retrieval_failed"),
                    Ok(_) => "outside_cutoff_or_ineligible",
                };
                record(pool, job, &report, None, reason).await?;
                failures.push(json!({"reportId":report,"reason":reason}));
                failed_selected += 1;
            }
        }
    }
    for report in alternates {
        if failed_selected == 0 && sufficient(&packs, commission) {
            let full: Vec<_> = packs.iter().filter(|pack| full_page(pack)).cloned().collect();
            if pack_independence(&full, commission) >= 2 || primary_pack(&packs, commission).is_some() {
                break;
            }
            // Use a selected alternate with demonstrated full-page prospects
            // to supplement briefs when independent full articles are scarce.
            let promising = commission["reports"].as_array().is_some_and(|reports| {
                reports.iter().any(|r| r["id"] == report && r["recentFullPageSuccess"] == true)
            });
            if !promising {
                continue;
            }
        }
        let result = retrieve_for_cutoff(pool, &report, cutoff).await;
        match result {
            Ok(pack) if acceptable(&pack, cutoff) => {
                let snapshot = text(&pack["snapshotId"], 128)?;
                if retrieval::evidence_allowed(pool, &snapshot).await? {
                    record(pool, job, &report, Some(&snapshot), "usable_alternate").await?;
                    packs.push(pack);
                    failed_selected = failed_selected.saturating_sub(1);
                } else {
                    record(pool, job, &report, Some(&snapshot), "ineligible").await?;
                    failures.push(json!({"reportId":report,"reason":"ineligible"}));
                }
            }
            other => {
                let reason = match other {
                    Err(e) => e
                        .downcast_ref::<retrieval::RetrievalError>()
                        .map(|e| e.0)
                        .unwrap_or("retrieval_failed"),
                    Ok(_) => "outside_cutoff_or_ineligible",
                };
                record(pool, job, &report, None, reason).await?;
                failures.push(json!({"reportId":report,"reason":reason}));
            }
        }
    }
    ensure!(
        sufficient(&packs, commission),
        "Insufficient independent retrieved sources"
    );
    Ok((packs, failures))
}
fn pack_independence(packs: &[Value], commission: &Value) -> usize {
    let reports: Vec<Value> = packs
        .iter()
        .filter_map(|p| {
            commission["reports"]
                .as_array()?
                .iter()
                .find(|r| r["id"] == p["reportId"])
                .cloned()
        })
        .collect();
    independent_count(&reports)
}
fn primary_pack<'a>(packs: &'a [Value], commission: &Value) -> Option<&'a Value> {
    let report_id = commission["primaryReportId"].as_str()?;
    if !matches!(
        commission["primaryClaimType"].as_str(),
        Some("announcement" | "decision" | "result")
    ) {
        return None;
    }
    let report = commission["reports"]
        .as_array()?
        .iter()
        .find(|r| r["id"] == report_id)?;
    let source = report["sourceId"].as_str()?;
    let url = report["url"].as_str()?;
    if !retrieval::primary_source(source) || !retrieval::source_eligible(source, url) {
        return None;
    }
    packs.iter().find(|p| p["reportId"] == report_id)
}
fn sufficient(packs: &[Value], commission: &Value) -> bool {
    (pack_independence(packs, commission) >= 2 || primary_pack(packs, commission).is_some())
        && full_evidence_sufficient(packs)
}
fn full_evidence_sufficient(packs: &[Value]) -> bool {
    setting("RED_LETTER_REQUIRE_FULL_ARTICLE_EVIDENCE").as_deref() != Some("true")
        || packs.iter().any(full_page)
}
fn full_page(pack: &Value) -> bool {
    matches!(
        pack["evidenceMode"].as_str(),
        Some("publisher_api" | "static_html")
    )
}
fn substantial_coverage(packs: &[Value], commission: &Value) -> bool {
    let detailed: Vec<_> = packs
        .iter()
        .filter(|pack| {
            full_page(pack)
                && pack["blocks"].as_array().is_some_and(|blocks| {
                    blocks
                        .iter()
                        .filter_map(|block| block["text"].as_str())
                        .map(|text| text.split_whitespace().count())
                        .sum::<usize>()
                        >= 250
                })
        })
        .cloned()
        .collect();
    pack_independence(&detailed, commission) >= 2
}
fn plain_paragraph(value: &Value) -> Result<String> {
    let s = text(value, 4000)?;
    ensure!(
        !s.contains('\n')
            && !s.contains('\r')
            && !s.contains('<')
            && !s.contains('>')
            && !s.contains("](")
            && !s.starts_with('#')
            && !s.starts_with("- "),
        "Paragraph must be plain text"
    );
    Ok(s)
}
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}
fn copied(draft: &str, source: &str) -> bool {
    const N: usize = 14;
    let a = words(draft);
    let b = words(source);
    if a.len() < N || b.len() < N {
        return false;
    }
    let ngrams: HashSet<Vec<String>> = b.windows(N).map(|w| w.to_vec()).collect();
    a.windows(N).any(|w| ngrams.contains(w))
}
struct CheckedDraft {
    headline: String,
    summary: String,
    sections: Vec<String>,
    kind: String,
    paragraphs: Vec<String>,
    claims: HashMap<String, Vec<Value>>,
    source_order: Vec<String>,
    paragraph_citations: Vec<Value>,
    hero: Option<String>,
    inline: Vec<(usize, String)>,
}
fn context_hash(sources: &[Value]) -> String {
    format!(
        "{:x}",
        Sha256::digest(json!(sources).to_string().as_bytes())
    )
}

// Some providers return a paragraph number as the target. Normalize only
// representations whose text and supplied evidence pass the full claim check.
fn normalize_writer_draft(draft: Value, sources: &[Value]) -> Value {
    let normalize = || -> Result<Value> {
        let mut candidate = draft.clone();
        let count = arr(&candidate["paragraphs"])?.len();
        let claims = candidate["claims"]
            .as_array_mut()
            .context("Missing claims")?;
        let mut citations: Vec<Vec<(String, Vec<String>)>> = vec![Vec::new(); count];
        for claim in claims {
            let number = claim["target"].as_u64().or_else(|| {
                claim["target"].as_str().and_then(|s| {
                    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                        s.parse::<u64>().ok()
                    } else {
                        None
                    }
                })
            });
            if let Some(n) = number {
                ensure!(n > 0 && n <= count as u64, "Invalid claim paragraph");
                ensure!(
                    claim["paragraph"].is_null() || claim["paragraph"].as_u64() == Some(n),
                    "Conflicting claim paragraph"
                );
                claim["target"] = json!("paragraph");
                claim["paragraph"] = json!(n);
            }
            if claim["target"] != "paragraph" {
                continue;
            }
            let n = claim["paragraph"]
                .as_u64()
                .context("Missing claim paragraph")?;
            ensure!(n > 0 && n <= count as u64, "Invalid claim paragraph");
            let entries = &mut citations[n as usize - 1];
            for reference in arr(&claim["evidence"])? {
                let snapshot = text(&reference["snapshotId"], 128)?;
                let blocks = strings(&reference["blockIds"], 12)?;
                if let Some((_, existing)) = entries.iter_mut().find(|(s, _)| s == &snapshot) {
                    for block in blocks {
                        if !existing.contains(&block) {
                            existing.push(block);
                        }
                    }
                } else {
                    entries.push((snapshot, blocks));
                }
            }
        }
        let paragraphs = candidate["paragraphs"]
            .as_array_mut()
            .context("Missing paragraphs")?;
        for (paragraph, entries) in paragraphs.iter_mut().zip(citations) {
            // New writer responses omit the redundant paragraph citation array.
            // Existing responses must still agree with their claim evidence.
            for reference in paragraph.get("evidence").map(arr).transpose()?.into_iter().flatten() {
                let snapshot = text(&reference["snapshotId"], 128)?;
                let blocks = strings(&reference["blockIds"], 12)?;
                ensure!(
                    entries
                        .iter()
                        .any(|(s, used)| s == &snapshot && blocks.iter().all(|b| used.contains(b))),
                    "Paragraph cites evidence absent from its claims"
                );
            }
            paragraph["evidence"] = json!(
                entries
                    .iter()
                    .map(|(snapshot, blocks)| { json!({"snapshotId":snapshot,"blockIds":blocks}) })
                    .collect::<Vec<_>>()
            );
        }
        check_claims(&candidate, sources)?;
        Ok(candidate)
    };
    normalize().unwrap_or(draft)
}

// Every published character belongs to an ordered claim segment. Each segment
// points to blocks actually included in the writer and reviewer context.
fn check_claims(draft: &Value, sources: &[Value]) -> Result<()> {
    let paragraphs = arr(&draft["paragraphs"])?;
    let mut targets = vec![
        text(&draft["headline"], 500)?,
        text(&draft["summary"], 1000)?,
    ];
    for p in paragraphs {
        targets.push(plain_paragraph(&p["text"])?);
    }
    let claims = arr(&draft["claims"])?;
    ensure!(
        !claims.is_empty() && claims.len() <= 300,
        "Invalid claim count"
    );
    let mut ids = HashSet::new();
    let mut segments: Vec<Vec<&str>> = vec![Vec::new(); targets.len()];
    let mut last_target = 0;
    let mut used: Vec<Vec<(String, Vec<String>)>> = vec![Vec::new(); paragraphs.len()];
    let mut all_blocks = HashSet::new();
    for p in paragraphs {
        for reference in arr(&p["evidence"])? {
            let snapshot = text(&reference["snapshotId"], 128)?;
            for block in strings(&reference["blockIds"], 12)? {
                all_blocks.insert((snapshot.clone(), block));
            }
        }
    }
    for claim in claims {
        ensure!(
            ids.insert(text(&claim["id"], 80)?),
            "Repeated claim identifier"
        );
        let target = match claim["target"].as_str() {
            Some("headline") => 0,
            Some("summary") => 1,
            Some("paragraph") => {
                let n = claim["paragraph"]
                    .as_u64()
                    .context("Missing claim paragraph")?;
                ensure!(
                    n > 0 && n <= paragraphs.len() as u64,
                    "Invalid claim paragraph"
                );
                n as usize + 1
            }
            _ => bail!("Invalid claim target"),
        };
        ensure!(target >= last_target, "Claims are out of target order");
        last_target = target;
        let segment = claim["text"].as_str().context("Missing claim text")?.trim();
        ensure!(
            !segment.is_empty() && segment.chars().count() <= 4000,
            "Invalid claim text"
        );
        segments[target].push(segment);
        let refs = arr(&claim["evidence"])?;
        ensure!(
            !refs.is_empty() && refs.len() <= 6,
            "Invalid claim evidence"
        );
        let mut seen = HashSet::new();
        for reference in refs {
            let snapshot = text(&reference["snapshotId"], 128)?;
            ensure!(seen.insert(snapshot.clone()), "Repeated claim source");
            let source = sources
                .iter()
                .find(|s| s["snapshotId"] == snapshot)
                .context("Claim refers to an unoffered source")?;
            let blocks = strings(&reference["blockIds"], 12)?;
            ensure!(!blocks.is_empty(), "Claim lacks evidence blocks");
            for block in &blocks {
                ensure!(
                    source["blocks"]
                        .as_array()
                        .is_some_and(|bs| bs.iter().any(|b| b["id"] == *block)),
                    "Claim refers to an unoffered evidence block"
                );
                ensure!(
                    all_blocks.contains(&(snapshot.clone(), block.clone())),
                    "Claim evidence is absent from paragraph citations"
                );
            }
            if target >= 2 {
                let entries = &mut used[target - 2];
                if let Some((_, existing)) = entries.iter_mut().find(|(s, _)| s == &snapshot) {
                    for block in blocks {
                        if !existing.contains(&block) {
                            existing.push(block);
                        }
                    }
                } else {
                    entries.push((snapshot, blocks));
                }
            }
        }
    }
    for (target, parts) in targets.iter().zip(segments) {
        ensure!(
            parts.join(" ") == *target,
            "Claim segments do not reproduce their target"
        );
    }
    for (paragraph, cited) in paragraphs.iter().zip(used) {
        let refs = arr(&paragraph["evidence"])?;
        ensure!(
            refs.len() == cited.len(),
            "Paragraph citation sources differ from claims"
        );
        for (reference, (snapshot, blocks)) in refs.iter().zip(cited) {
            ensure!(
                reference["snapshotId"] == snapshot
                    && strings(&reference["blockIds"], 12)? == blocks,
                "Paragraph citation order or blocks differ from claims"
            );
        }
    }
    Ok(())
}

fn check_review_claims(
    review: &Value,
    draft: &Value,
    sources: &[Value],
    commission: &Value,
) -> Result<()> {
    let decision = text(&review["decision"], 20)?;
    ensure!(matches!(decision.as_str(), "approve" | "hold" | "rewrite"), "Invalid review decision");
    let reasons = unique_texts(&review["reasons"], 30, 2000)?;
    ensure!(decision == "approve" || !reasons.is_empty(), "Review needs reasons");
    if decision != "approve" {
        return Ok(());
    }
    let claims = arr(&draft["claims"])?;
    let decisions = arr(&review["claimDecisions"])?;
    ensure!(
        claims.len() == decisions.len(),
        "Approval must cover every claim"
    );
    let mut seen = HashSet::new();
    for decision in decisions {
        let claim_id = text(&decision["claimId"], 80)?;
        ensure!(seen.insert(claim_id.clone()), "Repeated claim review");
        let claim = claims
            .iter()
            .find(|c| c["id"] == claim_id)
            .context("Unknown reviewed claim")?;
        ensure!(
            decision["decision"] == "support",
            "Approval contains an unsupported claim"
        );
        text(&decision["reason"], 2000)?;
        let cited: Vec<_> = arr(&claim["evidence"])?
            .iter()
            .filter_map(|r| sources.iter().find(|p| p["snapshotId"] == r["snapshotId"]))
            .cloned()
            .collect();
        if pack_independence(&cited, commission) < 2 {
            ensure!(
                decision["attributionVerified"] == true,
                "Single-source claim lacks verified attribution"
            );
        }
    }
    Ok(())
}
fn check_draft(draft: &Value, commission: &Value, packs: &[Value]) -> Result<CheckedDraft> {
    let headline = text(&draft["headline"], 500)?;
    let summary = text(&draft["summary"], 1000)?;
    let section = sections(&draft["sections"])?;
    let allowed = sections(&commission["sections"])?;
    ensure!(
        section.iter().all(|s| allowed.contains(s)),
        "Writer changed assigned sections"
    );
    let kind = text(&draft["kind"], 20)?;
    let expected = if commission["kind"] == "opinion" {
        "opinion"
    } else {
        "news"
    };
    ensure!(kind == expected, "Writer changed coverage kind");
    let paragraphs = arr(&draft["paragraphs"])?;
    ensure!(
        (2..=40).contains(&paragraphs.len()),
        "Article needs 2 to 40 paragraphs"
    );
    let mut body = Vec::new();
    let mut claims: HashMap<String, Vec<Value>> = HashMap::new();
    let mut cited = HashSet::new();
    let mut source_order = Vec::new();
    let mut paragraph_citations = Vec::new();
    for (index, p) in paragraphs.iter().enumerate() {
        let paragraph = plain_paragraph(&p["text"])?;
        let references = arr(&p["evidence"])?;
        ensure!(
            !references.is_empty() && references.len() <= 6,
            "Paragraph lacks bounded evidence"
        );
        let mut local = HashSet::new();
        let mut source_ids = Vec::new();
        for reference in references {
            let snapshot = text(&reference["snapshotId"], 128)?;
            ensure!(local.insert(snapshot.clone()), "Repeated paragraph source");
            let pack = packs
                .iter()
                .find(|p| p["snapshotId"].as_str() == Some(&snapshot))
                .context("Unknown evidence snapshot")?;
            let blocks = strings(&reference["blockIds"], 12)?;
            ensure!(!blocks.is_empty(), "Missing evidence block");
            for block in &blocks {
                ensure!(
                    pack["blocks"]
                        .as_array()
                        .is_some_and(|list| list.iter().any(|b| b["id"].as_str() == Some(block))),
                    "Unknown evidence block"
                );
            }
            claims
                .entry(snapshot.clone())
                .or_default()
                .push(json!({"paragraph":index+1,"blockIds":blocks}));
            source_ids.push(text(&pack["reportId"], 128)?);
            if cited.insert(snapshot.clone()) {
                source_order.push(snapshot);
            }
        }
        for pack in packs {
            if let Some(blocks) = pack["blocks"].as_array() {
                for block in blocks {
                    if let Some(s) = block["text"].as_str() {
                        ensure!(
                            !copied(&paragraph, s),
                            "Paragraph {} repeats source wording from {} block {}. Rewrite this material in your own sentence structure.",
                            index + 1,
                            pack["publisher"].as_str().unwrap_or("a supplied source"),
                            block["id"].as_str().unwrap_or("unknown")
                        );
                    }
                }
            }
        }
        body.push(paragraph);
        paragraph_citations.push(json!({"paragraph":index+1,"sourceIds":source_ids}));
    }
    check_claims(draft, packs)?;
    let cited_packs: Vec<_> = packs
        .iter()
        .filter(|p| {
            p["snapshotId"]
                .as_str()
                .is_some_and(|id| cited.contains(id))
        })
        .cloned()
        .collect();
    if setting("RED_LETTER_REQUIRE_FULL_ARTICLE_EVIDENCE").as_deref() == Some("true")
        && substantial_coverage(packs, commission)
    {
        ensure!(
            body.len() >= 4
                && body
                    .iter()
                    .map(|p| p.split_whitespace().count())
                    .sum::<usize>()
                    >= 160,
            "Substantial independent source material requires a developed report of at least four paragraphs and 160 words"
        );
    }
    ensure!(
        full_evidence_sufficient(&cited_packs),
        "Article must cite full-page or publisher API evidence"
    );
    if pack_independence(&cited_packs, commission) < 2 {
        let primary = primary_pack(&cited_packs, commission)
            .context("Cited evidence lacks independent sources")?;
        ensure!(
            cited_packs.len() == 1,
            "Primary exception permits only the named primary source"
        );
        let publisher = text(&primary["publisher"], 2000)?.to_lowercase();
        ensure!(
            body.iter().all(|p| p.to_lowercase().contains(&publisher))
                && (headline.to_lowercase().contains(&publisher)
                    || summary.to_lowercase().contains(&publisher)),
            "Primary-source claims require explicit publisher attribution"
        );
    }
    let eligible = |candidate: &str| {
        cited_packs.iter().any(|pack| {
            pack["images"].as_array().is_some_and(|images| {
                images.iter().any(|image| {
                    image["id"].as_str() == Some(candidate) && image["eligible"] == true
                })
            })
        })
    };
    let hero = text(&draft["heroImageId"], 128)
        .ok()
        .filter(|id| eligible(id));
    let mut images = HashSet::new();
    if let Some(h) = &hero {
        images.insert(h.clone());
    }
    let mut placements: Vec<_> = draft["inlineImages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let after = usize::try_from(item["afterParagraph"].as_u64()?).ok()?;
            let candidate = text(&item["candidateId"], 128).ok()?;
            (after > 0 && after <= body.len() && eligible(&candidate)).then_some((after, candidate))
        })
        .collect();
    placements.sort_by_key(|(after, _)| *after);
    let mut last = 0;
    let inline = placements
        .into_iter()
        .filter(|(after, candidate)| {
            if *after == last || !images.insert(candidate.clone()) {
                return false;
            }
            last = *after;
            true
        })
        .take(20)
        .collect();
    Ok(CheckedDraft {
        headline,
        summary,
        sections: section,
        kind,
        paragraphs: body,
        claims,
        source_order,
        paragraph_citations,
        hero,
        inline,
    })
}
async fn make_entry(
    pool: &PgPool,
    assignment: &str,
    assignment_version: i32,
    article_id: &str,
    checked: &CheckedDraft,
    packs: &[Value],
    prior: Option<&Value>,
    cutoff: DateTime<Utc>,
) -> Result<Value> {
    let snapshots = checked.source_order.clone();
    let mut sources = Vec::new();
    let mut evidence_at = DateTime::<Utc>::MIN_UTC;
    for snapshot in &snapshots {
        ensure!(
            retrieval::evidence_allowed(pool, snapshot).await?,
            "Source policy changed"
        );
        let pack = packs
            .iter()
            .find(|p| p["snapshotId"].as_str() == Some(snapshot))
            .context("Missing source")?;
        for field in ["fetchedAt", "publishedAt", "modifiedAt"] {
            if !pack[field].is_null() {
                evidence_at = evidence_at.max(dt(&pack[field])?);
            }
        }
        let report_id = text(&pack["reportId"], 128)?;
        let discovered: Value = sqlx::query_scalar(
            "SELECT report FROM discovery_snapshot_reports WHERE report_id=$1
             AND snapshot_id=(SELECT cluster_snapshot_id FROM newsroom_assignment_versions v
               JOIN newsroom_assignments a ON a.id=v.assignment_id WHERE a.id=$2 AND v.version=a.current_version)"
        ).bind(&report_id).bind(assignment).fetch_one(pool).await?;
        if !discovered["discoveredAt"].is_null() {
            evidence_at = evidence_at.max(dt(&discovered["discoveredAt"])?);
        }
        sources.push(
            json!({"id":report_id,"publisher":pack["publisher"],"url":pack["url"],
            "title":pack["title"],"publishedAt":pack["publishedAt"]}),
        );
    }
    ensure!(
        evidence_at <= cutoff,
        "Evidence was received after the edition cutoff"
    );
    let mut image_ids = Vec::new();
    let hero = if let Some(candidate) = &checked.hero {
        image_ids.push(candidate.clone());
        retrieval::image_for_article(pool, &snapshots, candidate)
            .await?
            .context("Hero image is no longer eligible")?
    } else {
        Value::Null
    };
    let mut inline = Vec::new();
    for (after, candidate) in &checked.inline {
        let image = retrieval::image_for_article(pool, &snapshots, candidate)
            .await?
            .context("Inline image is no longer eligible")?;
        image_ids.push(candidate.clone());
        inline.push(json!({"afterParagraph":after,"image":image}));
    }
    let now = timestamp(Utc::now());
    let (revision, published_at, corrections) = if let Some(previous) = prior {
        let rev = previous["revision"]
            .as_i64()
            .context("Missing prior revision")?
            + 1;
        let mut notes = previous["corrections"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        notes.push(
            json!({"id":id("correction",&format!("{article_id}:{rev}")),"publishedAt":now,
            "note":"Updated following a recheck of the supporting source material."}),
        );
        (rev, previous["publishedAt"].clone(), json!(notes))
    } else {
        (1, json!(now), json!([]))
    };
    let article = json!({"id":article_id,"revision":revision,"headline":checked.headline,
        "summary":checked.summary,"kind":checked.kind,"publishedAt":published_at,"updatedAt":now,
        "bodyMarkdown":checked.paragraphs.join("\n\n"),"sectionSlugs":checked.sections,
        "publicationByline":"Red Letter","sources":sources,"paragraphCitations":checked.paragraph_citations,
        "image":hero,"inlineMedia":inline,"corrections":corrections});
    let article = Contract::new(true)?
        .normalize("Article", article)
        .map_err(|_| anyhow::anyhow!("Article contract rejected draft"))?;
    Ok(
        json!({"article":article,"evidenceAt":timestamp(evidence_at),"assignmentId":assignment,"assignmentVersion":assignment_version,
        "snapshotIds":snapshots,"imageCandidateIds":image_ids}),
    )
}

fn model_sources(packs: &[Value]) -> Vec<Value> {
    // Keep full blocks when they fit. Long pages are sampled evenly with stable
    // block IDs, while the complete original remains in source_snapshots.
    let total = number("RED_LETTER_MODEL_SOURCE_CHARS", 300000, 30000, 1000000);
    let per_source = total / packs.len().max(1);
    packs
        .iter()
        .map(|pack| {
            let mut out = pack.clone();
            if let Some(blocks) = pack["blocks"].as_array() {
                let size: usize = blocks
                    .iter()
                    .map(|b| b["text"].as_str().map_or(0, |s| s.len()))
                    .sum();
                if size > per_source {
                    let average = (size / blocks.len().max(1)).max(1);
                    let count = (per_source / average).clamp(1, blocks.len().max(1));
                    let selected: Vec<Value> = (0..count)
                        .filter_map(|i| {
                            let pos = if count == 1 {
                                0
                            } else {
                                i * (blocks.len() - 1) / (count - 1)
                            };
                            blocks.get(pos).cloned().map(|mut b| {
                                if let Some(t) = b["text"].as_str() {
                                    if t.len() > 12000 {
                                        b["text"] =
                                            json!(t.chars().take(12000).collect::<String>());
                                    }
                                }
                                b
                            })
                        })
                        .collect();
                    out["blocks"] = json!(selected);
                    out["omittedBlockCount"] = json!(blocks.len().saturating_sub(count));
                }
            }
            out
        })
        .collect()
}
async fn save_draft(
    pool: &PgPool,
    job: &Job,
    attempt: i32,
    raw: &Value,
    entry: &Value,
    checked: &CheckedDraft,
    model_call: i64,
    context_hash: &str,
) -> Result<String> {
    owned(pool, job).await?;
    let draft = id(
        "draft",
        &format!("{}:{}:{attempt}", job.assignment, job.version),
    );
    let mut tx = pool.begin().await?;
    lock_job(&mut tx, job).await?;
    sqlx::query(
        "INSERT INTO newsroom_drafts(id,assignment_id,version,attempt,model_output,article,entry,model_call_id,context_hash)
        VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(&draft)
    .bind(&job.assignment)
    .bind(job.version)
    .bind(attempt)
    .bind(raw)
    .bind(&entry["article"])
    .bind(entry)
    .bind(model_call)
    .bind(context_hash)
    .execute(&mut *tx)
    .await?;
    model::decision(&mut tx, model_call, 1).await?;
    for (snapshot, claims) in &checked.claims {
        let report: String =
            sqlx::query_scalar("SELECT report_id FROM source_snapshots WHERE id=$1")
                .bind(snapshot)
                .fetch_one(&mut *tx)
                .await?;
        sqlx::query("INSERT INTO newsroom_dependencies(assignment_id,version,draft_id,snapshot_id,report_id,claims)
            VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING")
            .bind(&job.assignment).bind(job.version).bind(&draft).bind(snapshot).bind(report)
            .bind(json!(claims)).execute(&mut *tx).await?;
    }
    event(
        &mut tx,
        Some(&job.assignment),
        Some(&job.key),
        "draft_saved",
        &json!({"draftId":draft,"attempt":attempt}),
    )
    .await?;
    tx.commit().await?;
    Ok(draft)
}
async fn save_review(
    pool: &PgPool,
    job: &Job,
    draft: &str,
    review: &Value,
    model_call: i64,
    context_hash: &str,
) -> Result<()> {
    let decision = text(&review["decision"], 20)?;
    ensure!(
        matches!(decision.as_str(), "approve" | "hold" | "rewrite"),
        "Invalid review decision"
    );
    let reasons = unique_texts(&review["reasons"], 30, 2000)?;
    ensure!(
        decision == "approve" || !reasons.is_empty(),
        "Review needs reasons"
    );
    owned(pool, job).await?;
    let mut tx = pool.begin().await?;
    lock_job(&mut tx, job).await?;
    sqlx::query(
        "INSERT INTO newsroom_reviews(id,draft_id,decision,reasons,result,policy_version,context_hash,model_call_id)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(id("review", draft))
    .bind(draft)
    .bind(&decision)
    .bind(json!(reasons))
    .bind(review)
    .bind(EDITORIAL_POLICY)
    .bind(context_hash)
    .bind(model_call)
    .execute(&mut *tx)
    .await?;
    model::decision(&mut tx, model_call, 1).await?;
    event(
        &mut tx,
        Some(&job.assignment),
        Some(&job.key),
        "reviewed",
        review,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
async fn complete_entry(pool: &PgPool, job: &Job, commission: &Value, entry: &Value) -> Result<()> {
    owned(pool, job).await?;
    let correction = entry["article"]["revision"].as_i64().unwrap_or(1) > 1;
    if mode()? == "publish" && (commission["kind"] == "urgent" || correction) {
        let mut tx = publication::locked(pool)
            .await
            .map_err(|e| anyhow::anyhow!("Publication lock: {}", e.1["message"]))?;
        lock_job(&mut tx, job).await?;
        publication::publish_verified(&mut tx, entry)
            .await
            .map_err(|e| anyhow::anyhow!("Verified publication held: {}", e.1["message"]))?;
        sqlx::query("UPDATE newsroom_assignment_versions SET status='published',updated_at=now() WHERE assignment_id=$1 AND version=$2")
            .bind(&job.assignment).bind(job.version).execute(&mut *tx).await?;
        event(
            &mut tx,
            Some(&job.assignment),
            Some(&job.key),
            "published",
            &json!({}),
        )
        .await?;
        tx.commit().await?;
        let live_id = id("live", entry["article"]["id"].as_str().unwrap_or(""));
        let has_live: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM live_events WHERE id=$1)")
                .bind(live_id)
                .fetch_one(pool)
                .await?;
        if commission["kind"] == "urgent" || (correction && has_live) {
            refresh_live(
                pool,
                entry["article"]["id"].as_str().unwrap_or(""),
                &entry["article"],
            )
            .await?;
        }
        refresh_briefing(pool).await?;
    } else {
        set_status(pool, job, "ready").await?;
    }
    Ok(())
}
// A replacement commission obtains fresh evidence without altering an earlier version.
async fn roll_forward_job(pool: &PgPool, job: &Job, event_name: &str, reason: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(EDITOR_LOCK)
        .execute(&mut *tx)
        .await?;
    lock_job(&mut tx, job).await?;
    let versions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM newsroom_assignment_versions current
         JOIN newsroom_assignment_versions v ON v.assignment_id=current.assignment_id
           AND v.cluster_snapshot_id=current.cluster_snapshot_id
         WHERE current.assignment_id=$1 AND current.version=$2",
    )
    .bind(&job.assignment)
    .bind(job.version)
    .fetch_one(&mut *tx)
    .await?;
    if versions >= i64::from(MAX_SNAPSHOT_VERSIONS) {
        sqlx::query("UPDATE newsroom_assignment_versions SET status='held',
                     failures=failures || $3::jsonb,updated_at=clock_timestamp()
                     WHERE assignment_id=$1 AND version=$2")
            .bind(&job.assignment).bind(job.version)
            .bind(json!([{"code":"snapshot_retry_exhausted","reason":reason.chars().take(500).collect::<String>()}]))
            .execute(&mut *tx).await?;
        event(
            &mut tx,
            Some(&job.assignment),
            Some(&job.key),
            "snapshot_retry_exhausted",
            &json!({"reason":reason.chars().take(500).collect::<String>()}),
        )
        .await?;
        tx.commit().await?;
        return Ok(());
    }
    let next = job.version + 1;
    let cutoff = next_slot(Utc::now());
    sqlx::query("INSERT INTO newsroom_assignment_versions
        (assignment_id,version,cluster_snapshot_id,edition_slot,deadline,kind,priority,sections,commission,status)
        SELECT assignment_id,$3,cluster_snapshot_id,$4,$4,kind,priority,sections,commission,'commissioned'
        FROM newsroom_assignment_versions WHERE assignment_id=$1 AND version=$2")
        .bind(&job.assignment).bind(job.version).bind(next).bind(cutoff).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO newsroom_assignment_sources(assignment_id,version,report_id,position,selected)
        SELECT assignment_id,$3,report_id,position,selected FROM newsroom_assignment_sources
        WHERE assignment_id=$1 AND version=$2",
    )
    .bind(&job.assignment)
    .bind(job.version)
    .bind(next)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE newsroom_assignment_versions SET status='superseded',updated_at=now()
        WHERE assignment_id=$1 AND version=$2",
    )
    .bind(&job.assignment)
    .bind(job.version)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE newsroom_assignments SET current_version=$2 WHERE id=$1")
        .bind(&job.assignment)
        .bind(next)
        .execute(&mut *tx)
        .await?;
    let key = format!("writer:{}:{next}", job.assignment);
    sqlx::query(
        "INSERT INTO newsroom_jobs(key,kind,assignment_id,version,state,priority)
        SELECT $1,'writer',assignment_id,$3,'pending',priority FROM newsroom_assignment_versions
        WHERE assignment_id=$2 AND version=$3",
    )
    .bind(key)
    .bind(&job.assignment)
    .bind(next)
    .execute(&mut *tx)
    .await?;
    event(
        &mut tx,
        Some(&job.assignment),
        Some(&job.key),
        event_name,
        &json!({"nextVersion":next,
        "nextSlot":timestamp(cutoff),"reason":reason.chars().take(500).collect::<String>()}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
async fn write_job(pool: &PgPool, job: &Job) -> Result<()> {
    let row: Option<(String, i32, Value, DateTime<Utc>, Option<Value>, Value)> = sqlx::query_as(
        "SELECT a.article_id,a.current_version,v.commission,v.deadline,v.evidence,v.failures
         FROM newsroom_assignments a JOIN newsroom_assignment_versions v ON v.assignment_id=a.id
         WHERE a.id=$1 AND v.version=$2",
    )
    .bind(&job.assignment)
    .bind(job.version)
    .fetch_optional(pool)
    .await?;
    let (article_id, current, commission, cutoff, saved, failures) =
        row.context("Assignment version missing")?;
    if current != job.version {
        return Ok(());
    }
    let prior: Option<Value> =
        sqlx::query_scalar("SELECT content FROM articles WHERE id=$1 AND withdrawal IS NULL")
            .bind(&article_id)
            .fetch_optional(pool)
            .await?;
    let (packs, failures) = if let Some(saved) = saved.filter(|v| v.is_array()) {
        let snapshot_ids = strings(&saved, 12)?;
        let mut packs = Vec::new();
        for snapshot in snapshot_ids {
            if !retrieval::evidence_allowed(pool, &snapshot).await? {
                roll_forward_job(
                    pool,
                    job,
                    "source_policy_refresh",
                    "Saved evidence changed eligibility",
                )
                .await?;
                return Ok(());
            }
            packs.push(retrieval::load_snapshot(pool, &snapshot).await?);
        }
        if packs.is_empty() || !sufficient(&packs, &commission) {
            roll_forward_job(
                pool,
                job,
                "evidence_refresh",
                "Saved evidence no longer meets reporting requirements",
            )
            .await?;
            return Ok(());
        }
        (packs, failures)
    } else {
        set_status(pool, job, "retrieving").await?;
        let (packs, failures) = match retrieve_reports(pool, job, &commission, cutoff).await {
            Ok(result) => result,
            Err(error) if cutoff <= Utc::now() => {
                roll_forward_job(pool, job, "cutoff_missed", &format!("{error:#}")).await?;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        (packs, json!(failures))
    };
    let mut tx = pool.begin().await?;
    lock_job(&mut tx, job).await?;
    sqlx::query("UPDATE newsroom_assignment_versions SET evidence=$3,failures=$4,status='evidence_ready',updated_at=now()
        WHERE assignment_id=$1 AND version=$2")
        .bind(&job.assignment).bind(job.version).bind(json!(packs.iter().map(|p| &p["snapshotId"]).collect::<Vec<_>>())).bind(&failures).execute(&mut *tx).await?;
    tx.commit().await?;
    let sources = model_sources(&packs);
    let source_hash = context_hash(&sources);
    // Preserve deterministic rejection feedback across a resumed writer job.
    // Retrieval failures are reported independently in the writer input.
    let last_rejection: Option<Value> = sqlx::query_scalar(
        "SELECT detail FROM newsroom_events
         WHERE job_key=$1 AND event='deterministic_rejection' ORDER BY id DESC LIMIT 1",
    )
    .bind(&job.key)
    .fetch_optional(pool)
    .await?;
    let mut previous_review = last_rejection.clone().or_else(|| {
        failures
            .as_array()
            .filter(|a| !a.is_empty())
            .map(|a| json!(a))
    });
    let max_drafts = number("RED_LETTER_WRITER_DRAFTS", 3, 1, 10) as i32;
    loop {
        owned(pool, job).await?;
        let latest: Option<(
            String,
            i32,
            Value,
            Value,
            Option<String>,
            Option<Value>,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT d.id,d.attempt,d.model_output,d.entry,r.decision,r.result,d.context_hash,
                    r.policy_version,r.context_hash FROM newsroom_drafts d
             LEFT JOIN newsroom_reviews r ON r.draft_id=d.id
             WHERE d.assignment_id=$1 AND d.version=$2 ORDER BY d.attempt DESC LIMIT 1",
        )
        .bind(&job.assignment)
        .bind(job.version)
        .fetch_optional(pool)
        .await?;
        let mut attempt = 1;
        if let Some((
            draft_id,
            n,
            raw,
            entry,
            decision,
            review,
            draft_context,
            policy,
            review_context,
        )) = latest
        {
            let current_context = draft_context.as_deref() == Some(source_hash.as_str())
                && check_draft(&raw, &commission, &sources).is_ok();
            let current_review = policy.as_deref() == Some(EDITORIAL_POLICY)
                && review_context.as_deref() == Some(source_hash.as_str())
                && review
                    .as_ref()
                    .is_some_and(|r| check_review_claims(r, &raw, &sources, &commission).is_ok());
            if !current_context || (decision.is_some() && !current_review) {
                previous_review = Some(
                    json!({"reason":"Editorial policy or evidence context changed. Provide a fresh claim-backed draft."}),
                );
                attempt = n + 1;
            } else {
                match decision.as_deref() {
                    Some("approve") => return complete_entry(pool, job, &commission, &entry).await,
                    Some("hold") => {
                        set_status(pool, job, "held").await?;
                        return Ok(());
                    }
                    Some("rewrite") => {
                        previous_review = if let Some(rejection) = &last_rejection {
                            Some(json!({"review":review,"previousAttempt":rejection}))
                        } else {
                            review
                        };
                        attempt = n + 1;
                    }
                    None => {
                        set_status(pool, job, "validating").await?;
                        let input = json!({"role":"validator","assignment":commission,"draft":raw,"sources":sources});
                        let (review, review_call) =
                            model::call_tracked(pool, "validator", Some(&job.assignment), &input)
                                .await?;
                        if let Err(error) = check_review_claims(&review, &raw, &sources, &commission) {
                            let mut tx = pool.begin().await?;
                            lock_job(&mut tx, job).await?;
                            model::decision(&mut tx, review_call, 0).await?;
                            tx.commit().await?;
                            return Err(error);
                        }
                        let cited: HashSet<_> = raw["paragraphs"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .flat_map(|p| p["evidence"].as_array().into_iter().flatten())
                            .filter_map(|e| e["snapshotId"].as_str())
                            .collect();
                        let cited_packs: Vec<_> = packs
                            .iter()
                            .filter(|p| {
                                p["snapshotId"]
                                    .as_str()
                                    .is_some_and(|id| cited.contains(id))
                            })
                            .cloned()
                            .collect();
                        if review["decision"] == "approve"
                            && pack_independence(&cited_packs, &commission) < 2
                        {
                            if review["primaryScopeVerified"] != true {
                                let mut tx = pool.begin().await?;
                                lock_job(&mut tx, job).await?;
                                model::decision(&mut tx, review_call, 0).await?;
                                tx.commit().await?;
                                bail!("Primary source scope was not independently verified");
                            }
                        }
                        save_review(pool, job, &draft_id, &review, review_call, &source_hash)
                            .await?;
                        continue;
                    }
                    _ => bail!("Unknown saved review"),
                }
            }
        }
        if attempt > max_drafts {
            set_status(pool, job, "held").await?;
            let mut db = pool.acquire().await?;
            event(
                &mut db,
                Some(&job.assignment),
                Some(&job.key),
                "rewrite_limit",
                &json!({"attempts":max_drafts}),
            )
            .await?;
            return Ok(());
        }
        set_status(pool, job, "drafting").await?;
        let input = json!({"role":"writer","assignment":commission,"sources":sources,
            "failures":failures,"previousReview":previous_review});
        // A previous response may become usable after a deterministic fix. Only
        // recover a draft for this exact commission and retrieved snapshot set.
        let recovered = if attempt == 1 {
            let previous: Vec<(i64, Value)> = sqlx::query_as(
                "SELECT m.id,m.output FROM newsroom_model_calls m
                 WHERE m.role='writer' AND m.assignment_id=$1 AND m.output IS NOT NULL
                   AND m.lifecycle IN ('parsed','unknown','failed','rejected')
                   AND NOT EXISTS (SELECT FROM newsroom_drafts d WHERE d.model_call_id=m.id)
                   AND m.input->'context'->'assignment'=$2
                   AND (SELECT jsonb_agg(source->'snapshotId' ORDER BY position)
                        FROM jsonb_array_elements(m.input->'context'->'sources')
                        WITH ORDINALITY t(source,position))=$3
                 ORDER BY m.id DESC LIMIT 5",
            )
            .bind(&job.assignment)
            .bind(&commission)
            .bind(json!(
                packs.iter().map(|p| &p["snapshotId"]).collect::<Vec<_>>()
            ))
            .fetch_all(pool)
            .await?;
            previous.into_iter().find_map(|(call, raw)| {
                let raw = normalize_writer_draft(raw, &sources);
                check_draft(&raw, &commission, &sources)
                    .is_ok()
                    .then_some((call, raw))
            })
        } else {
            None
        };
        let (mut raw, writer_call) = if let Some((call, raw)) = recovered {
            let mut db = pool.acquire().await?;
            event(
                &mut db,
                Some(&job.assignment),
                Some(&job.key),
                "draft_recovered",
                &json!({"modelCallId":call}),
            )
            .await?;
            (raw, call)
        } else {
            model::call_tracked(pool, "writer", Some(&job.assignment), &input).await?
        };
        if let Some(reason) = raw.get("holdReason").filter(|value| !value.is_null()) {
            let reason = text(reason, 500)?;
            let mut tx = pool.begin().await?;
            lock_job(&mut tx, job).await?;
            model::decision(&mut tx, writer_call, 0).await?;
            sqlx::query("UPDATE newsroom_assignment_versions SET status='held',updated_at=now() WHERE assignment_id=$1 AND version=$2")
                .bind(&job.assignment).bind(job.version).execute(&mut *tx).await?;
            event(
                &mut tx,
                Some(&job.assignment),
                Some(&job.key),
                "writer_hold",
                &json!({"reason":reason}),
            )
            .await?;
            tx.commit().await?;
            return Ok(());
        }
        raw = normalize_writer_draft(raw, &sources);
        let checked = match check_draft(&raw, &commission, &sources) {
            Ok(c) => c,
            Err(error) => {
                let mut tx = pool.begin().await?;
                lock_job(&mut tx, job).await?;
                model::decision(&mut tx, writer_call, 0).await?;
                event(
                    &mut tx,
                    Some(&job.assignment),
                    Some(&job.key),
                    "deterministic_rejection",
                    &json!({"reason":format!("{error:#}")}),
                )
                .await?;
                tx.commit().await?;
                return Err(error);
            }
        };
        raw["heroImageId"] = json!(checked.hero);
        raw["inlineImages"] = json!(
            checked
                .inline
                .iter()
                .map(|(after, candidate)| {
                    json!({"afterParagraph":after,"candidateId":candidate})
                })
                .collect::<Vec<_>>()
        );
        let entry = make_entry(
            pool,
            &job.assignment,
            job.version,
            &article_id,
            &checked,
            &packs,
            prior.as_ref(),
            cutoff,
        )
        .await?;
        save_draft(
            pool,
            job,
            attempt,
            &raw,
            &entry,
            &checked,
            writer_call,
            &source_hash,
        )
        .await?;
    }
}
async fn run_job(pool: PgPool, job: Job) -> Result<()> {
    let work = async {
        match job.kind.as_str() {
            "writer" => write_job(&pool, &job).await,
            "revalidate" => revalidate_job(&pool, &job).await,
            _ => Err(anyhow::anyhow!("Unknown job kind")),
        }
    };
    tokio::pin!(work);
    let mut heartbeat = tokio::time::interval(StdDuration::from_secs(30));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await;
    // The heartbeat and work share a task. Cancellation drops both futures.
    let result = loop {
        tokio::select! {
            result = &mut work => break result,
            _ = heartbeat.tick() => {
                let renewed = sqlx::query(
                    "UPDATE newsroom_jobs SET lease_until=clock_timestamp()+interval '3 minutes',
                     updated_at=clock_timestamp() WHERE key=$1 AND lease_token=$2
                     AND lease_generation=$3 AND state='running' AND lease_until > clock_timestamp()"
                ).bind(&job.key).bind(&job.token).bind(job.generation).execute(&pool).await;
                match renewed {
                    Ok(result) if result.rows_affected() == 1 => {},
                    Ok(_) => break Err(anyhow::anyhow!("Job lease expired")),
                    Err(error) => break Err(error.into()),
                }
            }
        }
    };
    finish_job(&pool, &job, &result).await?;
    if let Err(e) = result {
        eprintln!("Newsroom job {} deferred: {e:#}", job.key);
    }
    Ok(())
}
async fn writer(pool: &PgPool) -> Result<Value> {
    let concurrency = number("RED_LETTER_WRITER_CONCURRENCY", 4, 1, 12);
    let max_jobs = number("RED_LETTER_WRITER_BATCH", 1000, 1, 10000);
    let mut running = JoinSet::new();
    let mut count = 0;
    loop {
        while running.len() < concurrency && count < max_jobs {
            let Some(job) = claim(pool).await? else { break };
            let pool = pool.clone();
            running.spawn(async move { run_job(pool, job).await });
            count += 1;
        }
        let Some(result) = running.join_next().await else {
            break;
        };
        result.context("Writer task panicked")??;
    }
    Ok(json!({"state":"complete","jobs":count}))
}

async fn refresh_live(pool: &PgPool, article_id: &str, article: &Value) -> Result<()> {
    let live_id = id("live", article_id);
    let update_id = id("update", &format!("{article_id}:{}", article["revision"]));
    let mut tx = publication::locked(pool)
        .await
        .map_err(|e| anyhow::anyhow!("Publisher lock: {}", e.1["message"]))?;
    let current: Option<Value> =
        sqlx::query_scalar("SELECT content FROM articles WHERE id=$1 AND withdrawal IS NULL")
            .bind(article_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(current) = current else {
        return Ok(());
    };
    if current["revision"] != article["revision"] {
        return Ok(());
    }
    let article = &current;
    let prior: Option<Value> = sqlx::query_scalar("SELECT content FROM live_events WHERE id=$1")
        .bind(&live_id)
        .fetch_optional(&mut *tx)
        .await?;
    if prior.as_ref().is_some_and(|v| {
        v["updates"]
            .as_array()
            .is_some_and(|a| a.iter().any(|u| u["id"] == update_id))
    }) {
        return Ok(());
    }
    let now = timestamp(Utc::now());
    let mut updates = prior
        .as_ref()
        .and_then(|v| v["updates"].as_array())
        .cloned()
        .unwrap_or_default();
    ensure!(updates.len() < 300, "Live timeline limit reached");
    let summary = article["summary"]
        .as_str()
        .unwrap_or_else(|| article["headline"].as_str().unwrap_or("Verified update"));
    if article["revision"].as_i64().unwrap_or(1) > 1 {
        let base =
            setting("RED_LETTER_MEDIA_BASE_URL").unwrap_or_else(|| "http://localhost:8080".into());
        let article_url = format!("{}/v1/articles/{}", base.trim_end_matches('/'), article_id);
        for update in &mut updates {
            update["text"] = json!("This earlier update has been superseded by a correction.");
            update["sources"] =
                json!([{"id":article_id,"publisher":"Red Letter","url":article_url}]);
        }
    }
    updates.push(
        json!({"id":update_id,"publishedAt":now,"text":summary,"sources":article["sources"]}),
    );
    let revision = prior
        .as_ref()
        .and_then(|v| v["revision"].as_i64())
        .unwrap_or(0)
        + 1;
    let published = prior
        .as_ref()
        .map(|v| v["publishedAt"].clone())
        .unwrap_or_else(|| json!(now));
    let live = json!({"id":live_id,"revision":revision,"headline":article["headline"],"summary":summary,
        "status":"active","publishedAt":published,"updatedAt":now,"updates":updates,"relatedArticleIds":[article_id]});
    let live = Contract::new(true)?
        .normalize("LiveInput", live)
        .map_err(|_| anyhow::anyhow!("Live contract rejected update"))?;
    publication::live(&mut tx, &live_id, &live)
        .await
        .map_err(|e| anyhow::anyhow!("Live publication held: {}", e.1["message"]))?;
    tx.commit().await?;
    Ok(())
}
async fn briefing_candidates(db: &mut PgConnection) -> Result<Vec<(String, Value, Vec<String>)>> {
    Ok(sqlx::query_as(
        "SELECT a.id,a.content,e.snapshot_ids FROM articles a
         JOIN article_revision_evidence e ON e.article_id=a.id AND e.revision=a.revision
         WHERE a.withdrawal IS NULL AND (a.content->>'updatedAt')::timestamptz > now()-interval '2 days'
         ORDER BY (EXISTS(SELECT 1 FROM newsroom_assignments n JOIN newsroom_assignment_versions v
                 ON v.assignment_id=n.id AND v.version=n.current_version
                 WHERE n.article_id=a.id AND v.kind='urgent')) DESC,
                 (a.content->>'updatedAt')::timestamptz DESC,a.id LIMIT 30"
    ).fetch_all(db).await?)
}
async fn refresh_briefing(pool: &PgPool) -> Result<()> {
    // Check policy outside the publisher lock. Re-read under the lock before
    // committing so concurrent urgent articles cannot overwrite a newer briefing.
    for _ in 0..4 {
        let candidates = {
            let mut db = pool.acquire().await?;
            briefing_candidates(&mut db).await?
        };
        let mut items = Vec::new();
        for (article, content, snapshots) in &candidates {
            let mut valid = true;
            for snapshot in snapshots {
                valid &= retrieval::evidence_allowed(pool, snapshot).await?;
            }
            if !valid || !content["summary"].is_string() {
                continue;
            }
            items.push(
                json!({"id":article,"headline":content["headline"],"summary":content["summary"],
                "target":{"kind":"article","id":article}}),
            );
            if items.len() == 5 {
                break;
            }
        }
        let mut tx = publication::locked(pool)
            .await
            .map_err(|e| anyhow::anyhow!("Publisher lock: {}", e.1["message"]))?;
        if candidates != briefing_candidates(&mut tx).await? {
            continue;
        }
        let prior: Option<(String, i32, Value, Vec<String>)> =
            sqlx::query_as("SELECT id,revision,content,invalidated_ids FROM briefing")
                .fetch_optional(&mut *tx)
                .await?;
        let (briefing_id, revision) = if let Some((key, revision, content, invalid)) = prior {
            if key != "newsroom-catchup" {
                return Ok(());
            }
            let visible: Vec<_> = content["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|item| {
                    !item["id"]
                        .as_str()
                        .is_some_and(|id| invalid.iter().any(|v| v == id))
                })
                .cloned()
                .collect();
            if visible == items {
                return Ok(());
            }
            (key, revision + 1)
        } else {
            if items.is_empty() {
                return Ok(());
            }
            ("newsroom-catchup".into(), 1)
        };
        let data = json!({"id":briefing_id,"revision":revision,"updatedAt":timestamp(Utc::now()),"items":items});
        let data = Contract::new(true)?
            .normalize("BriefingInput", data)
            .map_err(|_| anyhow::anyhow!("Briefing contract rejected update"))?;
        publication::briefing(&mut tx, &briefing_id, &data)
            .await
            .map_err(|e| anyhow::anyhow!("Briefing publication held: {}", e.1["message"]))?;
        tx.commit().await?;
        return Ok(());
    }
    bail!("Briefing inventory changed during refresh")
}
async fn close_live(pool: &PgPool) -> Result<()> {
    let rows: Vec<(String,Value)> = sqlx::query_as(
        "SELECT l.id,l.content FROM live_events l JOIN newsroom_assignments a ON
         l.content->'relatedArticleIds' @> jsonb_build_array(a.article_id)
         WHERE l.content->>'status'='active' AND (l.content->>'updatedAt')::timestamptz <= now()-interval '24 hours' LIMIT 100"
    ).fetch_all(pool).await?;
    for (key, _) in rows {
        let mut tx = publication::locked(pool)
            .await
            .map_err(|e| anyhow::anyhow!("Publisher lock: {}", e.1["message"]))?;
        let prior: Value = sqlx::query_scalar("SELECT content FROM live_events WHERE id=$1")
            .bind(&key)
            .fetch_one(&mut *tx)
            .await?;
        if prior["status"] != "active"
            || dt(&prior["updatedAt"])? > Utc::now() - Duration::hours(24)
        {
            continue;
        }
        let mut next = prior.clone();
        next["revision"] = json!(
            prior["revision"]
                .as_i64()
                .context("Missing live revision")?
                + 1
        );
        next["status"] = json!("ended");
        publication::live(&mut tx, &key, &next)
            .await
            .map_err(|e| anyhow::anyhow!("Live closure held: {}", e.1["message"]))?;
        tx.commit().await?;
    }
    Ok(())
}
// Recheck only evidence actually used by the current public revision or latest
// approved private draft. Consulted sources and rejected drafts never cause withdrawal.
async fn recheck_evidence(
    pool: &PgPool,
    assignment: &str,
    version: i32,
    article: &str,
) -> Result<Option<(Option<i32>, Vec<String>, Vec<String>)>> {
    let public: Option<(i32, Vec<String>, Vec<String>)> = sqlx::query_as(
        "SELECT p.revision,e.snapshot_ids,e.image_candidate_ids FROM articles p
         JOIN article_revision_evidence e ON e.article_id=p.id AND e.revision=p.revision
         WHERE p.id=$1 AND p.withdrawal IS NULL AND e.assignment_id=$2",
    )
    .bind(article)
    .bind(assignment)
    .fetch_optional(pool)
    .await?;
    if let Some((revision, snapshots, images)) = public {
        return Ok(Some((Some(revision), snapshots, images)));
    }
    let entry: Option<Value> = sqlx::query_scalar(
        "SELECT d.entry FROM newsroom_drafts d JOIN newsroom_reviews r ON r.draft_id=d.id AND r.decision='approve'
         JOIN newsroom_assignment_versions v ON v.assignment_id=d.assignment_id AND v.version=d.version
         WHERE d.assignment_id=$1 AND d.version=$2 AND v.status IN ('ready','staged')
         ORDER BY d.attempt DESC LIMIT 1"
    ).bind(assignment).bind(version).fetch_optional(pool).await?;
    if let Some(entry) = entry {
        return Ok(Some((
            None,
            strings(&entry["snapshotIds"], 12)?,
            strings(&entry["imageCandidateIds"], 21)?,
        )));
    }
    Ok(None)
}
async fn queue_revalidations(pool: &PgPool) -> Result<()> {
    sqlx::query(
        "INSERT INTO newsroom_jobs(key,kind,assignment_id,version,state,priority)
         SELECT 'revalidate:policy:'||v.assignment_id||':'||v.version||':'||$1,'revalidate',
                v.assignment_id,v.version,'pending',95
         FROM newsroom_assignment_versions v
         JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
         WHERE v.status IN ('ready','staged') AND NOT EXISTS (
           SELECT 1 FROM newsroom_drafts d JOIN newsroom_reviews r ON r.draft_id=d.id
           WHERE d.assignment_id=v.assignment_id AND d.version=v.version AND r.decision='approve'
             AND r.policy_version=$1 AND r.context_hash=d.context_hash AND d.context_hash IS NOT NULL
         ) ON CONFLICT(key) DO NOTHING"
    ).bind(EDITORIAL_POLICY).execute(pool).await?;
    let rows: Vec<(String, i32, String)> = sqlx::query_as(
        "SELECT a.id,a.current_version,a.article_id FROM newsroom_assignments a
         WHERE a.next_recheck_at <= now() AND
          (EXISTS(SELECT 1 FROM articles p WHERE p.id=a.article_id AND p.withdrawal IS NULL)
           OR EXISTS(SELECT 1 FROM newsroom_assignment_versions v WHERE v.assignment_id=a.id
             AND v.version=a.current_version AND v.status IN ('ready','staged')))
         ORDER BY a.next_recheck_at,a.id LIMIT 250",
    )
    .fetch_all(pool)
    .await?;
    for (assignment, version, article) in rows {
        let Some((revision, snapshots, images)) =
            recheck_evidence(pool, &assignment, version, &article).await?
        else {
            continue;
        };
        let mut reasons = Vec::new();
        for snapshot in &snapshots {
            let allowed = retrieval::evidence_allowed(pool, snapshot).await?;
            let info: Option<(DateTime<Utc>, Option<DateTime<Utc>>, String)> = sqlx::query_as(
                "SELECT s.last_verified_at,f.metadata_updated_at,COALESCE(f.metadata_hash,'')
                 FROM source_snapshots s JOIN feed_reports f ON f.id=s.report_id WHERE s.id=$1",
            )
            .bind(snapshot)
            .fetch_optional(pool)
            .await?;
            if let Some((verified, metadata, hash)) = info {
                let stale = verified
                    <= Utc::now()
                        - Duration::hours(number("RED_LETTER_REVALIDATE_HOURS", 24, 1, 168) as i64);
                let changed = metadata.is_some_and(|t| t > verified);
                if !allowed || stale || changed {
                    reasons.push(json!({"snapshot":snapshot,"allowed":allowed,"hash":hash,
                        "day":if stale {Some(Utc::now().date_naive().to_string())} else {None}}));
                }
            } else {
                reasons.push(json!({"snapshot":snapshot,"allowed":false}));
            }
        }
        for image in &images {
            if retrieval::image_for_article(pool, &snapshots, image)
                .await?
                .is_none()
            {
                reasons.push(json!({"image":image,"allowed":false}));
            }
        }
        if !reasons.is_empty() {
            reasons.sort_by_key(|v| v.to_string());
            let key = format!(
                "revalidate:{assignment}:{version}:{}",
                id("change", &json!([revision, reasons]).to_string())
            );
            sqlx::query(
                "INSERT INTO newsroom_jobs(key,kind,assignment_id,version,state,priority)
                VALUES($1,'revalidate',$2,$3,'pending',95) ON CONFLICT(key) DO NOTHING",
            )
            .bind(key)
            .bind(&assignment)
            .bind(version)
            .execute(pool)
            .await?;
        }
        sqlx::query(
            "UPDATE newsroom_assignments SET next_recheck_at=now()+interval '20 minutes'
            WHERE id=$1",
        )
        .bind(assignment)
        .execute(pool)
        .await?;
    }
    Ok(())
}
async fn revalidate_job(pool: &PgPool, job: &Job) -> Result<()> {
    let row: Option<(String, i32, Value, String)> = sqlx::query_as(
        "SELECT a.article_id,a.current_version,v.commission,v.status
         FROM newsroom_assignments a JOIN newsroom_assignment_versions v ON v.assignment_id=a.id
         WHERE a.id=$1 AND v.version=$2",
    )
    .bind(&job.assignment)
    .bind(job.version)
    .fetch_optional(pool)
    .await?;
    let (article, current, commission, status) = row.context("Revalidation version missing")?;
    if current != job.version {
        return Ok(());
    }
    if job.key.starts_with("revalidate:policy:") {
        return roll_forward_job(
            pool,
            job,
            "editorial_policy_refresh",
            "Revalidate private inventory under the current claim policy",
        )
        .await;
    }
    let Some((published, snapshots, images)) =
        recheck_evidence(pool, &job.assignment, job.version, &article).await?
    else {
        return Ok(());
    };
    if snapshots.is_empty() {
        return Ok(());
    }
    let mut revoked = false;
    for snapshot in &snapshots {
        revoked |= !retrieval::evidence_allowed(pool, snapshot).await?;
    }
    if revoked {
        if published.is_some() {
            // The independent safety scan distinguishes explicit revocation
            // from a disabled feed or an unrecognized legacy policy hash.
            return Ok(());
        } else {
            // A policy upgrade can invalidate an older snapshot while leaving
            // its publisher eligible for a fresh, more complete retrieval.
            let mut still_eligible = false;
            for snapshot in &snapshots {
                let source: Option<(String, String)> = sqlx::query_as(
                    "SELECT source_id,canonical_url FROM source_snapshots WHERE id=$1",
                )
                .bind(snapshot)
                .fetch_optional(pool)
                .await?;
                if source.is_some_and(|(source, url)| retrieval::source_eligible(&source, &url)) {
                    still_eligible = true;
                    break;
                }
            }
            if still_eligible {
                return roll_forward_job(
                    pool,
                    job,
                    "source_policy_refresh",
                    "Retrieve updated publisher evidence",
                )
                .await;
            }
            set_status(pool, job, "held").await?;
        }
        let mut db = pool.acquire().await?;
        event(
            &mut db,
            Some(&job.assignment),
            Some(&job.key),
            "source_policy_hold",
            &json!({"publishedRevision":published}),
        )
        .await?;
        return Ok(());
    }
    let mut changed = false;
    for image in &images {
        changed |= retrieval::image_for_article(pool, &snapshots, image)
            .await?
            .is_none();
    }
    for snapshot in &snapshots {
        let old = retrieval::load_snapshot(pool, snapshot).await?;
        let report = text(&old["reportId"], 128)?;
        let fresh = retrieval::retrieve_fresh(pool, &report)
            .await
            .context("Source recheck failed")?;
        let new_id = text(&fresh["snapshotId"], 128)?;
        changed |= new_id != *snapshot;
    }
    if !changed {
        let mut db = pool.acquire().await?;
        event(
            &mut db,
            Some(&job.assignment),
            Some(&job.key),
            "source_rechecked",
            &json!({"changed":false}),
        )
        .await?;
        return Ok(());
    }
    // An existing correction is already being prepared. Its own writer will
    // obtain fresh evidence, and the next scan will revisit it if it is held.
    if published.is_some() && !matches!(status.as_str(), "published" | "held") {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(EDITOR_LOCK)
        .execute(&mut *tx)
        .await?;
    lock_job(&mut tx, job).await?;
    let next = job.version + 1;
    let cutoff = next_slot(Utc::now());
    let (snapshot,kind,priority,sections): (String,String,i32,Vec<String>) = sqlx::query_as(
        "SELECT cluster_snapshot_id,kind,priority,sections FROM newsroom_assignment_versions WHERE assignment_id=$1 AND version=$2"
    ).bind(&job.assignment).bind(job.version).fetch_one(&mut *tx).await?;
    if status != "published" {
        sqlx::query("UPDATE newsroom_assignment_versions SET status='superseded',updated_at=now() WHERE assignment_id=$1 AND version=$2")
            .bind(&job.assignment).bind(job.version).execute(&mut *tx).await?;
    }
    sqlx::query("INSERT INTO newsroom_assignment_versions(assignment_id,version,cluster_snapshot_id,edition_slot,deadline,kind,priority,sections,commission,status)
        VALUES($1,$2,$3,$4,$4,$5,$6,$7,$8,'commissioned')")
        .bind(&job.assignment).bind(next).bind(snapshot).bind(cutoff).bind(kind).bind(priority).bind(sections).bind(commission)
        .execute(&mut *tx).await?;
    sqlx::query("INSERT INTO newsroom_assignment_sources(assignment_id,version,report_id,position,selected)
        SELECT assignment_id,$3,report_id,position,selected FROM newsroom_assignment_sources WHERE assignment_id=$1 AND version=$2")
        .bind(&job.assignment).bind(job.version).bind(next).execute(&mut *tx).await?;
    sqlx::query("UPDATE newsroom_assignments SET current_version=$2 WHERE id=$1")
        .bind(&job.assignment)
        .bind(next)
        .execute(&mut *tx)
        .await?;
    let key = format!("writer:{}:{next}", job.assignment);
    sqlx::query("INSERT INTO newsroom_jobs(key,kind,assignment_id,version,state,priority) VALUES($1,'writer',$2,$3,'pending',100)")
        .bind(&key).bind(&job.assignment).bind(next).execute(&mut *tx).await?;
    event(
        &mut tx,
        Some(&job.assignment),
        Some(&job.key),
        "source_changed",
        &json!({"nextVersion":next}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

struct InventoryItem {
    article: Value,
    entry: Option<Value>,
    assignment: Option<(String, i32)>,
    evidence_at: DateTime<Utc>,
    priority: i32,
}
fn inventory_card(item: &InventoryItem) -> Value {
    let a = &item.article;
    json!({"id":a["id"],"headline":a["headline"],"summary":a["summary"],"kind":a["kind"],
        "sectionSlugs":a["sectionSlugs"],"image":!a["image"].is_null(),"evidenceAt":timestamp(item.evidence_at)})
}
async fn usable_entry(pool: &PgPool, entry: &Value, cutoff: DateTime<Utc>) -> Result<bool> {
    if !dt(&entry["evidenceAt"]).is_ok_and(|t| t <= cutoff) {
        return Ok(false);
    }
    let snapshots = strings(&entry["snapshotIds"], 12)?;
    if snapshots.is_empty() {
        return Ok(false);
    }
    for snapshot in &snapshots {
        if !retrieval::evidence_allowed(pool, snapshot).await? {
            return Ok(false);
        }
    }
    for image in strings(&entry["imageCandidateIds"], 21)? {
        if retrieval::image_for_article(pool, &snapshots, &image)
            .await?
            .is_none()
        {
            return Ok(false);
        }
    }
    Ok(true)
}
async fn sync_publications(pool: &PgPool) -> Result<()> {
    sqlx::query("UPDATE newsroom_assignment_versions v SET status='published',updated_at=now()
        FROM newsroom_assignments a,newsroom_drafts d,newsroom_reviews r,articles p,article_revision_evidence e
        WHERE a.id=v.assignment_id AND a.current_version=v.version
          AND d.assignment_id=v.assignment_id AND d.version=v.version AND r.draft_id=d.id AND r.decision='approve'
          AND p.id=a.article_id AND p.revision=(d.article->>'revision')::integer AND p.withdrawal IS NULL
          AND e.article_id=p.id AND e.revision=p.revision AND e.assignment_id=a.id AND e.assignment_version=v.version
          AND to_jsonb(e.snapshot_ids)=d.entry->'snapshotIds' AND to_jsonb(e.image_candidate_ids)=d.entry->'imageCandidateIds'
          AND v.status IN ('ready','staged')")
        .execute(pool).await?;
    sqlx::query(
        "UPDATE newsroom_edition_plans p SET state='published',updated_at=now()
        FROM editions e WHERE p.slot=e.scheduled_at AND p.id=e.id AND p.state <> 'published'",
    )
    .execute(pool)
    .await?;
    // Move missed private inventory forward. The next slot still checks its
    // original evidence timestamps before the article can be selected.
    let current = slot(Utc::now());
    sqlx::query("UPDATE newsroom_assignment_versions SET edition_slot=$2,deadline=$2,status='ready',updated_at=now()
        WHERE edition_slot < $1 AND status IN ('ready','staged')")
        .bind(current).bind(current).execute(pool).await?;
    Ok(())
}
async fn inventory(
    pool: &PgPool,
    cutoff: DateTime<Utc>,
    through_slot: DateTime<Utc>,
) -> Result<Vec<InventoryItem>> {
    let mut out = Vec::new();
    let mut used = HashSet::new();
    let private: Vec<(String,i32,i32,Value)> = sqlx::query_as(
        "SELECT v.assignment_id,v.version,v.priority,d.entry FROM newsroom_assignment_versions v
         JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
         JOIN newsroom_drafts d ON d.assignment_id=v.assignment_id AND d.version=v.version
         JOIN newsroom_reviews r ON r.draft_id=d.id AND r.decision='approve'
         WHERE d.attempt=(SELECT max(x.attempt) FROM newsroom_drafts x WHERE x.assignment_id=d.assignment_id AND x.version=d.version)
           AND r.policy_version=$2 AND r.context_hash=d.context_hash AND d.context_hash IS NOT NULL
           AND v.status IN ('ready','staged') AND v.edition_slot <= $1
         ORDER BY v.priority DESC,v.updated_at DESC,a.id LIMIT 1000"
    ).bind(through_slot).bind(EDITORIAL_POLICY).fetch_all(pool).await?;
    for (assignment, version, priority, entry) in private {
        if !usable_entry(pool, &entry, cutoff).await? {
            continue;
        }
        let article = entry["article"].clone();
        let article_id = text(&article["id"], 128)?;
        if !used.insert(article_id) {
            continue;
        }
        let evidence_at = dt(&entry["evidenceAt"])?;
        out.push(InventoryItem {
            article,
            entry: Some(entry),
            assignment: Some((assignment, version)),
            evidence_at,
            priority,
        });
    }
    let candidates = out.iter().map(|item| &item.article).collect::<Vec<_>>();
    let mut db = pool.acquire().await?;
    let fresh = publication::fresh_article_ids(&mut db, &candidates, Utc::now())
        .await
        .map_err(|e| anyhow::anyhow!("Fresh coverage check: {}", e.1["message"]))?;
    out.retain(|item| item.article["id"].as_str().is_some_and(|id| fresh.contains(id)));
    Ok(out)
}
fn check_layout(
    groups: &Value,
    inventory: &[InventoryItem],
    allow_partial: bool,
) -> Result<HashSet<String>> {
    let object = groups.as_object().context("Missing edition groups")?;
    ensure!(
        object.len() == SECTIONS.len() && SECTIONS.iter().all(|s| object.contains_key(*s)),
        "Edition needs all sections"
    );
    let by_id: HashMap<_, _> = inventory
        .iter()
        .filter_map(|item| item.article["id"].as_str().map(|id| (id, item)))
        .collect();
    let mut references = HashSet::new();
    for section in SECTIONS {
        let groups = arr(&object[section])?;
        let unfilled = section != "frontpage"
            && !inventory.iter().any(|item| {
                item.article["sectionSlugs"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|s| s == section))
            });
        ensure!(
            (!groups.is_empty() || (allow_partial && unfilled)) && groups.len() <= 12,
            "Invalid section groups"
        );
        let mut group_ids = HashSet::new();
        let mut stories = HashSet::new();
        let mut coverage = Vec::new();
        for group in groups {
            let group_id = text(&group["id"], 128)?;
            ensure!(
                crate::reader::valid_id(&group_id) && group_ids.insert(group_id),
                "Invalid group ID"
            );
            let ids = strings(&group["articleIds"], 30)?;
            ensure!(!ids.is_empty(), "Empty edition group");
            for id in ids {
                ensure!(stories.insert(id.clone()), "Repeated section story");
                let item = by_id.get(id.as_str()).context("Unknown edition article")?;
                let signature = Coverage::new(&item.article);
                ensure!(
                    !coverage.iter().any(|other| signature.same_as(other)),
                    "Overlapping edition coverage"
                );
                coverage.push(signature);
                if section != "frontpage" {
                    ensure!(
                        item.article["sectionSlugs"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|s| s == section)),
                        "Article is not in its selected section"
                    );
                }
                references.insert(id);
            }
        }
    }
    Ok(references)
}
fn edition_groups(name: &str, stories: &[Value]) -> Value {
    Value::Array(
        stories
            .chunks(30)
            .take(12)
            .enumerate()
            .map(|(index, chunk)| {
                let key = if index == 0 {
                    name.to_owned()
                } else {
                    format!("{name}-{}", index + 1)
                };
                json!({"id":key,"heading":null,"articleIds":chunk})
            })
            .collect(),
    )
}
fn distinct_inventory<'a>(
    items: impl IntoIterator<Item = &'a InventoryItem>,
) -> Vec<&'a InventoryItem> {
    let mut coverage = Vec::new();
    items
        .into_iter()
        .filter(|item| {
            let signature = Coverage::new(&item.article);
            if coverage.iter().any(|other| signature.same_as(other)) {
                return false;
            }
            coverage.push(signature);
            true
        })
        .collect()
}

fn fallback_layout(inventory: &[InventoryItem]) -> Value {
    let mut ordered: Vec<_> = inventory.iter().collect();
    ordered.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| b.evidence_at.cmp(&a.evidence_at))
            .then_with(|| a.article["id"].as_str().cmp(&b.article["id"].as_str()))
    });
    let mut result = serde_json::Map::new();
    for section in SECS {
        let ids: Vec<_> = distinct_inventory(ordered.iter().copied().filter(|item| {
            item.article["sectionSlugs"]
                .as_array()
                .is_some_and(|a| a.iter().any(|s| s == section))
        }))
        .into_iter()
        .take(360)
        .map(|i| i.article["id"].clone())
        .collect();
        result.insert(section.into(), edition_groups(section, &ids));
    }
    let ordered = distinct_inventory(ordered);
    let mut lead = Vec::new();
    let mut seen = HashSet::new();
    if let Some(item) = ordered.first() {
        let key = item.article["id"].as_str().unwrap_or("").to_owned();
        seen.insert(key);
        lead.push(item.article["id"].clone());
    }
    for section in SECS {
        if let Some(item) = ordered.iter().find(|item| {
            item.article["sectionSlugs"]
                .as_array()
                .is_some_and(|a| a.iter().any(|s| s == section))
        }) {
            let key = item.article["id"].as_str().unwrap_or("").to_owned();
            if seen.insert(key) {
                lead.push(item.article["id"].clone());
            }
        }
    }
    for item in ordered {
        if lead.len() >= 100 {
            break;
        }
        let key = item.article["id"].as_str().unwrap_or("").to_owned();
        if seen.insert(key) {
            lead.push(item.article["id"].clone());
        }
    }
    // Spread verified photographs through the first rows and later story groups.
    // Keep the editorial lead even when its companion is the illustrated story.
    if lead.len() > 1 {
        let illustrated: HashSet<&str> = inventory
            .iter()
            .filter(|item| !item.article["image"].is_null())
            .filter_map(|item| item.article["id"].as_str())
            .collect();
        let first = lead.remove(0);
        let (pictures, plain): (Vec<_>, Vec<_>) = lead
            .into_iter()
            .partition(|article| article.as_str().is_some_and(|id| illustrated.contains(id)));
        let mut reordered = plain;
        let first_slot = if first.as_str().is_some_and(|id| illustrated.contains(id)) {
            4
        } else {
            0
        };
        for (index, picture) in pictures.into_iter().enumerate() {
            let position = (first_slot + index * 4).min(reordered.len());
            reordered.insert(position, picture);
        }
        lead = vec![first];
        lead.extend(reordered);
    }
    result.insert("frontpage".into(), edition_groups("lead", &lead));
    Value::Object(result)
}
async fn stage_at(
    pool: &PgPool,
    edition_slot: DateTime<Utc>,
    mut launch_cutoff: Option<DateTime<Utc>>,
) -> Result<Value> {
    // A cold launch may use approved evidence obtained during the current slot.
    let has_edition: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM editions)")
        .fetch_one(pool)
        .await?;
    if launch_cutoff.is_none() && edition_slot == slot(Utc::now()) && !has_edition {
        launch_cutoff = Some(Utc::now());
    }
    let occupied: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at=$1)")
            .bind(edition_slot)
            .fetch_one(pool)
            .await?;
    if occupied {
        return Ok(json!({"state":"published","editionSlot":timestamp(edition_slot)}));
    }
    if launch_cutoff.is_none() {
        let staged_launch: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM staged_editions
             WHERE scheduled_at=$1 AND (bundle -> -1) ? 'launchCutoff')",
        )
        .bind(edition_slot)
        .fetch_one(pool)
        .await?;
        if staged_launch {
            if publication::staged_bundle_valid(pool, edition_slot)
                .await
                .map_err(|e| anyhow::anyhow!("Stage validation: {}", e.1["message"]))?
            {
                return Ok(
                    json!({"state":"staged","editionSlot":timestamp(edition_slot),"replayed":true}),
                );
            }
            if edition_slot == slot(Utc::now()) {
                launch_cutoff = Some(Utc::now());
            }
        }
    }
    let cutoff = launch_cutoff.unwrap_or(edition_slot);
    // A launch can use already approved work commissioned for the upcoming
    // slot, provided its evidence is available by the launch cutoff.
    let through_slot = if launch_cutoff.is_some() {
        next_slot(edition_slot)
    } else {
        edition_slot
    };
    let inventory = inventory(pool, cutoff, through_slot).await?;
    let requested = number(
        "RED_LETTER_EDITOR_TARGET",
        number("RED_LETTER_ARTICLE_TARGET", 100, 1, 1000),
        1,
        1000,
    );
    let unique = distinct_inventory(inventory.iter());
    let new = unique.len();
    let (commissioned, reviewed): (i64, i64) = sqlx::query_as(
        "SELECT count(*),count(*) FILTER (WHERE v.status IN ('ready','staged')) FROM newsroom_assignment_versions v
         JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
         WHERE v.edition_slot=$1 AND v.kind <> 'urgent' AND v.status NOT IN ('held','superseded','published')",
    )
    .bind(edition_slot)
    .fetch_one(pool)
    .await?;
    let capacity = json!({"requested":requested,"commissionCeiling":model::commission_target(requested),
        "commissioned":commissioned,"reviewedAssignments":reviewed,"approvedNew":new,"carried":0,"distinctApproved":unique.len(),
        "shortfall":requested.saturating_sub(new),
        "desks":SECS.iter().map(|section| json!({"section":section,"approved":unique.iter().filter(|item|
            item.article["sectionSlugs"].as_array().is_some_and(|a| a.iter().any(|s| s == section))
        ).count()})).collect::<Vec<_>>()});
    let missing: Vec<_> = SECS
        .iter()
        .copied()
        .filter(|s| {
            !inventory.iter().any(|item| {
                item.article["sectionSlugs"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == *s))
            })
        })
        .collect();
    let edition_id = issue_id(edition_slot);
    let private: Vec<_> = unique
        .iter()
        .filter(|item| item.entry.is_some())
        .map(|item| &item.article)
        .collect();
    let mut db = pool.acquire().await?;
    let new_coverage = publication::has_new_coverage(&mut db, &private, Utc::now())
        .await
        .map_err(|e| anyhow::anyhow!("Coverage validation: {}", e.1["message"]))?;
    drop(db);
    let early_release = launch_cutoff.is_none() && new < requested
        && consumed_by_launch(pool, edition_slot).await?;
    let allow_partial = edition_slot == slot(Utc::now()) && new_coverage && !early_release;
    if early_release || !new_coverage || (!missing.is_empty() && !allow_partial) {
        let reason = if early_release {
            "early_edition_already_published"
        } else if new_coverage {
            "missing_eligible_sections"
        } else {
            "no_new_distinct_private_coverage"
        };
        let mut tx = publication::locked(pool)
            .await
            .map_err(|e| anyhow::anyhow!("Publication lock: {}", e.1["message"]))?;
        let published: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at=$1)")
                .bind(edition_slot)
                .fetch_one(&mut *tx)
                .await?;
        if published {
            return Ok(json!({"state":"published","editionSlot":timestamp(edition_slot)}));
        }
        if !early_release && publication::staged_bundle_valid_in(&mut tx, edition_slot)
            .await
            .map_err(|e| anyhow::anyhow!("Stage validation: {}", e.1["message"]))?
        {
            return Ok(
                json!({"state":"staged","editionSlot":timestamp(edition_slot),"replayed":true}),
            );
        }
        sqlx::query(
            "INSERT INTO newsroom_edition_plans(slot,id,state,detail) VALUES($1,$2,'held',$3)
            ON CONFLICT(slot) DO UPDATE SET state='held',detail=EXCLUDED.detail,updated_at=now()",
        )
        .bind(edition_slot)
        .bind(&edition_id)
        .bind(
            json!({"missingSections":missing,"reason":reason,"capacity":capacity,
            "nextCheckAt":timestamp(Utc::now() + Duration::seconds(
                number("RED_LETTER_STAGE_INTERVAL_SECONDS",60,15,900) as i64)),
            "cutoff":timestamp(cutoff)}),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(
            json!({"state":"held","editionSlot":timestamp(edition_slot),"missingSections":missing,"reason":reason}),
        );
    }
    let cards: Vec<_> = inventory.iter().map(inventory_card).collect();
    let fingerprint_data: Vec<_> = inventory
        .iter()
        .map(|item| {
            json!({"article":item.article,
        "entry":item.entry,"assignment":item.assignment,"evidenceAt":timestamp(item.evidence_at)})
        })
        .collect();
    let fingerprint = format!(
        "{:x}",
        Sha256::digest(
            json!({"layoutVersion":3,"inventory":fingerprint_data})
                .to_string()
                .as_bytes()
        )
    );
    let prior: Option<(String, Value)> =
        sqlx::query_as("SELECT state,detail FROM newsroom_edition_plans WHERE slot=$1")
            .bind(edition_slot)
            .fetch_optional(pool)
            .await?;
    let priority_layout = setting("RED_LETTER_LAYOUT_STRATEGY").as_deref() == Some("priority");
    if prior.as_ref().is_some_and(|(state, detail)| {
        state == "staged"
            && detail["inventoryHash"] == fingerprint
            && (!priority_layout
                || detail["layoutSource"] == "priority"
                || (allow_partial
                    && (detail["layoutSource"] == "launch" || detail["layoutSource"] == "partial")))
    }) && publication::staged_bundle_valid(pool, edition_slot)
        .await
        .map_err(|e| anyhow::anyhow!("Stage validation: {}", e.1["message"]))?
    {
        return Ok(json!({"state":"staged","editionSlot":timestamp(edition_slot),"replayed":true}));
    }
    let input = json!({"role":"edition","editionSlot":timestamp(edition_slot),"cutoff":timestamp(cutoff),
        "inventory":cards,"sections":SECTIONS});
    let (mut groups, mut source, mut layout_call) = if allow_partial && !missing.is_empty() {
        (
            fallback_layout(&inventory),
            if launch_cutoff.is_some() {
                "launch"
            } else {
                "partial"
            },
            None,
        )
    } else if priority_layout {
        (fallback_layout(&inventory), "priority", None)
    } else {
        match model::call_tracked(pool, "edition", None, &input).await {
            Ok((response, call))
                if check_layout(&response["groupsBySection"], &inventory, allow_partial)
                    .is_ok() =>
            {
                (response["groupsBySection"].clone(), "model", Some(call))
            }
            Ok((_, call)) => {
                let mut db = pool.acquire().await?;
                model::decision(&mut db, call, 0).await?;
                (fallback_layout(&inventory), "fallback", None)
            }
            Err(_) => (fallback_layout(&inventory), "fallback", None),
        }
    };
    let mut references = check_layout(&groups, &inventory, allow_partial)?;
    // A valid layout can omit approved stories. Fill the front page from the
    // validated inventory when the model leaves usable slots empty.
    let front_count: usize = groups["frontpage"].as_array().into_iter().flatten()
        .filter_map(|g| g["articleIds"].as_array()).map(Vec::len).sum();
    if front_count < requested.min(new).min(100) {
        groups["frontpage"] = fallback_layout(&inventory)["frontpage"].take();
        references = check_layout(&groups, &inventory, allow_partial)?;
    }
    let selected_private: Vec<_> = inventory
        .iter()
        .filter(|item| {
            item.entry.is_some()
                && item.article["id"]
                    .as_str()
                    .is_some_and(|id| references.contains(id))
        })
        .map(|item| &item.article)
        .collect();
    let mut db = pool.acquire().await?;
    let selected_new = publication::has_new_coverage(&mut db, &selected_private, Utc::now())
        .await
        .map_err(|e| anyhow::anyhow!("Coverage validation: {}", e.1["message"]))?;
    drop(db);
    if !selected_new {
        if let Some(call) = layout_call.take() {
            let mut db = pool.acquire().await?;
            model::decision(&mut db, call, 0).await?;
        }
        groups = fallback_layout(&inventory);
        source = "fallback";
        references = check_layout(&groups, &inventory, allow_partial)?;
    }
    let edition =
        json!({"id":edition_id,"scheduledAt":timestamp(edition_slot),"groupsBySection":groups});
    let edition = Contract::new(true)?
        .normalize("EditionInput", edition)
        .map_err(|_| anyhow::anyhow!("Edition contract rejected layout"))?;
    let entries: Vec<_> = inventory
        .iter()
        .filter(|item| {
            item.article["id"]
                .as_str()
                .is_some_and(|id| references.contains(id))
        })
        .filter_map(|item| item.entry.clone())
        .collect();
    let mut tx = publication::locked(pool)
        .await
        .map_err(|e| anyhow::anyhow!("Publication lock: {}", e.1["message"]))?;
    let replayed = publication::stage_bundle(&mut tx, &edition, &entries, launch_cutoff)
        .await
        .map_err(|e| anyhow::anyhow!("Edition held: {}", e.1["message"]))?;
    if let Some(call) = layout_call {
        model::decision(&mut tx, call, references.len()).await?;
    }
    let published: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at=$1)")
            .bind(edition_slot)
            .fetch_one(&mut *tx)
            .await?;
    if published {
        return Ok(json!({"state":"published","editionSlot":timestamp(edition_slot)}));
    }
    sqlx::query("INSERT INTO newsroom_edition_plans(slot,id,state,layout,detail) VALUES($1,$2,'staged',$3,$4)
        ON CONFLICT(slot) DO UPDATE SET state='staged',layout=EXCLUDED.layout,detail=EXCLUDED.detail,updated_at=now()")
        .bind(edition_slot).bind(&edition_id).bind(&edition).bind(json!({"inventoryHash":fingerprint,"layoutSource":source,"launchCutoff":launch_cutoff.map(timestamp),"capacity":capacity}))
        .execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE newsroom_assignment_versions SET status='ready',updated_at=now()
        WHERE edition_slot=$1 AND status='staged'",
    )
    .bind(edition_slot)
    .execute(&mut *tx)
    .await?;
    for item in &inventory {
        if let Some((assignment, version)) = &item.assignment {
            if item.article["id"]
                .as_str()
                .is_some_and(|id| references.contains(id))
            {
                sqlx::query("UPDATE newsroom_assignment_versions SET status='staged',edition_slot=$3,deadline=$4,updated_at=now()
                    WHERE assignment_id=$1 AND version=$2 AND status IN ('ready','staged')")
                    .bind(assignment).bind(version).bind(edition_slot).bind(cutoff).execute(&mut *tx).await?;
            }
        }
    }
    event(
        &mut tx,
        None,
        None,
        "edition_staged",
        &json!({"slot":timestamp(edition_slot),"layoutSource":source,
        "newArticles":entries.len(),"references":references.len()}),
    )
    .await?;
    tx.commit().await?;
    Ok(
        json!({"state":"staged","editionSlot":timestamp(edition_slot),"id":edition_id,"newArticles":entries.len(),"replayed":replayed}),
    )
}

pub(crate) async fn stage(pool: &PgPool, current: bool, launch: bool) -> Result<Value> {
    if mode()? != "publish" {
        return Ok(json!({"state":"shadow","staged":false}));
    }
    sync_publications(pool).await?;
    let now = Utc::now();
    let current_slot = slot(now);
    if launch {
        return stage_at(pool, current_slot, Some(now)).await;
    }
    if current {
        return stage_at(pool, current_slot, None).await;
    }
    let current_result = stage_at(pool, current_slot, None).await;
    let next_result = stage_at(pool, next_slot(now), None).await;
    match (current_result, next_result) {
        (Ok(current), Ok(next)) => Ok(json!({"current":current,"next":next})),
        (Err(error), Ok(next)) => {
            eprintln!("Current edition planning deferred: {error:#}");
            Ok(json!({"current":{"state":"held"},"next":next}))
        }
        (_, Err(error)) => Err(error),
    }
}
pub(crate) async fn status(pool: &PgPool) -> Result<Value> {
    Ok(sqlx::query_scalar(
        "SELECT jsonb_build_object(
          'assignments',(SELECT count(*) FROM newsroom_assignments),
          'versions',COALESCE((SELECT jsonb_object_agg(status,n) FROM
             (SELECT status,count(*) n FROM newsroom_assignment_versions GROUP BY status) q),'{}'::jsonb),
          'jobs',COALESCE((SELECT jsonb_object_agg(state,n) FROM
             (SELECT state,count(*) n FROM newsroom_jobs GROUP BY state) q),'{}'::jsonb),
          'reviews',COALESCE((SELECT jsonb_object_agg(decision,n) FROM
             (SELECT decision,count(*) n FROM newsroom_reviews GROUP BY decision) q),'{}'::jsonb),
          'editions',COALESCE((SELECT jsonb_agg(to_jsonb(p) ORDER BY slot DESC)
             FROM (SELECT slot,id,state,detail FROM newsroom_edition_plans ORDER BY slot DESC LIMIT 4) p),'[]'::jsonb),
          'recentEvents',COALESCE((SELECT jsonb_agg(to_jsonb(e) ORDER BY id DESC)
             FROM (SELECT id,occurred_at,assignment_id,job_key,event,detail FROM newsroom_events ORDER BY id DESC LIMIT 20) e),'[]'::jsonb)
        )"
    ).fetch_one(pool).await?)
}
fn print_result(label: &str, result: &Result<Value>) {
    match result {
        Ok(v) => println!("{label}: {v}"),
        Err(e) => eprintln!("{label}: {e:#}"),
    }
}
async fn once(pool: &PgPool, skip_poll: bool, current: bool) -> Result<()> {
    let mut errors = Vec::new();
    if !skip_poll {
        let result = discovery::poll(pool, false).await;
        print_result("poll", &result);
        if let Err(e) = result {
            errors.push(format!("poll: {e:#}"));
        }
    }
    let result = discovery::cluster(pool).await;
    print_result("cluster", &result);
    if let Err(e) = result {
        errors.push(format!("cluster: {e:#}"));
    }
    let result = editor(pool, current, false).await;
    print_result("editor", &result);
    if let Err(e) = result {
        errors.push(format!("editor: {e:#}"));
    }
    if let Err(e) = queue_revalidations(pool).await {
        errors.push(format!("revalidation: {e:#}"));
    }
    let result = writer(pool).await;
    print_result("writer", &result);
    if let Err(e) = result {
        errors.push(format!("writer: {e:#}"));
    }
    let result = stage(pool, current, false).await;
    print_result("stage", &result);
    if let Err(e) = result {
        errors.push(format!("stage: {e:#}"));
    }
    if mode()? == "publish" {
        if let Err(e) = refresh_briefing(pool).await {
            errors.push(format!("briefing: {e:#}"));
        }
        if let Err(e) = close_live(pool).await {
            errors.push(format!("live: {e:#}"));
        }
    }
    if !errors.is_empty() {
        bail!("{}", errors.join("; "));
    }
    Ok(())
}
async fn next_boundary() {
    let interval = number("RED_LETTER_CLUSTER_INTERVAL_SECONDS", 1200, 60, 3600) as i64;
    let now = Utc::now().timestamp();
    tokio::time::sleep(StdDuration::from_secs(
        (interval - now.rem_euclid(interval)) as u64,
    ))
    .await;
}
async fn poll_loop(pool: PgPool) -> Result<()> {
    loop {
        if setting("RED_LETTER_POLL_PAUSED").as_deref() != Some("true")
            && let Err(e) = discovery::poll(&pool, false).await
        {
            eprintln!("Feed polling failed: {e:#}");
        }
        tokio::time::sleep(StdDuration::from_secs(number(
            "RED_LETTER_POLL_SCAN_SECONDS",
            30,
            15,
            300,
        ) as u64))
        .await;
    }
}
async fn cluster_loop(pool: PgPool) -> Result<()> {
    loop {
        if let Err(e) = crate::analytics::track(&pool, "cluster", discovery::cluster(&pool)).await {
            eprintln!("Clustering failed: {e:#}");
        }
        next_boundary().await;
    }
}
async fn editor_loop(pool: PgPool) -> Result<()> {
    loop {
        let mut interval = number("RED_LETTER_EDITOR_INTERVAL_SECONDS", 60, 15, 900) as u64;
        if model::ready_for("editor")
            && let Err(e) =
                crate::analytics::track(&pool, "editor", editor(&pool, false, false)).await
        {
            if let Some(deferred) = e.downcast_ref::<model::Deferred>() {
                interval = interval.max(deferred.seconds.clamp(30, 900) as u64);
            }
            eprintln!("Editor deferred: {e:#}");
        }
        if let Err(e) = queue_revalidations(&pool).await {
            eprintln!("Revalidation scan failed: {e:#}");
        }
        tokio::time::sleep(StdDuration::from_secs(interval)).await;
    }
}
/// Rights containment runs independently of model readiness and publication
/// mode. Public reads enforce the same rights while this loop is stopped.
async fn safety_scan(pool: &PgPool) -> Result<()> {
    let mut after = String::new();
    loop {
        let rows: Vec<(String, i32, Vec<String>)> = sqlx::query_as(
            "SELECT a.id,a.revision,e.snapshot_ids FROM articles a
             JOIN article_revision_evidence e ON e.article_id=a.id AND e.revision=a.revision
             WHERE a.withdrawal IS NULL AND a.id > $1 ORDER BY a.id LIMIT 250",
        )
        .bind(&after)
        .fetch_all(pool)
        .await?;
        if rows.is_empty() {
            break;
        }
        let mut connection = pool.acquire().await?;
        let registry = retrieval::rights_registry(&mut connection).await?;
        let mut revoked = Vec::new();
        for (id, revision, snapshots) in &rows {
            if retrieval::text_revoked(&mut connection, snapshots, &registry).await? {
                revoked.push((id.clone(), *revision));
            }
        }
        drop(connection);
        for (id, expected) in revoked {
            let mut tx = publication::locked(pool)
                .await
                .map_err(|e| anyhow::anyhow!("Safety lock: {}", e.1["message"]))?;
            let current: Option<(i32, Vec<String>)> = sqlx::query_as(
                "SELECT a.revision,e.snapshot_ids FROM articles a
                 JOIN article_revision_evidence e ON e.article_id=a.id AND e.revision=a.revision
                 WHERE a.id=$1 AND a.withdrawal IS NULL FOR UPDATE OF a",
            )
            .bind(&id)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((revision, snapshots)) = current else {
                continue;
            };
            if revision != expected {
                continue;
            }
            let registry = retrieval::rights_registry(&mut tx).await?;
            if !retrieval::text_revoked(&mut tx, &snapshots, &registry).await? {
                continue;
            }
            let notice = json!({"revision":revision + 1,
                "notice":"Withdrawn because supporting source material is no longer eligible for publication."});
            publication::withdraw(&mut tx, &id, &notice)
                .await
                .map_err(|e| anyhow::anyhow!("Safety withdrawal held: {}", e.1["message"]))?;
            event(
                &mut tx,
                None,
                None,
                "source_policy_withdrawal",
                &json!({"articleId":id}),
            )
            .await?;
            tx.commit().await?;
        }
        after = rows.last().unwrap().0.clone();
    }
    Ok(())
}

async fn safety_loop(pool: PgPool) -> Result<()> {
    loop {
        if let Err(error) = safety_scan(&pool).await {
            eprintln!("Publication safety scan failed: {error:#}");
        }
        tokio::time::sleep(StdDuration::from_secs(60)).await;
    }
}

async fn writer_loop(pool: PgPool) -> Result<()> {
    loop {
        if let Err(e) = crate::analytics::track(&pool, "writer", writer(&pool)).await {
            eprintln!("Writer deferred: {e:#}");
        }
        tokio::time::sleep(StdDuration::from_secs(number(
            "RED_LETTER_WRITER_INTERVAL_SECONDS",
            5,
            5,
            300,
        ) as u64))
        .await;
    }
}
async fn stage_loop(pool: PgPool) -> Result<()> {
    loop {
        if let Err(e) = crate::analytics::track(&pool, "edition", stage(&pool, false, false)).await
        {
            eprintln!("Edition planning deferred: {e:#}");
        }
        if mode().is_ok_and(|m| m == "publish") {
            if let Err(e) = refresh_briefing(&pool).await {
                eprintln!("Catch-up deferred: {e:#}");
            }
            if let Err(e) = close_live(&pool).await {
                eprintln!("Live closure deferred: {e:#}");
            }
        }
        tokio::time::sleep(StdDuration::from_secs(number(
            "RED_LETTER_STAGE_INTERVAL_SECONDS",
            60,
            15,
            900,
        ) as u64))
        .await;
    }
}
async fn worker(pool: &PgPool) -> Result<()> {
    mode()?;
    let mut tasks = JoinSet::new();
    tasks.spawn(poll_loop(pool.clone()));
    tasks.spawn(cluster_loop(pool.clone()));
    tasks.spawn(editor_loop(pool.clone()));
    tasks.spawn(writer_loop(pool.clone()));
    tasks.spawn(safety_loop(pool.clone()));
    tasks.spawn(stage_loop(pool.clone()));
    tasks.spawn(crate::operations::run(pool.clone()));
    tokio::select! {
        result = tasks.join_next() => {
            if let Some(result) = result { result.context("Newsroom loop stopped")??; }
            bail!("Newsroom loop stopped")
        }
        result = tokio::signal::ctrl_c() => { result?; tasks.abort_all(); Ok(()) }
    }
}
pub async fn run(pool: &PgPool, args: &[String]) -> Result<()> {
    let current = args.iter().any(|a| a == "--current");
    let launch = args.iter().any(|a| a == "--launch");
    if launch {
        ensure!(
            matches!(
                args.first().map(String::as_str),
                Some("newsroom-editor" | "newsroom-stage")
            ),
            "--launch is only available for newsroom-editor and newsroom-stage"
        );
    }
    if matches!(
        args.first().map(String::as_str),
        Some("newsroom-editor" | "newsroom-stage")
    ) {
        ensure!(
            args.iter()
                .skip(1)
                .all(|a| matches!(a.as_str(), "--current" | "--launch")),
            "Expected --current or --launch"
        );
    }
    match args.first().map(String::as_str) {
        Some("newsroom-worker") => worker(pool).await,
        Some("newsroom-run") => once(pool, args.iter().any(|a| a == "--skip-poll"), current).await,
        Some("newsroom-status") => {
            println!("{}", status(pool).await?);
            Ok(())
        }
        Some("newsroom-poll") => {
            println!(
                "{}",
                discovery::poll(pool, args.iter().any(|a| a == "--force")).await?
            );
            Ok(())
        }
        Some("newsroom-cluster") => {
            println!("{}", discovery::cluster(pool).await?);
            Ok(())
        }
        Some("newsroom-editor") => {
            println!("{}", editor(pool, current, launch).await?);
            Ok(())
        }
        Some("newsroom-writer") => {
            println!("{}", writer(pool).await?);
            Ok(())
        }
        Some("newsroom-stage") => {
            println!("{}", stage(pool, current, launch).await?);
            Ok(())
        }
        _ => bail!("Unknown newsroom command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_work_is_bounded_and_respects_the_model_ceiling() {
        assert_eq!(replacement_ceiling(100, 0), model::commission_target(100));
        assert_eq!(replacement_ceiling(100, -1), model::commission_target(100));
        assert_eq!(replacement_ceiling(100, 3), model::commission_target(103));
        assert_eq!(replacement_ceiling(100, 100), model::commission_target(105));
    }

    #[test]
    fn editorial_reasons_have_a_separate_limit_from_evidence_ids() {
        let review = json!(["Source attribution was checked. ".repeat(20)]);
        assert!(unique_texts(&review, 30, 2000).is_ok());
        assert!(strings(&review, 30).is_err());
        assert!(unique_texts(&json!(["x".repeat(2001)]), 30, 2000).is_err());
        assert!(unique_texts(&json!([" "]), 30, 2000).is_err());
        assert!(unique_texts(&json!(["same", "same"]), 30, 2000).is_err());
    }

    fn report(id: &str, source: &str, group: &str, syndication: Option<&str>) -> Value {
        json!({"id":id,"sourceId":source,"independenceGroup":group,"syndicationGroup":syndication})
    }
    #[test]
    fn evidence_history_is_only_a_tiebreaker_among_eligible_reports() {
        let history = HashMap::from([("full".to_owned(), true), ("brief".to_owned(), false)]);
        let candidate = |source: &str, allowed: bool| json!({"reports":[
            {"sourceId":"brief","eligibleForArticle":true},
            {"sourceId":source,"eligibleForArticle":allowed}
        ]});
        assert_eq!(evidence_priority(&candidate("full", true), &history), 0);
        assert_eq!(evidence_priority(&candidate("new", true), &history), 1);
        assert_eq!(evidence_priority(&candidate("full", false), &history), 2);
        assert_eq!(evidence_priority(&candidate("brief", true), &history), 2);
        assert_eq!(independent_count(&[
            report("one", "hindustantimes-india", "ht-media", None),
            report("two", "livemint-economy", "ht-media", None),
        ]), 1);
    }

    #[test]
    fn editor_batch_prioritizes_independent_underrepresented_desks() {
        let candidates = vec![
            (true, json!({"id":"world1","section":"world"})),
            (true, json!({"id":"world2","section":"world"})),
            (false, json!({"id":"primary","section":"culture"})),
            (true, json!({"id":"culture1","section":"culture"})),
            (true, json!({"id":"sports1","section":"sports"})),
        ];
        let counts = HashMap::from([
            ("world".into(), 10),
            ("culture".into(), 0),
            ("sports".into(), 1),
        ]);
        let selected = balanced_editor_candidates(candidates, &counts, 3);
        assert_eq!(
            selected
                .iter()
                .map(|c| c["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["culture1", "sports1", "world1"]
        );
        let only_primary = vec![
            (true, json!({"id":"world-extra","section":"world"})),
            (false, json!({"id":"official-culture","section":"culture"})),
        ];
        let selected = balanced_editor_candidates(only_primary, &counts, 1);
        assert_eq!(selected[0]["id"], "official-culture");
    }

    #[test]
    fn front_page_preserves_one_hundred_stories_in_order() {
        let ids: Vec<_> = (0..100).map(|n| json!(format!("story-{n}"))).collect();
        let groups = edition_groups("lead", &ids);
        let groups = groups.as_array().unwrap();
        assert_eq!(groups.len(), 4);
        let restored: Vec<_> = groups
            .iter()
            .flat_map(|group| {
                let articles = group["articleIds"].as_array().unwrap();
                assert!(articles.len() <= 30);
                articles.iter().cloned()
            })
            .collect();
        assert_eq!(restored, ids);
    }

    #[test]
    fn priority_layout_keeps_the_lead_and_distributes_illustrated_stories() {
        let now = Utc::now();
        let items: Vec<_> = (0..100).map(|i| InventoryItem {
            article: json!({"id":format!("story-{i}"),"sectionSlugs":[SECS[i%SECS.len()]],
                "image":if i == 20 || i == 50 {json!({"url":"https://media.example.org/image.jpg"})} else {Value::Null}}),
            entry: None,
            assignment: None,
            evidence_at: now,
            priority: 100-i as i32,
        }).collect();
        let layout = fallback_layout(&items);
        check_layout(&layout, &items, false).unwrap();
        let front: Vec<_> = layout["frontpage"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["articleIds"].as_array().unwrap().iter())
            .collect();
        assert_eq!(front.len(), 100);
        assert_eq!(*front[0], json!("story-0"));
        assert_eq!(*front[1], json!("story-20"));
        assert_eq!(*front[5], json!("story-50"));
        assert_eq!(
            front
                .iter()
                .filter_map(|id| id.as_str())
                .collect::<HashSet<_>>()
                .len(),
            100
        );
    }

    #[test]
    fn independence_collapses_syndication_and_common_ownership() {
        let reports = vec![
            report("a", "one", "a", Some("wire")),
            report("b", "two", "b", Some("wire")),
            report("c", "three", "b", None),
            report("d", "four", "d", None),
        ];
        assert_eq!(independent_count(&reports), 2);
    }
    #[test]
    fn copying_and_paragraph_boundaries_are_checked() {
        let source = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen";
        assert!(copied(source, source));
        assert!(!copied("a short phrase", source));
        assert!(plain_paragraph(&json!("A paragraph.")).is_ok());
        assert!(plain_paragraph(&json!("A paragraph.\nAnother.")).is_err());
        assert!(plain_paragraph(&json!("<script>bad</script>")).is_err());
    }
    #[test]
    fn draft_requires_real_evidence_and_independent_sources() {
        let commission = json!({"sections":["world"],"kind":"news","reports":[
            {"id":"r1","sourceId":"s1"},{"id":"r2","sourceId":"s2"}]});
        let packs = vec![
            json!({"snapshotId":"ss1","reportId":"r1","images":[],"blocks":[{"id":"b1","text":"First source information."}]}),
            json!({"snapshotId":"ss2","reportId":"r2","images":[],"blocks":[{"id":"b2","text":"Second source information."}]}),
        ];
        let with_claims = |mut draft: Value| {
            let paragraphs = draft["paragraphs"].as_array().unwrap();
            let first = paragraphs[0]["evidence"].clone();
            let mut claims = vec![
                json!({"id":"h","target":"headline","text":"Headline","evidence":first}),
                json!({"id":"s","target":"summary","text":"Summary","evidence":first}),
            ];
            for (index, p) in paragraphs.iter().enumerate() {
                claims.push(
                    json!({"id":format!("p{index}"),"target":"paragraph","paragraph":index+1,
                    "text":p["text"],"evidence":p["evidence"]}),
                );
            }
            draft["claims"] = json!(claims);
            draft
        };
        let draft = with_claims(
            json!({"headline":"Headline","summary":"Summary","sections":["world"],"kind":"news",
            "paragraphs":[{"text":"First passage.","evidence":[{"snapshotId":"ss1","blockIds":["b1"]}]},
              {"text":"Second passage.","evidence":[{"snapshotId":"ss2","blockIds":["b2"]}]}],
            "heroImageId":null,"inlineImages":[]}),
        );
        let checked = check_draft(&draft, &commission, &packs).unwrap();
        assert_eq!(checked.source_order, vec!["ss1", "ss2"]);
        let mut offered = packs.clone();
        offered[0]["blocks"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"b3","text":"Additional information."}));
        let mut alternate = draft.clone();
        alternate["claims"][2]["target"] = json!(1);
        alternate["claims"][2]["paragraph"] = Value::Null;
        alternate["claims"][2]["evidence"][0]["blockIds"] = json!(["b1", "b3"]);
        alternate["claims"][3]["target"] = json!("2");
        alternate["claims"][3]["paragraph"] = Value::Null;
        assert!(check_draft(&alternate, &commission, &offered).is_err());
        let normalized = normalize_writer_draft(alternate.clone(), &offered);
        assert_eq!(
            normalized["paragraphs"][0]["evidence"][0]["blockIds"],
            json!(["b1", "b3"])
        );
        assert!(check_draft(&normalized, &commission, &offered).is_ok());
        alternate["claims"][2]["evidence"][0]["blockIds"] = json!(["b1", "unoffered"]);
        assert!(
            check_draft(
                &normalize_writer_draft(alternate.clone(), &offered),
                &commission,
                &offered
            )
            .is_err()
        );
        alternate["claims"][2]["evidence"][0]["blockIds"] = json!(["b1"]);
        alternate["claims"][2]["paragraph"] = json!(2);
        assert!(
            check_draft(
                &normalize_writer_draft(alternate, &offered),
                &commission,
                &offered
            )
            .is_err()
        );
        let mut claims_only = draft.clone();
        for paragraph in claims_only["paragraphs"].as_array_mut().unwrap() {
            paragraph.as_object_mut().unwrap().remove("evidence");
        }
        assert!(check_draft(
            &normalize_writer_draft(claims_only, &offered), &commission, &offered
        ).is_ok());
        let mut extra = draft.clone();
        extra["paragraphs"][0]["evidence"][0]["blockIds"] = json!(["b1", "b3"]);
        assert!(
            check_draft(
                &normalize_writer_draft(extra, &offered),
                &commission,
                &offered
            )
            .is_err()
        );
        let mut missing = draft.clone();
        missing["paragraphs"][0]["evidence"] = json!([]);
        assert!(
            check_draft(
                &normalize_writer_draft(missing, &offered),
                &commission,
                &offered
            )
            .is_ok()
        );
        let mut pair = draft.clone();
        pair["claims"][2]["evidence"] = json!([
            {"snapshotId":"ss2","blockIds":["b2"]},{"snapshotId":"ss1","blockIds":["b1"]}
        ]);
        let pair = normalize_writer_draft(pair, &offered);
        assert_eq!(pair["paragraphs"][0]["evidence"][0]["snapshotId"], "ss2");
        assert!(check_draft(&pair, &commission, &offered).is_ok());
        let mut reordered = draft.clone();
        reordered["paragraphs"][0]["evidence"] = json!([
            {"snapshotId":"ss2","blockIds":["b2"]},{"snapshotId":"ss1","blockIds":["b1"]}
        ]);
        let reordered = with_claims(reordered);
        let checked = check_draft(&reordered, &commission, &packs).unwrap();
        assert_eq!(checked.source_order, vec!["ss2", "ss1"]);
        assert_eq!(
            checked.paragraph_citations,
            vec![
                json!({"paragraph":1,"sourceIds":["r2","r1"]}),
                json!({"paragraph":2,"sourceIds":["r2"]}),
            ]
        );
        let mut photos = packs.clone();
        photos[0]["images"] = json!([{"id":"photo","eligible":true}]);
        let mut illustrated = reordered.clone();
        illustrated["heroImageId"] = json!("photo");
        illustrated["inlineImages"] = json!([
            {"afterParagraph":1,"candidateId":"photo"},
            {"afterParagraph":2,"candidateId":"unknown"},
        ]);
        let checked = check_draft(&illustrated, &commission, &photos).unwrap();
        assert_eq!(checked.hero.as_deref(), Some("photo"));
        assert!(checked.inline.is_empty());
        let mut bad = draft.clone();
        bad["claims"][0]["evidence"][0]["blockIds"] = json!(["unoffered"]);
        assert!(check_draft(&bad, &commission, &packs).is_err());
        bad = draft.clone();
        bad["claims"][0]["text"] = json!("Invented headline");
        assert!(check_draft(&bad, &commission, &packs).is_err());
        bad = draft.clone();
        bad["paragraphs"][1]["evidence"][0]["blockIds"] = json!(["unknown"]);
        assert!(check_draft(&bad, &commission, &packs).is_err());
        bad = draft;
        bad["paragraphs"][1]["evidence"] = json!([{"snapshotId":"ss1","blockIds":["b1"]}]);
        assert!(check_draft(&bad, &commission, &packs).is_err());
    }
    #[test]
    fn approval_requires_each_claim_and_attribution_for_single_source() {
        let draft =
            json!({"claims":[{"id":"c","evidence":[{"snapshotId":"ss1","blockIds":["b1"]}]}]});
        let sources = vec![json!({"snapshotId":"ss1","reportId":"r1"})];
        let commission = json!({"reports":[{"id":"r1","sourceId":"s1"}]});
        let review = json!({"decision":"approve","reasons":[],"claimDecisions":[
            {"claimId":"c","decision":"support","attributionVerified":true,"reason":"Attributed directly"}]});
        assert!(check_review_claims(&review, &draft, &sources, &commission).is_ok());
        let mut invalid = review.clone();
        invalid["claimDecisions"][0]["attributionVerified"] = json!(false);
        assert!(check_review_claims(&invalid, &draft, &sources, &commission).is_err());
        invalid = review;
        invalid["claimDecisions"] = json!([]);
        assert!(check_review_claims(&invalid, &draft, &sources, &commission).is_err());
    }
    #[test]
    fn layout_rejects_unknown_or_misclassified_ids() {
        let article = json!({"id":"a","sectionSlugs":["world"]});
        let items = vec![InventoryItem {
            article,
            entry: None,
            assignment: None,
            evidence_at: Utc::now(),
            priority: 1,
        }];
        let groups = fallback_layout(&items);
        assert!(check_layout(&groups, &items, false).is_err());
        assert!(check_layout(&groups, &items, true).is_ok());
        assert_eq!(groups["india"], json!([]));
        let mut no_lead = groups.clone();
        no_lead["frontpage"] = json!([]);
        assert!(check_layout(&no_lead, &items, true).is_err());
        let mut missing_key = groups.clone();
        missing_key.as_object_mut().unwrap().remove("india");
        assert!(check_layout(&missing_key, &items, true).is_err());
        let mut all = serde_json::Map::new();
        for section in SECTIONS {
            all.insert(section.into(), json!([{"id":section,"articleIds":["a"]}]));
        }
        assert!(check_layout(&Value::Object(all.clone()), &items, false).is_err());
        assert!(check_layout(&Value::Object(all), &items, true).is_err());
    }
}
