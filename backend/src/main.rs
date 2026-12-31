mod admin;
mod runtime_config;
mod cli;
mod contract;
mod discovery;
mod feeds;
mod legacy;
mod news;
mod newsroom;
mod publication;
mod reader;
mod retrieval;
mod source_body;
mod synthesis;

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
    ] {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                .bind(role)
                .fetch_one(&mut *tx)
                .await?;
        if !exists {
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
        ("012_administration.sql", include_str!("../migrations/012_administration.sql")),
    ] {
        let applied: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM schema_migrations WHERE name = $1)")
                .bind(name)
                .fetch_one(&mut *tx)
                .await?;
        if !applied {
            sqlx::raw_sql(sql).execute(&mut *tx).await?;
            sqlx::query("INSERT INTO schema_migrations VALUES ($1)")
                .bind(name)
                .execute(&mut *tx)
                .await?;
        }
    }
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
            "GRANT SELECT, INSERT, UPDATE ON news_live_progress TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT INSERT ON article_revisions, live_revisions TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT, INSERT, UPDATE ON feed_reports, news_clusters, news_cluster_reports, news_drafts, feed_health TO",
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
            "GRANT SELECT ON published_media_assets TO",
        ),
        (
            "PUBLISHER_ROLE",
            "red_letter_publisher",
            "GRANT SELECT ON published_media_assets TO",
        ),
        ("READER_ROLE", "red_letter_reader", "GRANT SELECT ON admin_settings, admin_feed_overrides TO"),
        ("PUBLISHER_ROLE", "red_letter_publisher", "GRANT SELECT ON admin_settings, admin_feed_overrides, admin_secrets TO"),
    ] {
        let role = env::var(key).unwrap_or_else(|_| default.into());
        let identifier = format!("\"{}\"", role.replace('"', "\"\""));
        sqlx::query(&format!("{grants} {identifier}"))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn serve(publisher: bool, address: &str) -> Result<()> {
    let pool = pool()?;
    runtime_config::initialize(&pool, publisher, true).await?;
    let contract = contract::Contract::new(publisher)?;
    let specification = contract.spec.clone();
    let router = if publisher {
        let token = env::var("PUBLISHER_TOKEN").context("PUBLISHER_TOKEN is required")?;
        if token.len() < 32 {
            bail!("Publisher requires a token of at least 32 characters");
        }
        publication::router(pool.clone(), token, contract)
    } else {
        reader::router(pool.clone())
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
    let pool = pool()?;
    runtime_config::initialize(&pool, false, true).await?;
    let app = reader::preview_router(pool).layer(middleware::map_response(
        |mut response: Response| async {
            response.headers_mut().insert(header::CACHE_CONTROL, "private, no-store".parse().unwrap());
            response.headers_mut().insert(header::HeaderName::from_static("x-robots-tag"), "noindex".parse().unwrap());
            response
        },
    ));
    // This read-only preview is never exposed on the published Reader API.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8082").await?;
    eprintln!("Serving staged edition preview on container loopback");
    axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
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
        Some("scheduler") => {
            let pool = pool()?;
            runtime_config::initialize(&pool, true, true).await?;
            publication::schedule(&pool, args.get(1).is_some_and(|arg| arg == "--once")).await
        }
        Some(
            "ingest" | "draft-news" | "publish-news" | "news-status" | "news-draft"
            | "approve-draft" | "news-worker",
        ) => { let pool = pool()?; runtime_config::initialize(&pool, true, true).await?; news::run(&pool, &args).await },
        Some(
            "newsroom-worker" | "newsroom-run" | "newsroom-status" | "newsroom-poll"
            | "newsroom-cluster" | "newsroom-editor" | "newsroom-writer" | "newsroom-stage",
        ) => { let pool = pool()?; runtime_config::initialize(&pool, true, true).await?; newsroom::run(&pool, &args).await },
        Some("admin-api") => admin::run(&pool()?).await,
        Some("import-legacy") => {
            let path = args.get(1).context("import-legacy <export.json>")?;
            legacy::run(&pool()?, path).await
        }
        Some("init-env") => cli::init_env(),
        Some("seed" | "stage" | "probe" | "smoke") => cli::run(&args).await,
        _ => bail!(
            "Usage: red-letter reader | publisher | preview-reader | migrate | scheduler [--once] | init-env | newsroom-worker | newsroom-run | newsroom-status | newsroom-poll | newsroom-cluster | newsroom-editor | newsroom-writer | newsroom-stage | ingest | draft-news | publish-news | news-status | news-draft <id> | approve-draft <id> | news-worker | import-legacy <export.json> | seed | stage <file> | probe <url>"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
