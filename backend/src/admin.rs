//! SSH administration protocol. All requests and responses use JSON on stdin/stdout.
//! The host launcher supplies the database connection and authenticated SSH identity.
use crate::{discovery, feeds, model, newsroom, retrieval, runtime_config};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use std::{
    collections::BTreeMap,
    env,
    io::{self, Read},
};

const LOCK: i64 = 20541030;
const MAX_INPUT: u64 = 1024 * 1024;
const TABLES: &[(&str, &str)] = &[
    ("feed_reports", "discovered_at DESC,id"),
    ("feed_health", "source_id"),
    ("feed_sightings", "first_seen_at DESC,source_id,report_id"),
    (
        "feed_report_revisions",
        "observed_at DESC,report_id,source_id,metadata_hash",
    ),
    ("discovery_clusters", "last_activity_at DESC,id"),
    ("discovery_cluster_snapshots", "created_at DESC,id"),
    ("discovery_cluster_reports", "joined_at DESC,report_id"),
    ("discovery_snapshot_reports", "snapshot_id,position"),
    ("source_snapshots", "fetched_at DESC,id"),
    ("source_retrieval_observations", "id DESC"),
    ("source_snapshot_images", "snapshot_id,position"),
    ("media_assets", "created_at DESC,id"),
    ("newsroom_assignments", "created_at DESC,id"),
    (
        "newsroom_assignment_versions",
        "updated_at DESC,assignment_id,version",
    ),
    (
        "newsroom_assignment_sources",
        "assignment_id,version,position",
    ),
    ("newsroom_jobs", "updated_at DESC,key"),
    ("newsroom_drafts", "created_at DESC,id"),
    ("newsroom_reviews", "created_at DESC,id"),
    ("newsroom_events", "id DESC"),
    ("newsroom_dependencies", "draft_id,snapshot_id"),
    ("newsroom_model_calls", "id DESC"),
    ("newsroom_edition_plans", "slot DESC"),
    ("staged_editions", "scheduled_at DESC"),
    ("editions", "scheduled_at DESC"),
    ("articles", "id"),
    ("article_revisions", "article_id,revision DESC"),
    ("article_revision_evidence", "article_id,revision DESC"),
    ("live_events", "id"),
    ("briefing", "id"),
    ("admin_audit", "id DESC"),
    ("report_embeddings", "created_at DESC,input_hash,model"),
    ("article_aliases", "alias"),
    ("schema_migrations", "name"),
];
const ROLES: &[&str] = &[
    "EMBEDDING",
    "SYNTHESIS",
    "EDITOR",
    "WRITER",
    "VALIDATOR",
    "EDITION",
];

