//! Durable, bounded operational facts. Source text and credentials do not belong here.
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use std::future::Future;

// Record meaningful work and failures, leaving idle loops out of the ledger.
// Only explicitly named numeric counters are accepted from domain results.
pub async fn track<F>(pool: &PgPool, stage: &str, work: F) -> Result<Value>
where
    F: Future<Output = Result<Value>>,
{
    let started = Utc::now();
    let result = work.await;
    let mut counters = serde_json::Map::new();
    if let Ok(value) = &result {
        for key in [
            "commissioned",
            "rejected",
            "jobs",
            "embeddingsCreated",
            "reportsClustered",
            "snapshotsCreated",
            "newArticles",
        ] {
            if let Some(count) = value[key].as_u64() {
                counters.insert(key.into(), json!(count));
            }
        }
    }
    let idle = result.as_ref().is_ok_and(|value| {
        matches!(
            value["state"].as_str(),
            Some(
                "paused"
                    | "no_candidates"
                    | "target_reached"
                    | "cluster_running"
                    | "shadow"
                    | "published"
                    | "staged"
            )
        ) || (!counters.is_empty() && counters.values().all(|v| v.as_u64() == Some(0)))
            || (stage == "edition"
                && value.get("current").is_some()
                && ["current", "next"].iter().all(|key| {
                    let item = &value[*key];
                    matches!(item["state"].as_str(), Some("held" | "published"))
                        || item["replayed"] == true
                }))
    });
    if !idle {
        let deferred = result.as_ref().err().and_then(|error| error.downcast_ref::<crate::model::Deferred>());
        let outcome = if result.is_ok() {
            "succeeded"
        } else if deferred.is_some() {
            "deferred"
        } else {
            "failed"
        };
        let reason = deferred.map(|value| value.code()).or_else(|| result.is_err().then_some("stage_failed"));
        let recorded: Result<()> = async {
            let mut tx = pool.begin().await?;
            let id: String = sqlx::query_scalar(
                "INSERT INTO ops_stage_runs(stage,trigger,started_at,finished_at,outcome,reason_code,counters,release_id)
                 VALUES($1,'scheduled',$2,clock_timestamp(),$3,$4,$5,$6) RETURNING id::text")
                .bind(stage).bind(started).bind(outcome).bind(reason).bind(Value::Object(counters)).bind(release_id())
                .fetch_one(&mut *tx).await?;
            sqlx::query("INSERT INTO ops_pipeline_events(run_id,transition) VALUES($1::uuid,'started'),($1::uuid,'finished')")
                .bind(id).execute(&mut *tx).await?;
            tx.commit().await?;
            Ok(())
        }.await;
        if recorded.is_err() {
            eprintln!("Stage analytics recording failed");
        }
    }
    result
}

fn release_id() -> Option<String> {
    std::env::var("RED_LETTER_RELEASE_SHA").ok()
        .or_else(|| std::env::var("RED_LETTER_RELEASE_IMAGE").ok()
            .and_then(|image| image.strip_prefix("red-letter:").map(str::to_owned)))
        .filter(|value| value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

pub async fn start(pool: &PgPool, stage: &str, trigger: &str) -> Result<String> {
    let mut tx = pool.begin().await?;
    let id: String = sqlx::query_scalar(
        "INSERT INTO ops_stage_runs(stage,trigger,release_id) VALUES($1,$2,$3) RETURNING id::text",
    )
    .bind(stage)
    .bind(trigger)
    .bind(release_id())
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO ops_pipeline_events(run_id,transition) VALUES($1::uuid,'started')")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn finish(
    pool: &PgPool,
    id: &str,
    outcome: &str,
    reason: Option<&str>,
    counters: Value,
) -> Result<()> {
    ensure!(
        counters.is_object() && counters.to_string().len() <= 4096,
        "Invalid analytics counters"
    );
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE ops_stage_runs SET finished_at=clock_timestamp(),outcome=$2,reason_code=$3,counters=$4
         WHERE id=$1::uuid AND outcome='running'",
    )
    .bind(id)
    .bind(outcome)
    .bind(reason)
    .bind(counters)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 1 {
        sqlx::query(
            "INSERT INTO ops_pipeline_events(run_id,transition) VALUES($1::uuid,'finished')",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub struct PollObservation<'a> {
    pub run_id: &'a str,
    pub source_id: &'a str,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub outcome: &'a str,
    pub reason: Option<&'a str>,
    pub fetched_count: Option<i32>,
    pub inserted_count: i32,
    pub next_poll_at: DateTime<Utc>,
}

pub async fn record_poll(db: &mut PgConnection, item: PollObservation<'_>) -> Result<()> {
    sqlx::query(
        "INSERT INTO ops_feed_poll_attempts(run_id,source_id,scheduled_at,started_at,finished_at,
             outcome,reason_code,fetched_count,inserted_count,next_poll_at)
         VALUES($1::uuid,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
    )
    .bind(item.run_id)
    .bind(item.source_id)
    .bind(item.scheduled_at)
    .bind(item.started_at)
    .bind(item.finished_at)
    .bind(item.outcome)
    .bind(item.reason)
    .bind(item.fetched_count)
    .bind(item.inserted_count)
    .bind(item.next_poll_at)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn status(pool: &PgPool, hours: i64) -> Result<Value> {
    ensure!(
        (1..=720).contains(&hours),
        "Analytics window must be between 1 and 720 hours"
    );
    let stages: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(s) ORDER BY s.stage,s.outcome),'[]'::jsonb) FROM (
           SELECT stage,outcome,count(*) AS runs,max(started_at) AS last_started_at,
             max(finished_at) AS last_finished_at,
             percentile_cont(0.95) WITHIN GROUP (ORDER BY extract(epoch FROM finished_at-started_at)*1000)
               FILTER (WHERE finished_at IS NOT NULL) AS p95_ms
           FROM ops_stage_runs WHERE started_at >= now()-make_interval(hours=>$1::int)
           GROUP BY stage,outcome) s",
    )
    .bind(hours)
    .fetch_one(pool)
    .await?;
    let feeds: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(s) ORDER BY s.outcome),'[]'::jsonb) FROM (
           SELECT outcome,count(*) AS attempts,count(DISTINCT source_id) AS sources,
             sum(fetched_count) AS fetched,sum(inserted_count) AS inserted,max(finished_at) AS last_finished_at
           FROM ops_feed_poll_attempts WHERE started_at >= now()-make_interval(hours=>$1::int)
           GROUP BY outcome) s",
    )
    .bind(hours)
    .fetch_one(pool)
    .await?;
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ops_stage_runs WHERE outcome='running' AND started_at < now()-interval '1 hour'",
    )
    .fetch_one(pool)
    .await?;
    let models: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(m) ORDER BY m.role,m.lifecycle),'[]'::jsonb) FROM (
           SELECT role,lifecycle,count(*) AS calls,sum(input_tokens) AS input_tokens,
             sum(output_tokens) AS output_tokens,sum(reasoning_tokens) AS reasoning_tokens,
             percentile_cont(0.95) WITHIN GROUP (ORDER BY elapsed_ms) AS p95_ms
           FROM newsroom_model_calls WHERE created_at >= now()-make_interval(hours=>$1::int)
           GROUP BY role,lifecycle) m",
    )
    .bind(hours)
    .fetch_one(pool)
    .await?;
    let jobs: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(j) ORDER BY j.outcome),'[]'::jsonb) FROM (
           SELECT outcome,count(*) AS attempts,
             percentile_cont(0.95) WITHIN GROUP (ORDER BY extract(epoch FROM finished_at-started_at)*1000)
               FILTER (WHERE finished_at IS NOT NULL) AS p95_ms
           FROM newsroom_job_attempts WHERE started_at >= now()-make_interval(hours=>$1::int)
           GROUP BY outcome) j"
    ).bind(hours).fetch_one(pool).await?;
    let reviews: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(r) ORDER BY r.decision),'[]'::jsonb) FROM (
           SELECT decision,count(*) AS reviews FROM newsroom_reviews
           WHERE created_at >= now()-make_interval(hours=>$1::int) GROUP BY decision) r",
    )
    .bind(hours)
    .fetch_one(pool)
    .await?;
    let editions: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(e) ORDER BY e.state),'[]'::jsonb) FROM (
           SELECT state,count(*) AS plans FROM newsroom_edition_plans
           WHERE updated_at >= now()-make_interval(hours=>$1::int) GROUP BY state) e",
    )
    .bind(hours)
    .fetch_one(pool)
    .await?;
    Ok(
        json!({"schemaVersion":1,"windowHours":hours,"stages":stages,"feedOutcomes":feeds,
        "models":models,"jobAttempts":jobs,"reviews":reviews,"editionPlans":editions,"runsOpenOverOneHour":open}),
    )
}

pub async fn trace(pool: &PgPool, id: &str) -> Result<Value> {
    ensure!(
        id.len() == 36
            && id
                .bytes()
                .enumerate()
                .all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }),
        "Invalid run identifier"
    );
    let value: Option<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('run',to_jsonb(r),'events',
           COALESCE((SELECT jsonb_agg(to_jsonb(e) ORDER BY occurred_at) FROM ops_pipeline_events e WHERE e.run_id=r.id),'[]'::jsonb),
           'feedAttempts',COALESCE((SELECT jsonb_agg(to_jsonb(f) ORDER BY source_id)
              FROM ops_feed_poll_attempts f WHERE f.run_id=r.id),'[]'::jsonb))
         FROM ops_stage_runs r WHERE r.id=$1::uuid",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    value.context("Run not found")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_invalid_windows_and_identifiers_before_querying() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgresql://example:example@127.0.0.1/example")
            .unwrap();
        assert!(status(&pool, 0).await.is_err());
        assert!(status(&pool, 721).await.is_err());
        assert!(trace(&pool, "invalid").await.is_err());
    }
}
