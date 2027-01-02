mod admin;
mod analytics;
mod cli;
mod contract;
mod coverage;
mod diagnostics;
mod discovery;
mod feeds;
mod model;
mod newsroom;
mod operations;
mod publication;
mod reader;
mod retrieval;
mod runtime_config;
mod secret_store;

use anyhow::{Context, Result, bail};
use axum::{
    Json,
    extract::DefaultBodyLimit,
    http::{StatusCode, header},
    middleware,
    response::{Html, IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Timelike, Utc};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection, PgPool, postgres::PgPoolOptions};
use std::{env, time::Duration};

const LOCK_ID: i64 = 20541001;

fn valid_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn environment_is_production(value: Option<&str>) -> bool {
    !matches!(value, Some("development" | "staging"))
}

pub(crate) fn is_production() -> bool {
    environment_is_production(env::var("RED_LETTER_ENVIRONMENT").ok().as_deref())
}
const SECTIONS: [&str; 8] = [
    "frontpage",
    "world",
    "india",
    "politics",
    "business",
    "tech",
    "sports",
    "culture",
];

#[derive(Debug)]
struct Problem(StatusCode, Value);

impl Problem {
    fn new(status: StatusCode, code: &str, message: &str) -> Self {
        Self(status, json!({"code": code, "message": message}))
    }

    fn invalid() -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "Request does not match the API schema.",
        )
    }

    fn missing() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "This resource does not exist.",
        )
    }

    fn conflict(message: &str) -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", message)
    }
}

impl From<sqlx::Error> for Problem {
    fn from(error: sqlx::Error) -> Self {
        eprintln!(
            "Database request failed ({})",
            error
                .as_database_error()
                .and_then(|e| e.code())
                .as_deref()
                .unwrap_or("connection or query error")
        );
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            "Publishing data is temporarily unavailable.",
        )
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let mut response = (self.0, Json(self.1)).into_response();
        if self.0 == StatusCode::SERVICE_UNAVAILABLE {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, "10".parse().unwrap());
        }
        if self.0 == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, "Bearer".parse().unwrap());
        }
        response
    }
}

type ApiResult<T = Json<Value>> = Result<T, Problem>;

fn utc(value: &Value) -> ApiResult<DateTime<Utc>> {
    value
        .as_str()
        .and_then(|s| s.parse::<DateTime<Utc>>().ok())
        .ok_or_else(Problem::invalid)
}

fn slot(now: DateTime<Utc>) -> DateTime<Utc> {
    now.date_naive()
        .and_hms_opt(if now.hour() < 12 { 0 } else { 12 }, 0, 0)
        .unwrap()
        .and_utc()
}

fn timestamp(time: DateTime<Utc>) -> String {
    let precision = if time.timestamp_subsec_micros() > 0 {
        chrono::SecondsFormat::Micros
    } else {
        chrono::SecondsFormat::Secs
    };
    time.to_rfc3339_opts(precision, true)
}

fn pool() -> Result<PgPool> {
    Ok(PgPoolOptions::new()
        .max_connections(8)
        .acquire_timeout(Duration::from_secs(3))
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx::query("SET statement_timeout = 5000")
                    .execute(connection)
                    .await?;
                Ok(())
            })
        })
        .connect_lazy(&env::var("DATABASE_URL").context("DATABASE_URL is required")?)?)
}