fn required<'a>(request: &'a Value, field: &str) -> Result<&'a str> {
    request[field]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .with_context(|| format!("Missing {field}"))
}
fn digest(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}
fn random_secret() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("Could not generate access token"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
#[derive(PartialEq, PartialOrd)]
enum Role {
    Viewer,
    Editor,
    Administrator,
}
struct Identity {
    label: String,
    role: Role,
    ssh_owner: bool,
}
impl Identity {
    fn allow(&self, role: Role) -> Result<()> {
        ensure!(self.role >= role, "Access denied for this role");
        Ok(())
    }
}
async fn authenticate(pool: &PgPool, request: &Value) -> Result<Identity> {
    if let Some(token) = request["token"].as_str().filter(|s| !s.is_empty()) {
        let (role, id, label): (String,String,String) = sqlx::query_as(
            "SELECT role,id,label FROM admin_access_tokens WHERE digest=$1 AND revoked_at IS NULL AND expires_at>now()")
            .bind(digest(token)).fetch_optional(pool).await?.context("Token invalid, expired or revoked")?;
        let role = match role.as_str() {
            "viewer" => Role::Viewer,
            "editor" => Role::Editor,
            "administrator" => Role::Administrator,
            _ => bail!("Invalid role"),
        };
        return Ok(Identity {
            label: format!("token:{id}:{label}"),
            role,
            ssh_owner: false,
        });
    }
    ensure!(
        env::var("RED_LETTER_ADMIN_REQUIRE_TOKEN").as_deref() != Ok("1"),
        "Access token required"
    );
    let label = env::var("RED_LETTER_ADMIN_ACTOR")
        .context("Launch through the authenticated SSH admin command")?;
    Ok(Identity {
        label: format!("ssh:{label}"),
        role: Role::Administrator,
        ssh_owner: true,
    })
}
async fn audit(
    db: &mut PgConnection,
    who: &Identity,
    action: &str,
    target: &str,
    before: Value,
    after: Value,
) -> Result<()> {
    sqlx::query("INSERT INTO admin_audit(actor,action,target,before_value,after_value) VALUES($1,$2,$3,$4,$5)")
        .bind(&who.label).bind(action).bind(target).bind(before).bind(after).execute(db).await?;
    Ok(())
}

fn definitions() -> Vec<Value> {
    let mut items = Vec::new();
    for (key, group, default, min, max, description) in [
        (
            "EDITOR_TARGET",
            "Editor",
            100,
            1,
            1000,
            "Target commissions per edition",
        ),
        (
            "ARTICLE_TARGET",
            "Editor",
            100,
            1,
            1000,
            "Fallback commissioning target",
        ),
        (
            "URGENT_TARGET",
            "Editor",
            5,
            0,
            100,
            "Urgent assignments per slot",
        ),
        (
            "EDITOR_BATCH",
            "Editor",
            40,
            1,
            100,
            "Candidates per editor call",
        ),
        (
            "EDITOR_INTERVAL_SECONDS",
            "Automation",
            60,
            15,
            900,
            "Seconds between editor passes",
        ),
        (
            "DISCOVERY_HOURS",
            "Discovery",
            72,
            12,
            168,
            "Window of recent clusters in hours",
        ),
        (
            "CLUSTER_INTERVAL_SECONDS",
            "Automation",
            1200,
            60,
            3600,
            "Clustering cadence in seconds",
        ),
        (
            "POLL_SCAN_SECONDS",
            "Automation",
            30,
            15,
            300,
            "Scan for feeds that are due",
        ),
        (
            "WRITER_INTERVAL_SECONDS",
            "Automation",
            5,
            5,
            300,
            "Delay between writer batches",
        ),
        (
            "STAGE_INTERVAL_SECONDS",
            "Automation",
            60,
            15,
            900,
            "Delay between edition planning passes",
        ),
        (
            "REVALIDATE_HOURS",
            "Reviewer",
            24,
            1,
            168,
            "Revalidation interval in hours",
        ),
        (
            "WRITER_DRAFTS",
            "Reviewer",
            3,
            1,
            10,
            "Maximum drafts per assignment",
        ),
        (
            "WRITER_CONCURRENCY",
            "Writer",
            4,
            1,
            12,
            "Parallel writer jobs",
        ),
        (
            "WRITER_BATCH",
            "Writer",
            1000,
            1,
            10000,
            "Maximum jobs per writer pass",
        ),
        (
            "MODEL_SOURCE_CHARS",
            "Writer",
            300000,
            30000,
            1000000,
            "Maximum source characters in model context",
        ),
        (
            "MODEL_DAILY_CALLS",
            "Models",
            10000,
            1,
            1000000,
            "Daily editorial model call limit; embeddings are separate",
        ),
        (
            "GEMINI_DAILY_CALLS",
            "Models",
            480,
            1,
            480,
            "Daily Gemini writer and reviewer calls, below the free-tier allowance",
        ),
        (
            "MODEL_TIMEOUT_SECONDS",
            "Models",
            90,
            5,
            300,
            "Model response timeout in seconds",
        ),
    ] {
        items.push(json!({"key":format!("RED_LETTER_{key}"),"group":group,"type":"integer","default":default,"min":min,"max":max,"description":description}));
    }
    for (key, group, default, options, description) in [
        ("MODEL_PROFILE", "Models", "custom", vec!["custom", model::FREE_PROFILE, model::GEMINI_PROFILE], "Provider profile for editorial roles"),
        (
            "NEWSROOM_MODE",
            "Publication",
            "shadow",
            vec!["shadow", "publish"],
            "Shadow reviews without publishing; publish enables verified editions",
        ),
        (
            "LAYOUT_STRATEGY",
            "Editions",
            "model",
            vec!["model", "priority"],
            "Choose editorial model or deterministic priority layout",
        ),
    ] {
        items.push(json!({"key":format!("RED_LETTER_{key}"),"group":group,"type":"choice","default":default,"options":options,"description":description}));
    }
    items.push(json!({"key":"RED_LETTER_CLUSTER_SIMILARITY","group":"Discovery","type":"number","default":0.84,"min":0.70,"max":0.99,"description":"Minimum semantic similarity for clustering"}));
    items.push(json!({"key":"RED_LETTER_FEED_FIXED_INTERVAL","group":"Discovery","type":"boolean","default":false,"description":"Use the configured interval for successful RSS requests"}));
    items.push(json!({"key":"RED_LETTER_REQUIRE_FULL_ARTICLE_EVIDENCE","group":"Writer","type":"boolean","default":false,"description":"Require at least one full-page or publisher API source in every newsroom article"}));
    items.push(json!({"key":"RED_LETTER_POLL_PAUSED","group":"Automation","type":"boolean","default":false,"description":"Pause automatic RSS polling"}));
    items.push(json!({"key":"RED_LETTER_MODEL_PAUSED","group":"Automation","type":"boolean","default":false,"description":"Pause editorial and remote embedding model calls"}));
    items.push(json!({"key":"RED_LETTER_EDITOR_REVIEW_REVISION","group":"Editor","type":"text","default":"initial","description":"Change to trigger reconsideration under a new editorial revision"}));
    items.push(json!({"key":model::OPENROUTER_KEY,"group":"Models","type":"secret","default":null,"description":"OpenRouter API key for the free Nemotron profile (masked)"}));
    items.push(json!({"key":model::GEMINI_KEY,"group":"Models","type":"secret","default":null,"description":"Gemini API key for the free writer and reviewer profile (masked)"}));
    items.push(json!({"key":"RED_LETTER_EMBEDDING_PAUSED","group":"Automation","type":"boolean","default":false,"description":"Pause all embedding and clustering work"}));
    for role in ROLES {
        for (suffix, kind, desc) in [
            ("URL", "url", "HTTPS endpoint"),
            ("MODEL", "text", "Model identifier"),
            ("KEY", "secret", "API credential (masked)"),
        ] {
            items.push(json!({"key":format!("RED_LETTER_{role}_{suffix}"),"group":"Models","type":kind,"default":null,"description":format!("{role}: {desc}")}));
        }
        if matches!(*role, "EDITOR" | "WRITER" | "VALIDATOR" | "EDITION") {
            let mut item = json!({"key":format!("RED_LETTER_{role}_INSTRUCTIONS"),"group":"Prompts","type":"text","default":"","description":format!("Additional {role} instructions; built-in validation still applies")});
            item["systemPrompt"] = json!(model::role_prompt(&role.to_lowercase()));
            items.push(item);
        }
    }
    items.push(json!({"key":"RED_LETTER_EMBEDDING_VERSION","group":"Models","type":"text","default":null,"description":"Change when embedding dimensions or model version change"}));
    items
}
fn validate_setting(key: &str, value: &Value) -> Result<&'static str> {
    if key.starts_with("custom.") {
        ensure!(
            key.len() <= 100
                && key[7..].len() > 0
                && key[7..]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')),
            "Custom keys use custom.name and letters, numbers, dots, hyphens or underscores"
        );
        ensure!(value.to_string().len() <= 4096, "Custom value too large");
        return Ok("custom");
    }
    let spec = definitions()
        .into_iter()
        .find(|x| x["key"] == key)
        .context("Unknown setting; use custom.name for custom parameters")?;
    let kind = match spec["type"].as_str().unwrap() {
        "integer" => {
            let number = value.as_i64().context("Integer required")?;
            ensure!(
                number >= spec["min"].as_i64().unwrap() && number <= spec["max"].as_i64().unwrap(),
                "Value outside permitted range {}–{}",
                spec["min"],
                spec["max"]
            );
            "integer"
        }
        "number" => {
            let number = value.as_f64().context("Number required")?;
            ensure!(
                number >= spec["min"].as_f64().unwrap() && number <= spec["max"].as_f64().unwrap(),
                "Value outside permitted range"
            );
            "number"
        }
        "boolean" => {
            ensure!(value.is_boolean(), "Boolean required");
            "boolean"
        }
        "choice" => {
            ensure!(
                spec["options"].as_array().unwrap().contains(value),
                "Choose one of {}",
                spec["options"]
            );
            "choice"
        }
        "url" => {
            let url = url::Url::parse(value.as_str().context("URL required")?)?;
            ensure!(
                url.scheme() == "https"
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none(),
                "Use an HTTPS endpoint without credentials, query or fragment"
            );
            "url"
        }
        "secret" => {
            ensure!(
                value.as_str().is_some_and(|s| !s.trim().is_empty()
                    && s.len() <= 4096
                    && !s.chars().any(char::is_control)),
                "Invalid credential"
            );
            "secret"
        }
        _ => {
            ensure!(
                value
                    .as_str()
                    .is_some_and(|s| s.len() <= 10000 && !s.contains('\0')),
                "Text required (max 10000 bytes)"
            );
            "text"
        }
    };
    Ok(kind)
}
async fn settings(pool: &PgPool) -> Result<Value> {
    let overrides: BTreeMap<String, Value> =
        sqlx::query_as::<_, (String, Value)>("SELECT key,value FROM admin_settings")
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();
    let secrets: Vec<String> = sqlx::query_scalar("SELECT key FROM admin_secrets")
        .fetch_all(pool)
        .await?;
    let mut rows = definitions();
    for row in &mut rows {
        let key = row["key"].as_str().unwrap().to_owned();
        if row["type"] == "secret" {
            row["value"] = json!(if secrets.iter().any(|k| k == &key)
                || env::var(&key).is_ok_and(|s| !s.is_empty())
            {
                "Configured"
            } else {
                "Unset"
            });
            row["origin"] = json!(if secrets.iter().any(|k| k == &key) {
                "database"
            } else {
                "environment"
            });
        } else {
            let (v, origin) = if let Some(v) = overrides.get(&key) {
                (v.clone(), "database")
            } else if let Ok(v) = env::var(&key) {
                let v = match row["type"].as_str() {
                    Some("integer" | "number" | "boolean") => {
                        serde_json::from_str(&v).unwrap_or(json!(v))
                    }
                    _ => json!(v),
                };
                (v, "environment")
            } else {
                (row["default"].clone(), "default")
            };
            row["value"] = v;
            row["origin"] = json!(origin);
        }
    }
    for (key, value) in overrides.iter().filter(|(k, _)| k.starts_with("custom.")) {
        rows.push(json!({"key":key,"group":"Custom","type":"custom","value":value,"origin":"database","description":"Custom editorial model parameter"}));
    }
    Ok(json!(rows))
}
async fn set_setting(pool: &PgPool, who: &Identity, req: &Value, reset: bool) -> Result<Value> {
    who.allow(Role::Administrator)?;
    let key = required(req, "key")?;
    let secret = definitions()
        .iter()
        .any(|s| s["key"] == key && s["type"] == "secret");
    if reset {
        ensure!(
            key.starts_with("custom.") || definitions().iter().any(|s| s["key"] == key),
            "Unknown setting"
        );
    } else {
        validate_setting(key, &req["value"])?;
    }
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut *tx)
        .await?;
    if secret {
        let existed: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM admin_secrets WHERE key=$1)")
                .bind(key)
                .fetch_one(&mut *tx)
                .await?;
        if reset {
            sqlx::query("DELETE FROM admin_secrets WHERE key=$1")
                .bind(key)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("INSERT INTO admin_secrets(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=now()").bind(key).bind(req["value"].as_str().unwrap()).execute(&mut *tx).await?;
        }
        audit(
            &mut tx,
            who,
            "credential",
            key,
            json!({"configured":existed}),
            json!({"configured":!reset}),
        )
        .await?;
    } else {
        let before: Option<Value> =
            sqlx::query_scalar("SELECT value FROM admin_settings WHERE key=$1")
                .bind(key)
                .fetch_optional(&mut *tx)
                .await?;
        if reset {
            sqlx::query("DELETE FROM admin_settings WHERE key=$1")
                .bind(key)
                .execute(&mut *tx)
                .await?;
        } else {
            if key.starts_with("custom.") && before.is_none() {
                let count: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM admin_settings WHERE key LIKE 'custom.%'",
                )
                .fetch_one(&mut *tx)
                .await?;
                ensure!(count < 50, "Custom setting limit reached");
            }
            sqlx::query("INSERT INTO admin_settings(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=now()").bind(key).bind(&req["value"]).execute(&mut *tx).await?;
        }
        audit(
            &mut tx,
            who,
            if reset {
                "setting_reset"
            } else {
                "setting_set"
            },
            key,
            before.unwrap_or(Value::Null),
            if reset {
                Value::Null
            } else {
                req["value"].clone()
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(json!({"saved":true,"key":key}))
}
async fn configure_openrouter(pool: &PgPool, who: &Identity, request: &Value) -> Result<Value> {
    who.allow(Role::Administrator)?;
    let key = required(request, "key")?;
    validate_setting(model::OPENROUTER_KEY, &json!(key))?;
    ensure!(key.starts_with("sk-or-") && key.len() >= 32 && key.trim() == key,
        "Enter the API key copied from OpenRouter");
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(LOCK).execute(&mut *tx).await?;
    let existed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM admin_secrets WHERE key=$1)")
        .bind(model::OPENROUTER_KEY).fetch_one(&mut *tx).await?;
    sqlx::query("INSERT INTO admin_secrets(key,value) VALUES($1,$2)
        ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=now()")
        .bind(model::OPENROUTER_KEY).bind(key).execute(&mut *tx).await?;
    audit(&mut tx, who, "credential", model::OPENROUTER_KEY,
        json!({"configured":existed}), json!({"configured":true})).await?;
    for (setting, value) in [
        ("RED_LETTER_MODEL_PROFILE", json!(model::FREE_PROFILE)),
        ("RED_LETTER_MODEL_PAUSED", json!(false)),
        ("RED_LETTER_LAYOUT_STRATEGY", json!("priority")),
    ] {
        let before: Option<Value> = sqlx::query_scalar("SELECT value FROM admin_settings WHERE key=$1")
            .bind(setting).fetch_optional(&mut *tx).await?;
        sqlx::query("INSERT INTO admin_settings(key,value) VALUES($1,$2)
            ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=now()")
            .bind(setting).bind(&value).execute(&mut *tx).await?;
        audit(&mut tx, who, "setting_set", setting, before.unwrap_or(Value::Null), value).await?;
    }
    tx.commit().await?;
    runtime_config::refresh(pool, true).await?;
    Ok(json!({"configured":true,"model":model::NEMOTRON,"profile":model::FREE_PROFILE,
        "dailyCallCeiling":48,"commissionTarget":model::commission_target(100),"mode":runtime_config::setting("RED_LETTER_NEWSROOM_MODE").unwrap_or_else(||"shadow".into())}))
}

async fn verify_openrouter(pool: &PgPool, who: &Identity) -> Result<Value> {
    who.allow(Role::Administrator)?;
    runtime_config::refresh(pool, true).await?;
    let key = runtime_config::setting(model::OPENROUTER_KEY).context("OpenRouter key is not configured")?;
    let response = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15)).build()?
        .get("https://openrouter.ai/api/v1/key").bearer_auth(key).send().await
        .map_err(|error| error.without_url()).context("OpenRouter key verification failed")?;
    ensure!(response.status().is_success(), "OpenRouter rejected verification with HTTP {}", response.status());
    Ok(json!({"verified":true,"model":model::NEMOTRON,"profile":runtime_config::setting("RED_LETTER_MODEL_PROFILE")}))
}

async fn check_gemini_key(key: &str) -> Result<()> {
    let response = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15)).build()?
        .get("https://generativelanguage.googleapis.com/v1beta/models/gemini-3.5-flash-lite")
        .header("x-goog-api-key", key).send().await
        .map_err(|error| error.without_url()).context("Gemini key verification failed")?;
    ensure!(response.status().is_success(), "Gemini rejected model verification with HTTP {}", response.status());
    Ok(())
}

async fn configure_gemini(pool: &PgPool, who: &Identity, request: &Value) -> Result<Value> {
    who.allow(Role::Administrator)?;
    let key = required(request, "key")?;
    validate_setting(model::GEMINI_KEY, &json!(key))?;
    ensure!(key.len() >= 20 && key.trim() == key && !key.chars().any(char::is_whitespace),
        "Enter the Gemini API key from the free Google AI Studio project");
    runtime_config::refresh(pool, true).await?;
    ensure!(runtime_config::setting(model::OPENROUTER_KEY).is_some(),
        "Configure the OpenRouter editor key before enabling Gemini");
    check_gemini_key(key).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(LOCK).execute(&mut *tx).await?;
    let existed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM admin_secrets WHERE key=$1)")
        .bind(model::GEMINI_KEY).fetch_one(&mut *tx).await?;
    sqlx::query("INSERT INTO admin_secrets(key,value) VALUES($1,$2)
        ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=now()")
        .bind(model::GEMINI_KEY).bind(key).execute(&mut *tx).await?;
    audit(&mut tx, who, "credential", model::GEMINI_KEY,
        json!({"configured":existed}), json!({"configured":true})).await?;
    for (setting, value) in [
        ("RED_LETTER_MODEL_PROFILE", json!(model::GEMINI_PROFILE)),
        ("RED_LETTER_MODEL_PAUSED", json!(false)),
        ("RED_LETTER_LAYOUT_STRATEGY", json!("priority")),
    ] {
        let before: Option<Value> = sqlx::query_scalar("SELECT value FROM admin_settings WHERE key=$1")
            .bind(setting).fetch_optional(&mut *tx).await?;
        sqlx::query("INSERT INTO admin_settings(key,value) VALUES($1,$2)
            ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=now()")
            .bind(setting).bind(&value).execute(&mut *tx).await?;
        audit(&mut tx, who, "setting_set", setting, before.unwrap_or(Value::Null), value).await?;
    }
    tx.commit().await?;
    runtime_config::refresh(pool, true).await?;
    Ok(json!({"configured":true,"writer":model::GEMINI_MODEL,"validator":model::GEMINI_MODEL,
        "editor":model::NEMOTRON,"profile":model::GEMINI_PROFILE,
        "commissionTarget":model::commission_target(100)}))
}

async fn verify_gemini(pool: &PgPool, who: &Identity) -> Result<Value> {
    who.allow(Role::Administrator)?;
    runtime_config::refresh(pool, true).await?;
    let key = runtime_config::setting(model::GEMINI_KEY).context("Gemini key is not configured")?;
    check_gemini_key(&key).await?;
    Ok(json!({"verified":true,"model":model::GEMINI_MODEL,"profile":runtime_config::setting("RED_LETTER_MODEL_PROFILE")}))
}

async fn list_feeds(pool: &PgPool) -> Result<Value> {
    let mut db = pool.acquire().await?;
    let overrides = runtime_config::overrides(&mut db).await?;
    let mut feeds =
        runtime_config::merge_registry(&runtime_config::base_registry()?, &overrides, true)?;
    let health: BTreeMap<String, Value> = sqlx::query_as::<_, (String, Value)>(
        "SELECT source_id,to_jsonb(h)-'etag'-'last_modified' FROM feed_health h",
    )
    .fetch_all(&mut *db)
    .await?
    .into_iter()
    .collect();
    for entry in feeds.as_array_mut().unwrap() {
        let id = entry["id"].as_str().unwrap().to_owned();
        entry["health"] = health.get(&id).cloned().unwrap_or(Value::Null);
        entry["override"] = json!(overrides.iter().any(|(k, _, _)| k == &id));
    }
    Ok(feeds)
}
async fn update_feed(pool: &PgPool, who: &Identity, req: &Value, action: &str) -> Result<Value> {
    who.allow(Role::Editor)?;
    let id = required(req, "id")?;
    ensure!(crate::reader::valid_id(id), "Invalid source ID");
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut *tx)
        .await?;
    let base = runtime_config::base_registry()?;
    let mut overrides = runtime_config::overrides(&mut tx).await?;
    let mut previous = runtime_config::merge_registry(&base, &overrides, true)?
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned();
    if let Some(ref mut previous) = previous {
        previous["override"] = json!(overrides.iter().any(|(key,_,_)| key == id));
    }
    if action == "feed_create" { ensure!(previous.is_none(), "Feed ID already exists"); }
    let mut entry = match action {
        "feed_save" | "feed_create" => {
            let entry = req["entry"].clone();
            ensure!(
                entry.is_object() && entry["id"] == id,
                "Feed ID must match entry"
            );
            entry
        }
        _ => previous.clone().context("Feed does not exist")?,
    };
    let enabled = match action {
        "feed_disable" => false,
        "feed_enable" => true,
        _ => req["enabled"]
            .as_bool()
            .unwrap_or_else(|| entry["enabled"].as_bool().unwrap_or(true)),
    };
    for field in ["health", "override", "enabled"] {
        entry.as_object_mut().unwrap().remove(field);
    }
    ensure!(
        entry.to_string().len() <= 64000,
        "Feed policy exceeds size limit"
    );
    overrides.retain(|(key, _, _)| key != id);
    if action != "feed_reset" {
        overrides.push((id.to_owned(), entry.clone(), enabled));
    }
    let all = runtime_config::merge_registry(&base, &overrides, true)?;
    let active = runtime_config::merge_registry(&base, &overrides, false)?;
    ensure!(
        all.to_string().len() <= 1024 * 1024,
        "Feed registry exceeds 1 MiB"
    );
    // Validate disabled entries too so enabling a feed will never break the worker.
    feeds::discovery_policies(&all.to_string())?;
    retrieval::validate_registry(&all)?;
    if action == "feed_reset" {
        sqlx::query("DELETE FROM admin_feed_overrides WHERE source_id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query("INSERT INTO admin_feed_overrides(source_id,entry,enabled) VALUES($1,$2,$3) ON CONFLICT(source_id) DO UPDATE SET entry=excluded.entry,enabled=excluded.enabled,updated_at=now()").bind(id).bind(&entry).bind(enabled).execute(&mut *tx).await?;
    }
    let after = all
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
        .unwrap_or(Value::Null);
    sqlx::query("UPDATE feed_health SET next_poll_at=now() WHERE source_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        who,
        action,
        id,
        previous.unwrap_or(Value::Null),
        after,
    )
    .await?;
    tx.commit().await?;
    Ok(json!({"saved":true,"active":active.as_array().unwrap().len()}))
}
async fn table_rows(pool: &PgPool, req: &Value) -> Result<Value> {
    let table = required(req, "table")?;
    let order = TABLES
        .iter()
        .find(|(name, _)| *name == table)
        .context("Unknown or private table")?
        .1;
    let search = req["search"].as_str().unwrap_or("");
    ensure!(search.len() <= 200, "Search exceeds limit");
    let offset = req["offset"].as_i64().unwrap_or(0).clamp(0, 1_000_000);
    let limit = req["limit"].as_i64().unwrap_or(20).clamp(1, 50);
    let projection = if table == "report_embeddings" {
        "to_jsonb(t)-'embedding'"
    } else {
        "to_jsonb(t)"
    };
    let sql = format!(
        "SELECT {projection} FROM {table} t WHERE ($1='' OR strpos(lower(({projection})::text),lower($1))>0) ORDER BY {order} LIMIT $2 OFFSET $3"
    );
    let rows: Vec<Value> = sqlx::query_scalar(&sql)
        .bind(search)
        .bind(limit + 1)
        .bind(offset)
        .fetch_all(pool)
        .await?;
    let more = rows.len() > limit as usize;
    Ok(
        json!({"rows":rows.into_iter().take(limit as usize).collect::<Vec<_>>(),"more":more,"offset":offset}),
    )
}
async fn overview(pool: &PgPool) -> Result<Value> {
    let mut status = newsroom::status(pool).await?;
    let counts:Value=sqlx::query_scalar("SELECT jsonb_build_object('reports',(SELECT count(*) FROM feed_reports),'clusters',(SELECT count(*) FROM discovery_clusters),'articles',(SELECT count(*) FROM articles),'images',(SELECT count(*) FROM media_assets),'modelCallsToday',(SELECT count(*) FROM newsroom_model_calls WHERE created_at>=date_trunc('day',now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'))").fetch_one(pool).await?;
    let feeds = list_feeds(pool).await?;
    let entries = feeds.as_array().unwrap();
    status["counts"] = counts;
    let active: Vec<_> = entries.iter().filter(|e| e["enabled"] == true).collect();
    let full = active.iter().filter(|e| {
        e["body_retrieval_allowed"] == true && e["body_model_allowed"] == true
            && e["article_evidence_allowed"] == true
    }).count();
    let brief = active.iter().filter(|e| e["feed_brief_allowed"] == true).count();
    status["feeds"] = json!({
        "registered":entries.len(), "active":active.len(),
        "healthy":active.iter().filter(|e|e["health"]["state"]=="ok").count(),
        "errors":active.iter().filter(|e|e["health"]["state"]=="error").count(),
        "ownerApproved":active.iter().filter(|e| e["permission_basis"]=="owner_confirmed").count(),
        "fullEvidence":full,"briefOnly":brief,"discoveryOnly":active.len()-full-brief,
        "imagePublication":active.iter().filter(|e|e["image_publication_allowed"]==true).count()
    });
    let config = settings(pool).await?;
    status["mode"] = config
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "RED_LETTER_NEWSROOM_MODE")
        .map(|s| s["value"].clone())
        .unwrap_or(json!("shadow"));
    Ok(status)
}
async fn access(pool: &PgPool, who: &Identity, req: &Value, action: &str) -> Result<Value> {
    who.allow(Role::Administrator)?;
    // A delegated administrator cannot mint other administrator credentials.
    ensure!(
        who.ssh_owner,
        "Access management requires an SSH administrator session"
    );
    if action == "tokens" {
        let rows: Vec<Value> = sqlx::query_scalar(
            "SELECT to_jsonb(t)-'digest' FROM admin_access_tokens t ORDER BY created_at DESC",
        )
        .fetch_all(pool)
        .await?;
        return Ok(json!(rows));
    }
    let mut tx = pool.begin().await?;
    if action == "token_create" {
        let label = required(req, "label")?;
        ensure!(label.len() <= 100, "Label too long");
        let role = required(req, "role")?;
        ensure!(
            ["viewer", "editor", "administrator"].contains(&role),
            "Invalid role"
        );
        let hours = req["hours"].as_i64().unwrap_or(24);
        ensure!((1..=720).contains(&hours), "Expiry must be 1–720 hours");
        let token = random_secret()?;
        let id = digest(&token)[..16].to_owned();
        sqlx::query("INSERT INTO admin_access_tokens(id,label,role,digest,expires_at) VALUES($1,$2,$3,$4,now()+$5*interval '1 hour')").bind(&id).bind(label).bind(role).bind(digest(&token)).bind(hours).execute(&mut *tx).await?;
        audit(
            &mut tx,
            who,
            action,
            &id,
            Value::Null,
            json!({"role":role,"label":label,"hours":hours}),
        )
        .await?;
        tx.commit().await?;
        return Ok(json!({"id":id,"token":token,"role":role,"hours":hours}));
    }
    let id = required(req, "id")?;
    ensure!(
        sqlx::query(
            "UPDATE admin_access_tokens SET revoked_at=now() WHERE id=$1 AND revoked_at IS NULL"
        )
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1,
        "Token missing or already revoked"
    );
    audit(
        &mut tx,
        who,
        action,
        id,
        Value::Null,
        json!({"revoked":true}),
    )
    .await?;
    tx.commit().await?;
    Ok(json!({"revoked":true}))
}
async fn dispatch(pool: &PgPool, who: &Identity, req: &Value) -> Result<Value> {
    let action = required(req, "action")?;
    match action {
        "whoami" => Ok(
            json!({"actor":who.label,"role":match who.role{Role::Viewer=>"viewer",Role::Editor=>"editor",Role::Administrator=>"administrator"}}),
        ),
        "overview" => overview(pool).await,
        "settings" => {
            who.allow(Role::Editor)?;
            settings(pool).await
        }
        "setting_set" | "setting_reset" => {
            set_setting(pool, who, req, action == "setting_reset").await
        }
        "openrouter_configure" => configure_openrouter(pool, who, req).await,
        "openrouter_verify" => verify_openrouter(pool, who).await,
        "gemini_configure" => configure_gemini(pool, who, req).await,
        "gemini_verify" => verify_gemini(pool, who).await,
        "feeds" => list_feeds(pool).await,
        "feed_save" | "feed_create" | "feed_enable" | "feed_disable" | "feed_reset" => {
            update_feed(pool, who, req, action).await
        }
        "feed_due" => {
            who.allow(Role::Editor)?;
            let id = required(req, "id")?;
            let mut tx = pool.begin().await?;
            sqlx::query("UPDATE feed_health SET next_poll_at=now() WHERE source_id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            audit(&mut tx, who, action, id, Value::Null, json!("due")).await?;
            tx.commit().await?;
            Ok(json!({"scheduled":true}))
        }
        "feed_test" => {
            who.allow(Role::Editor)?;
            let id = required(req, "id")?;
            let entries = list_feeds(pool).await?;
            let source = entries
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["id"] == id)
                .context("Feed not found")?;
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("Red Letter feed test")
                .timeout(std::time::Duration::from_secs(20))
                .build()?;
            let mut outcomes = feeds::fetch_all(&client, &json!([source]).to_string()).await?;
            let outcome = outcomes.pop().context("No result")?;
            match outcome.result {
                Ok(reports) => Ok(
                    json!({"count":reports.len(),"sample":reports.iter().take(8).map(|r|json!({"headline":r.headline,"url":r.url})).collect::<Vec<_>>()}),
                ),
                Err(_error) => bail!(
                    "Feed test failed: {}",
                    outcome.error_code.unwrap_or("source_error")
                ),
            }
        }
        "tables" => Ok(json!(
            TABLES.iter().map(|(name, _)| name).collect::<Vec<_>>()
        )),
        "table" => table_rows(pool, req).await,
        "sql" => {
            ensure!(
                who.ssh_owner,
                "SQL console requires an SSH administrator session"
            );
            let query = required(req, "query")?.trim().trim_end_matches(';');
            ensure!(
                query.len() <= 10000
                    && matches!(
                        query
                            .split_whitespace()
                            .next()
                            .map(str::to_ascii_lowercase)
                            .as_deref(),
                        Some("select" | "with")
                    ),
                "Enter a SELECT or WITH query"
            );
            let mut tx = pool.begin().await?;
            sqlx::query("SET TRANSACTION READ ONLY")
                .execute(&mut *tx)
                .await?;
            let sql = format!("SELECT to_jsonb(q) FROM ({query}) q LIMIT 51");
            let rows: Vec<Value> = sqlx::query_scalar(&sql).fetch_all(&mut *tx).await?;
            tx.rollback().await?;
            Ok(json!({"rows":rows.iter().take(50).collect::<Vec<_>>(),"truncated":rows.len()>50}))
        }
        "tokens" | "token_create" | "token_revoke" => access(pool, who, req, action).await,
        "retry_job" => {
            who.allow(Role::Editor)?;
            let key = required(req, "id")?;
            let mut tx = pool.begin().await?;
            let row:Option<(String,i32)>=sqlx::query_as("UPDATE newsroom_jobs j SET state='pending', attempts=0,due_at=now(),reason=NULL,updated_at=now() FROM newsroom_assignments a WHERE j.key=$1 AND j.assignment_id=a.id AND j.version=a.current_version AND j.state='held' AND j.reason IS NOT NULL RETURNING j.assignment_id,j.version").bind(key).fetch_optional(&mut *tx).await?;
            let (assignment, version) =
                row.context("Only current jobs held by processing errors can be retried")?;
            sqlx::query("UPDATE newsroom_assignment_versions SET status='commissioned',updated_at=now() WHERE assignment_id=$1 AND version=$2 AND status='held'").bind(assignment).bind(version).execute(&mut *tx).await?;
            audit(&mut tx, who, action, key, json!("held"), json!("pending")).await?;
            tx.commit().await?;
            Ok(json!({"queued":true}))
        }
        "stage_now" | "publish_due" => {
            who.allow(Role::Administrator)?;
            runtime_config::refresh(pool, true).await?;
            ensure!(runtime_config::setting("RED_LETTER_NEWSROOM_MODE").as_deref() == Some("publish"), "Publication mode is shadow");
            let mut tx = pool.begin().await?;
            audit(&mut tx, who, action, "current edition", Value::Null, json!("requested")).await?;
            tx.commit().await?;
            if action == "stage_now" { newsroom::stage(pool, true, false).await }
            else { Ok(json!({"published":crate::publication::activate_staged(pool).await.map_err(|e| anyhow::anyhow!("{}",e.1["message"]))?})) }
        }
        "poll_all" => {
            who.allow(Role::Administrator)?;
            runtime_config::refresh(pool, true).await?;
            let mut tx = pool.begin().await?;
            audit(
                &mut tx,
                who,
                action,
                "feeds",
                Value::Null,
                json!("requested"),
            )
            .await?;
            tx.commit().await?;
            discovery::poll(pool, true).await
        }
        "restore" => {
            who.allow(Role::Administrator)?;
            let history_id = req["id"].as_i64().context("Audit ID required")?;
            let (action, key, before): (String, String, Value) =
                sqlx::query_as("SELECT action,target,before_value FROM admin_audit WHERE id=$1")
                    .bind(history_id)
                    .fetch_optional(pool)
                    .await?
                    .context("Audit record missing")?;
            match action.as_str() {
                "setting_set" | "setting_reset" => {
                    set_setting(
                        pool,
                        who,
                        &json!({"key":key,"value":before}),
                        before.is_null(),
                    )
                    .await
                }
                "feed_save" | "feed_create" | "feed_enable" | "feed_disable" | "feed_reset" => {
                    if before.is_null() || before["override"] == false {
                        update_feed(pool, who, &json!({"id":key}), "feed_reset").await
                    } else {
                        update_feed(
                            pool,
                            who,
                            &json!({"id":key,"enabled":before["enabled"],"entry":before}),
                            "feed_save",
                        )
                        .await
                    }
                }
                _ => bail!("This audit action cannot be restored"),
            }
        }
        _ => bail!("Unknown administration action"),
    }
}
pub async fn run(pool: &PgPool) -> Result<()> {
    let mut input = String::new();
    io::stdin().take(MAX_INPUT + 1).read_to_string(&mut input)?;
    let result = async {
        ensure!(input.len() as u64 <= MAX_INPUT, "Request too large");
        let request: Value =
            serde_json::from_str(&input).context("Invalid administration request")?;
        let who = authenticate(pool, &request).await?;
        dispatch(pool, &who, &request).await
    }
    .await;
    match result {
        Ok(value) => println!("{}", json!({"ok":true,"data":value})),
        Err(error) => println!("{}", json!({"ok":false,"error":format!("{error:#}")})),
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_settings_and_rejects_unknown_keys() {
        assert!(validate_setting("RED_LETTER_EDITOR_TARGET", &json!(100)).is_ok());
        assert!(validate_setting("RED_LETTER_EDITOR_TARGET", &json!(0)).is_err());
        assert!(
            validate_setting(
                "RED_LETTER_WRITER_URL",
                &json!("https://example.com/v1/chat/completions")
            )
            .is_ok()
        );
        assert!(
            validate_setting(
                "RED_LETTER_WRITER_URL",
                &json!("https://example.com/?key=secret")
            )
            .is_err()
        );
        assert!(validate_setting("custom.article_style", &json!("concise")).is_ok());
        assert!(validate_setting("DATABASE_URL", &json!("invalid")).is_err());
    }
}