async fn bootstrap_local_roles() -> Result<()> {
    let Ok(url) = env::var("BOOTSTRAP_DATABASE_URL") else {
        return Ok(());
    };
    let mut admin = PgConnection::connect(&url).await?;
    let mut tx = admin.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK_ID)
        .execute(&mut *tx)
        .await?;
    sqlx::query("CREATE EXTENSION IF NOT EXISTS vector")
        .execute(&mut *tx)
        .await
        .context("Install pgvector in the Red Letter database")?;
    for (role, key) in [
        ("red_letter_owner", "DB_OWNER_PASSWORD"),
        ("red_letter_reader", "DB_READER_PASSWORD"),
        ("red_letter_publisher", "DB_PUBLISHER_PASSWORD"),
        ("red_letter_worker", "DB_WORKER_PASSWORD"),
        ("red_letter_scheduler", "DB_SCHEDULER_PASSWORD"),
        ("red_letter_admin", "DB_ADMIN_PASSWORD"),
    ] {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                .bind(role)
                .fetch_one(&mut *tx)
                .await?;
        if !exists {
            if matches!(
                role,
                "red_letter_worker" | "red_letter_scheduler" | "red_letter_admin"
            ) && env::var_os(key).is_none()
            {
                continue;
            }
            let secret =
                env::var(key).with_context(|| format!("{key} is required for local bootstrap"))?;
            let literal: String = sqlx::query_scalar("SELECT quote_literal($1::text)")
                .bind(secret)
                .fetch_one(&mut *tx)
                .await?;
            sqlx::query(&format!("CREATE ROLE {role} LOGIN PASSWORD {literal}"))
                .execute(&mut *tx)
                .await?;
        }
    }
    sqlx::raw_sql(
        "REVOKE CREATE ON SCHEMA public FROM PUBLIC;          GRANT USAGE, CREATE ON SCHEMA public TO red_letter_owner;          GRANT USAGE ON SCHEMA public TO red_letter_reader, red_letter_publisher;",
    )
    .execute(&mut *tx)
    .await?;
    for role in [
        "red_letter_worker",
        "red_letter_scheduler",
        "red_letter_admin",
    ] {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_roles WHERE rolname=$1)")
                .bind(role)
                .fetch_one(&mut *tx)
                .await?;
        if exists {
            sqlx::query(&format!("GRANT USAGE ON SCHEMA public TO {role}"))
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn migrate(pool: &PgPool) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK_ID)
        .execute(&mut *tx)
        .await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS schema_migrations (name text PRIMARY KEY)")
        .execute(&mut *tx)
        .await?;
    for (name, sql) in [
        (
            "001_publication.sql",
            include_str!("../migrations/001_publication.sql"),
        ),
        (
            "002_news_pipeline.sql",
            include_str!("../migrations/002_news_pipeline.sql"),
        ),
        (
            "003_feed_error_codes.sql",
            include_str!("../migrations/003_feed_error_codes.sql"),
        ),
        (
            "003_live_progress.sql",
            include_str!("../migrations/003_live_progress.sql"),
        ),
        (
            "004_feed_reuse_status.sql",
            include_str!("../migrations/004_feed_reuse_status.sql"),
        ),
        (
            "005_feed_polling.sql",
            include_str!("../migrations/005_feed_polling.sql"),
        ),
        (
            "006_semantic_discovery.sql",
            include_str!("../migrations/006_semantic_discovery.sql"),
        ),
        (
            "007_source_evidence.sql",
            include_str!("../migrations/007_source_evidence.sql"),
        ),
        (
            "008_newsroom.sql",
            include_str!("../migrations/008_newsroom.sql"),
        ),
        (
            "009_edition_bundle.sql",
            include_str!("../migrations/009_edition_bundle.sql"),
        ),
        (
            "010_managed_media_provenance.sql",
            include_str!("../migrations/010_managed_media_provenance.sql"),
        ),
        (
            "011_publication_assignment_version.sql",
            include_str!("../migrations/011_publication_assignment_version.sql"),
        ),
        (
            "012_administration.sql",
            include_str!("../migrations/012_administration.sql"),
        ),
        (
            "013_model_usage_index.sql",
            include_str!("../migrations/013_model_usage_index.sql"),
        ),
        (
            "014_article_citations.sql",
            include_str!("../migrations/014_article_citations.sql"),
        ),
        (
            "030_source_authorization.sql",
            include_str!("../migrations/030_source_authorization.sql"),
        ),
        (
            "031_credential_bindings.sql",
            include_str!("../migrations/031_credential_bindings.sql"),
        ),
        (
            "032_pipeline_analytics.sql",
            include_str!("../migrations/032_pipeline_analytics.sql"),
        ),
        (
            "033_secret_store.sql",
            include_str!("../migrations/033_secret_store.sql"),
        ),
        (
            "034_ingestion_history.sql",
            include_str!("../migrations/034_ingestion_history.sql"),
        ),
        (
            "035_admin_operations.sql",
            include_str!("../migrations/035_admin_operations.sql"),
        ),
        (
            "036_newsroom_recovery.sql",
            include_str!("../migrations/036_newsroom_recovery.sql"),
        ),
        (
            "037_diagnostic_indexes.sql",
            include_str!("../migrations/037_diagnostic_indexes.sql"),
        ),
        (
            "038_feed_error_classifications.sql",
            include_str!("../migrations/038_feed_error_classifications.sql"),
        ),
    ] {
        let applied: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM schema_migrations WHERE name = $1)")
                .bind(name)
                .fetch_one(&mut *tx)
                .await?;
        if !applied {
            sqlx::raw_sql(sql).execute(&mut *tx).await?;
            if name == "030_source_authorization.sql" {
                retrieval::backfill_authorizations(&mut tx).await?;
            }
            sqlx::query("INSERT INTO schema_migrations VALUES ($1)")
                .bind(name)
                .execute(&mut *tx)
                .await?;
        }
    }
    let worker_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM pg_roles WHERE rolname='red_letter_worker')",
    )
    .fetch_one(&mut *tx)
    .await?;
    for (key, default, grants) in [
        (
            "READER_ROLE",
            "red_letter_reader",
            "GRANT SELECT ON articles, editions, live_events, briefing, article_aliases TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON articles, editions, live_events, briefing, article_aliases, staged_editions TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT INSERT ON article_revisions, live_revisions TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON feed_reports, feed_health TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT ON news_drafts TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON feed_sightings, feed_report_revisions, report_embeddings, discovery_clusters, discovery_cluster_reports, discovery_cluster_snapshots, discovery_snapshot_reports TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON source_snapshots, source_snapshot_images, media_assets, source_retrieval_observations, retrieval_host_limits TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT USAGE, SELECT ON SEQUENCE source_retrieval_observations_id_seq TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON newsroom_assignments, newsroom_assignment_versions, newsroom_assignment_sources, newsroom_jobs, newsroom_events, newsroom_drafts, newsroom_reviews, newsroom_edition_plans, newsroom_model_calls, newsroom_dependencies TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT USAGE, SELECT ON SEQUENCE newsroom_events_id_seq, newsroom_model_calls_id_seq TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT ON article_revision_evidence TO",
        ),
        (
            "READER_ROLE",
            "red_letter_reader",
            "GRANT SELECT ON published_media_assets, published_article_citations TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT ON published_media_assets, published_article_citations, reviewed_draft_citations TO",
        ),
        (
            "READER_ROLE",
            "red_letter_reader",
            "GRANT SELECT ON admin_settings, admin_feed_overrides TO",
        ),
        (
            "READER_ROLE",
            "red_letter_reader",
            "GRANT SELECT (article_id,revision,snapshot_ids,image_candidate_ids) ON article_revision_evidence TO",
        ),
        (
            "READER_ROLE",
            "red_letter_reader",
            "GRANT SELECT (id,source_id,canonical_url,policy_version,text_authorization_version,body_model_allowed,article_evidence_allowed,completeness,images_discovered) ON source_snapshots TO",
        ),
        (
            "READER_ROLE",
            "red_letter_reader",
            "GRANT SELECT (id,snapshot_id,asset_id,alt,caption,credit,original_url,rights,provenance,storage_allowed,publication_allowed) ON source_snapshot_images TO",
        ),
        (
            "READER_ROLE",
            "red_letter_reader",
            "GRANT SELECT (id,revoked_at) ON media_assets TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT ON admin_settings, admin_feed_overrides TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT INSERT, SELECT ON ops_model_deferrals TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON ops_stage_runs, ops_pipeline_events, ops_feed_poll_attempts TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON feed_poll_jobs, feed_poll_attempts, discovery_work_leases, discovery_membership_checks TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT DELETE ON discovery_work_leases TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT ON feed_report_observations, discovery_membership_events TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT USAGE, SELECT ON SEQUENCE discovery_membership_events_id_seq TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT ON credential_active, credential_versions TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON ops_admin_operations TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON newsroom_job_attempts TO",
        ),
    ] {
        let role = env::var(key).unwrap_or_else(|_| default.into());
        let identifier = format!("\"{}\"", role.replace('"', "\"\""));
        sqlx::query(&format!("{grants} {identifier}"))
            .execute(&mut *tx)
            .await?;
        // The newsroom needs the existing publisher's data grants during the
        // compatibility window, except access to legacy plaintext credentials.
        if key == "PUBLISHER_ROLE" && !grants.contains("admin_secrets") && worker_exists {
            sqlx::query(&format!("{grants} red_letter_worker"))
                .execute(&mut *tx)
                .await?;
        }
    }
    let publisher = env::var("PUBLISHER_ROLE").unwrap_or_else(|_| "red_letter_publisher".into());
    let publisher = format!("\"{}\"", publisher.replace('"', "\"\""));
    let legacy_grant = if secret_store::configured() {
        format!("REVOKE ALL ON admin_secrets FROM {publisher}")
    } else {
        format!("GRANT SELECT ON admin_secrets TO {publisher}")
    };
    sqlx::query(&legacy_grant).execute(&mut *tx).await?;
    for (role, grants) in [
        (
            "red_letter_scheduler",
            &[
                "GRANT SELECT, INSERT, UPDATE ON articles, editions, live_events, briefing, article_aliases, staged_editions TO",
                "GRANT INSERT ON article_revisions, live_revisions, article_revision_evidence TO",
                "GRANT SELECT ON article_revision_evidence, source_snapshots, source_snapshot_images, media_assets, news_drafts TO",
                "GRANT UPDATE (id) ON source_snapshots, source_snapshot_images, media_assets, newsroom_drafts, newsroom_reviews TO",
                "GRANT SELECT, UPDATE ON newsroom_assignments, newsroom_assignment_versions, newsroom_edition_plans TO",
                "GRANT SELECT ON newsroom_assignment_sources, newsroom_jobs, newsroom_drafts, newsroom_reviews, newsroom_dependencies TO",
                "GRANT SELECT, INSERT ON newsroom_events TO",
                "GRANT USAGE, SELECT ON SEQUENCE newsroom_events_id_seq TO",
                "GRANT SELECT ON admin_settings, admin_feed_overrides, published_media_assets, published_article_citations, reviewed_draft_citations TO",
            ][..],
        ),
        (
            "red_letter_admin",
            &[
                "GRANT SELECT ON feed_reports, feed_health, feed_sightings, feed_report_revisions, discovery_clusters, discovery_cluster_snapshots, discovery_cluster_reports, discovery_snapshot_reports, report_embeddings, source_snapshots, source_retrieval_observations, source_snapshot_images, media_assets, newsroom_assignments, newsroom_assignment_versions, newsroom_assignment_sources, newsroom_jobs, newsroom_drafts, newsroom_reviews, newsroom_events, newsroom_dependencies, newsroom_model_calls, newsroom_edition_plans, staged_editions, editions, articles, article_revisions, article_revision_evidence, article_aliases, live_events, briefing, admin_audit, schema_migrations, ops_stage_runs, ops_pipeline_events, ops_feed_poll_attempts, ops_admin_operations, feed_poll_jobs, feed_poll_attempts, feed_report_observations, discovery_membership_events, discovery_membership_checks TO",
                "GRANT SELECT (expires_at) ON discovery_work_leases TO",
                "GRANT SELECT, INSERT, UPDATE, DELETE ON admin_settings, admin_feed_overrides TO",
                "GRANT SELECT, INSERT, UPDATE ON admin_access_tokens, credential_active, credential_versions TO",
                "GRANT SELECT ON newsroom_job_attempts, ops_model_deferrals TO",
                "GRANT INSERT ON admin_audit, ops_admin_operations TO",
                "GRANT USAGE, SELECT ON SEQUENCE admin_audit_id_seq TO",
                "GRANT SELECT, UPDATE ON feed_health, feed_poll_jobs, newsroom_jobs, newsroom_assignment_versions TO",
            ][..],
        ),
    ] {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_roles WHERE rolname=$1)")
                .bind(role)
                .fetch_one(&mut *tx)
                .await?;
        if exists {
            for grant in grants {
                sqlx::query(&format!("{grant} {role}"))
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn serve(publisher: bool, address: &str) -> Result<()> {
    let pool = pool()?;
    runtime_config::initialize(&pool, false).await?;
    let (router, specification) = if publisher {
        let contract = contract::Contract::publisher()?;
        let token = env::var("PUBLISHER_TOKEN").context("PUBLISHER_TOKEN is required")?;
        if token.len() < 32 {
            bail!("Publisher requires a token of at least 32 characters");
        }
        (publication::router(pool.clone(), token, contract), contract.spec.clone())
    } else {
        (reader::router(pool.clone()), contract::Contract::reader_spec()?)
    };
    let app = router
        .route("/health", get(|| async { Json(json!({"status": "ok"})) }))
        .route(
            "/ready",
            get(move || async move {
                sqlx::query("SELECT id FROM editions LIMIT 1")
                    .execute(&pool)
                    .await?;
                Ok::<_, Problem>(Json(json!({"status": "ready"})))
            }),
        )
        .route(
            "/openapi.json",
            get(move || async move { Json(specification) }),
        )
        .route(
            "/docs",
            get(|| async { Html(include_str!("../contracts/docs.html")) }),
        )
        .fallback(|| async { Problem::missing() })
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .layer(middleware::map_response(|mut response: Response| async {
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
            response
        }));
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!(
        "Serving {} at {address}",
        if publisher { "publisher" } else { "reader" }
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("install termination signal handler");
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = terminate.recv() => {} }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

async fn serve_preview() -> Result<()> {
    if is_production() {
        bail!("Preview access is disabled in production");
    }
    let pool = pool()?;
    runtime_config::initialize(&pool, false).await?;
    let app = reader::preview_router(pool).layer(middleware::map_response(
        |mut response: Response| async {
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, "private, no-store".parse().unwrap());
            response.headers_mut().insert(
                header::HeaderName::from_static("x-robots-tag"),
                "noindex".parse().unwrap(),
            );
            response
        },
    ));
    // This read-only preview is never exposed on the published Reader API.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8082").await?;
    eprintln!("Serving staged edition preview on container loopback");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    if is_production()
        && matches!(
            args.first().map(String::as_str),
            Some("seed" | "stage" | "smoke")
        )
    {
        bail!("Fixture and direct staging commands are disabled in production");
    }
    match args.first().map(String::as_str) {
        Some("reader") => {
            serve(
                false,
                args.get(1).map(String::as_str).unwrap_or("0.0.0.0:8080"),
            )
            .await
        }
        Some("publisher") => {
            serve(
                true,
                args.get(1).map(String::as_str).unwrap_or("0.0.0.0:8081"),
            )
            .await
        }
        Some("preview-reader") => serve_preview().await,
        Some("migrate") => {
            bootstrap_local_roles().await?;
            migrate(&pool()?).await
        }
        Some("secret-store-migrate") => {
            println!("{}", secret_store::migrate(&pool()?).await?);
            Ok(())
        }
        Some("scheduler") => {
            let pool = pool()?;
            runtime_config::initialize(&pool, false).await?;
            publication::schedule(&pool, args.get(1).is_some_and(|arg| arg == "--once")).await
        }
        Some(
            "newsroom-worker" | "newsroom-run" | "newsroom-status" | "newsroom-poll"
            | "newsroom-cluster" | "newsroom-editor" | "newsroom-writer" | "newsroom-stage",
        ) => {
            let pool = pool()?;
            runtime_config::initialize(&pool, true).await?;
            newsroom::run(&pool, &args).await
        }
        Some("admin-api") => admin::run(&pool()?).await,
        Some("analytics-status") => {
            let hours = args
                .get(1)
                .map(|value| value.parse::<i64>())
                .transpose()?
                .unwrap_or(24);
            println!("{}", analytics::status(&pool()?, hours).await?);
            Ok(())
        }
        Some("analytics-trace") => {
            let id = args.get(1).context("analytics-trace <run-id>")?;
            println!("{}", analytics::trace(&pool()?, id).await?);
            Ok(())
        }
        Some("init-env") => cli::init_env(),
        Some("seed" | "stage" | "probe" | "smoke") => cli::run(&args).await,
        _ => bail!(
            "Usage: red-letter reader | publisher | preview-reader | migrate | scheduler [--once] | init-env | newsroom-worker | newsroom-run | newsroom-status | newsroom-poll | newsroom-cluster | newsroom-editor | newsroom-writer | newsroom-stage | seed | stage <file> | probe <url>"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_identifiers_require_the_canonical_shape() {
        assert!(valid_uuid("01234567-89AB-cdef-0123-456789abcdef"));
        assert!(!valid_uuid("0123456789abcdef0123456789abcdef"));
        assert!(!valid_uuid("01234567-89AB-cdef-0123-456789abcdeg"));
    }

    #[test]
    fn production_is_the_default_for_unknown_environments() {
        assert!(environment_is_production(None));
        assert!(environment_is_production(Some("production")));
        assert!(environment_is_production(Some("prod")));
        assert!(!environment_is_production(Some("development")));
        assert!(!environment_is_production(Some("staging")));
    }

    #[test]
    fn editions_roll_over_at_utc_boundaries() {
        for (given, expected) in [
            ("2026-12-06T00:00:00Z", "2026-12-06T00:00:00Z"),
            ("2026-12-06T11:59:59Z", "2026-12-06T00:00:00Z"),
            ("2026-12-06T12:00:00Z", "2026-12-06T12:00:00Z"),
            ("2026-12-06T23:59:59Z", "2026-12-06T12:00:00Z"),
        ] {
            assert_eq!(timestamp(slot(given.parse().unwrap())), expected);
        }
    }
}
