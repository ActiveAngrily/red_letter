//! SSH administration protocol. All requests and responses use JSON on stdin/stdout.
//! The host launcher supplies the database connection and authenticated SSH identity.
use crate::{feeds, model, newsroom, retrieval, runtime_config};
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
const PUBLICATION_LOCK: i64 = 20541001;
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
    ("ops_stage_runs", "started_at DESC,id"),
    ("ops_pipeline_events", "occurred_at DESC,id"),
    ("ops_feed_poll_attempts", "started_at DESC,id"),
    ("ops_model_deferrals", "occurred_at DESC,id"),
    ("newsroom_job_attempts", "started_at DESC,job_key,generation"),
    ("ops_admin_operations", "requested_at DESC,id"),
    ("feed_poll_jobs", "due_at,source_id"),
    ("feed_poll_attempts", "started_at DESC,id"),
    (
        "feed_report_observations",
        "observed_at DESC,attempt_id,report_id",
    ),
    ("discovery_membership_events", "id DESC"),
    ("credential_active", "purpose"),
    ("credential_versions", "created_at DESC,purpose,version"),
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
        (
            "MODEL_PROFILE",
            "Models",
            "custom",
            vec![model::GEMINI_PROFILE, "custom"],
            "Provider profile for editorial roles",
        ),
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
    for role in ["EDITOR", "WRITER", "VALIDATOR", "EDITION"] {
        items.push(json!({"key":format!("RED_LETTER_{role}_PAUSED"),"group":"Models","type":"boolean","default":false,
            "description":format!("Pause {role} model calls")}));
    }
    items.push(json!({"key":"RED_LETTER_EDITOR_REVIEW_REVISION","group":"Editor","type":"text","default":"initial","description":"Change to trigger reconsideration under a new editorial revision"}));
    items.push(json!({"key":model::GEMINI_KEY,"group":"Models","type":"secret","default":null,"description":"Gemini API key for the free editorial profile (masked)"}));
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
async fn lock_admin(db: &mut PgConnection, publication: bool) -> Result<()> {
    if publication {
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(PUBLICATION_LOCK)
            .execute(&mut *db)
            .await?;
    }
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(db)
        .await?;
    Ok(())
}

async fn configured_value(db: &mut PgConnection, key: &str) -> Result<Option<String>> {
    let stored: Option<Value> = sqlx::query_scalar("SELECT value FROM admin_settings WHERE key=$1")
        .bind(key)
        .fetch_optional(db)
        .await?;
    Ok(stored
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string())
        })
        .or_else(|| env::var(key).ok())
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty()))
}

async fn configured_endpoint(db: &mut PgConnection, key: &str) -> Result<String> {
    let prefix = key
        .strip_suffix("_KEY")
        .context("Invalid credential purpose")?;
    let endpoint = configured_value(db, &format!("{prefix}_URL")).await?;
    let endpoint = if endpoint.is_none()
        && matches!(
            key,
            "RED_LETTER_EDITOR_KEY"
                | "RED_LETTER_WRITER_KEY"
                | "RED_LETTER_VALIDATOR_KEY"
                | "RED_LETTER_EDITION_KEY"
        ) {
        configured_value(db, "RED_LETTER_SYNTHESIS_URL").await?
    } else {
        endpoint
    };
    endpoint.context("Configure the endpoint before entering its credential")
}

// OpenAI-compatible providers expose a model list alongside chat and embedding
// endpoints. Verification never follows redirects or sends a generation request.
fn custom_metadata_url(endpoint: &str) -> Result<url::Url> {
    runtime_config::credential_origin(endpoint)?;
    let mut url = url::Url::parse(endpoint)?;
    let path = url.path().trim_end_matches('/');
    let base = path
        .strip_suffix("/chat/completions")
        .or_else(|| path.strip_suffix("/embeddings"))
        .unwrap_or(path);
    let metadata = format!("{base}/models");
    url.set_path(&metadata);
    Ok(url)
}

async fn verify_custom_key(key: &str, endpoint: &str) -> Result<()> {
    let url = custom_metadata_url(endpoint)?;
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15))
        .build()?
        .get(url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|error| error.without_url())
        .context("Credential verification failed")?;
    ensure!(
        response.status().is_success(),
        "Provider rejected credential verification with HTTP {}",
        response.status()
    );
    Ok(())
}

async fn store_credential(
    db: &mut PgConnection,
    who: &Identity,
    purpose: &str,
    value: Option<&str>,
    origin: Option<&str>,
    verified: bool,
) -> Result<()> {
    if crate::secret_store::configured() {
        let existed = crate::secret_store::active(&mut *db, purpose)
            .await?
            .is_some_and(|(version, _, _)| version.is_some());
        crate::secret_store::activate(&mut *db, purpose, value, origin, verified).await?;
        return audit(
            db,
            who,
            "credential",
            purpose,
            json!({"configured":existed}),
            json!({"configured":value.is_some(),"origin":origin,"verified":verified}),
        )
        .await;
    }
    ensure!(
        !matches!(
            env::var("RED_LETTER_ENVIRONMENT").as_deref(),
            Ok("production" | "staging")
        ),
        "Protected credential store is required"
    );
    let existed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM admin_secrets WHERE key=$1 AND value <> '')",
    )
    .bind(purpose)
    .fetch_one(&mut *db)
    .await?;
    sqlx::query("INSERT INTO admin_secrets(key,value,origin,verified_at) VALUES($1,$2,$3,CASE WHEN $4 THEN now() ELSE NULL END)
        ON CONFLICT(key) DO UPDATE SET value=excluded.value,origin=excluded.origin,verified_at=excluded.verified_at,updated_at=now()")
        .bind(purpose).bind(value.unwrap_or("")).bind(origin).bind(verified).execute(&mut *db).await?;
    audit(
        db,
        who,
        "credential",
        purpose,
        json!({"configured":existed}),
        json!({"configured":value.is_some(),"origin":origin,"verified":verified}),
    )
    .await
}

async fn settings(pool: &PgPool) -> Result<Value> {
    let mut db = pool.acquire().await?;
    let overrides: BTreeMap<String, Value> =
        sqlx::query_as::<_, (String, Value)>("SELECT key,value FROM admin_settings")
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();
    let secrets: Vec<(
        String,
        bool,
        Option<String>,
        Option<chrono::DateTime<chrono::Utc>>,
    )> = if crate::secret_store::configured() {
        sqlx::query_as("SELECT a.purpose,a.version IS NOT NULL,v.origin,v.verified_at FROM credential_active a LEFT JOIN credential_versions v ON v.purpose=a.purpose AND v.version=a.version")
            .fetch_all(pool).await?
    } else {
        sqlx::query_as("SELECT key,value <> '',origin,verified_at FROM admin_secrets")
            .fetch_all(pool)
            .await?
    };
    let mut rows = definitions();
    for row in &mut rows {
        let key = row["key"].as_str().unwrap().to_owned();
        if row["type"] == "secret" {
            let stored = secrets.iter().find(|(k, _, _, _)| k == &key);
            let environment = !crate::secret_store::configured()
                && stored.is_none()
                && env::var_os(&key).is_some_and(|v| !v.is_empty());
            let (configured, origin, verified_at, source) = match stored {
                Some((_, configured, origin, verified_at)) => {
                    (*configured, origin.clone(), *verified_at, "database")
                }
                None => (
                    environment,
                    runtime_config::environment_credential_origin(&key),
                    None,
                    if environment {
                        "environment"
                    } else {
                        "default"
                    },
                ),
            };
            let expected = if configured {
                match key.as_str() {
                    model::GEMINI_KEY => runtime_config::credential_origin(model::GEMINI_URL).ok(),
                    _ => configured_endpoint(&mut db, &key)
                        .await
                        .ok()
                        .and_then(|endpoint| runtime_config::credential_origin(&endpoint).ok()),
                }
            } else {
                None
            };
            let matches = configured && origin.is_some() && origin == expected;
            row["value"] = json!(if matches {
                "Configured"
            } else if configured {
                "Destination changed or unbound, re-entry required"
            } else {
                "Unset"
            });
            row["bindingMatches"] = json!(matches);
            row["origin"] = json!(source);
            row["credentialOrigin"] = json!(origin);
            row["verifiedAt"] = json!(verified_at);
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
            row["value"] = if key == "RED_LETTER_MODEL_PROFILE"
                && matches!(v.as_str(), Some("openrouter-gemini-free" | "openrouter-nemotron-free")) {
                json!(model::GEMINI_PROFILE)
            } else { v };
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
    // Verify a replacement before taking locks or replacing a working key.
    let binding = if secret && !reset {
        ensure!(
            key != model::GEMINI_KEY,
            "Use the provider configuration command to verify this credential"
        );
        let supplied = required(req, "origin")?;
        let parsed = url::Url::parse(supplied).context("Invalid credential origin")?;
        ensure!(parsed.path() == "/", "Enter an HTTPS origin without a path");
        let origin = runtime_config::credential_origin(supplied)?;
        let mut db = pool.acquire().await?;
        let endpoint = configured_endpoint(&mut db, key).await?;
        ensure!(
            runtime_config::credential_origin(&endpoint)? == origin,
            "Credential origin does not match the configured endpoint"
        );
        drop(db);
        verify_custom_key(req["value"].as_str().unwrap(), &endpoint).await?;
        Some((endpoint, origin))
    } else {
        None
    };
    let mut tx = pool.begin().await?;
    lock_admin(
        &mut tx,
        matches!(key, "RED_LETTER_NEWSROOM_MODE" | "RED_LETTER_NEWS_MODE"),
    )
    .await?;
    if secret {
        if let Some((endpoint, origin)) = &binding {
            ensure!(
                configured_endpoint(&mut tx, key).await? == *endpoint,
                "Endpoint changed during verification. Retry the credential update"
            );
            store_credential(&mut tx, who, key, req["value"].as_str(), Some(origin), true).await?;
        } else {
            store_credential(&mut tx, who, key, None, None, false).await?;
        }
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
fn validate_fixed_key(purpose: &str, key: &str) -> Result<()> {
    validate_setting(purpose, &json!(key))?;
    ensure!(
        key.trim() == key && !key.chars().any(char::is_whitespace),
        "Invalid credential"
    );
    ensure!(purpose == model::GEMINI_KEY && key.len() >= 20,
        "Enter the Gemini API key from the intended Google AI Studio project");
    Ok(())
}

async fn verify_fixed_key(purpose: &str, key: &str) -> Result<()> {
    ensure!(purpose == model::GEMINI_KEY, "Unknown provider");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15)).build()?;
    // Metadata checks do not generate content or expose the credential.
    for model in [model::GEMINI_EDITOR_MODEL, model::GEMINI_MODEL, model::GEMINI_FALLBACK_MODEL] {
        let response = client.get(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}"))
            .header("x-goog-api-key", key).send().await
            .map_err(|error| error.without_url()).context("Provider credential verification failed")?;
        ensure!(response.status().is_success(), "Provider rejected model metadata verification with HTTP {}", response.status());
    }
    Ok(())
}

async fn configure_provider(
    pool: &PgPool,
    who: &Identity,
    request: &Value,
    purpose: &str,
) -> Result<Value> {
    who.allow(Role::Administrator)?;
    let key = required(request, "key")?;
    validate_fixed_key(purpose, key)?;
    verify_fixed_key(purpose, key).await?;
    let origin = match purpose {
        model::GEMINI_KEY => runtime_config::credential_origin(model::GEMINI_URL)?,
        _ => bail!("Unknown provider"),
    };
    let mut tx = pool.begin().await?;
    lock_admin(&mut tx, false).await?;
    store_credential(&mut tx, who, purpose, Some(key), Some(&origin), true).await?;
    let profile = configured_value(&mut tx, "RED_LETTER_MODEL_PROFILE").await?;
    let mode = configured_value(&mut tx, "RED_LETTER_NEWSROOM_MODE").await?;
    tx.commit().await?;
    Ok(json!({"configured":true,"verified":true,"origin":origin,
        "model":model::GEMINI_MODEL,
        "profile":profile.unwrap_or_else(|| "custom".into()),"mode":mode.unwrap_or_else(|| "shadow".into())}))
}

async fn verify_provider(pool: &PgPool, who: &Identity, purpose: &str) -> Result<Value> {
    who.allow(Role::Administrator)?;
    let endpoint = match purpose {
        model::GEMINI_KEY => model::GEMINI_URL,
        _ => bail!("Unknown provider"),
    };
    let origin = runtime_config::credential_origin(endpoint)?;
    if crate::secret_store::configured() {
        let mut db = pool.acquire().await?;
        let (version, bound, _) = crate::secret_store::active(&mut db, purpose)
            .await?
            .context("Credential is not configured")?;
        let version = version.context("Credential is unset")?;
        ensure!(
            bound.as_deref() == Some(origin.as_str()),
            "Credential is bound to a different origin"
        );
        let key = crate::secret_store::read_version(purpose, &version)?;
        drop(db);
        validate_fixed_key(purpose, &key)?;
        verify_fixed_key(purpose, &key).await?;
        let mut tx = pool.begin().await?;
        lock_admin(&mut tx, false).await?;
        ensure!(
            sqlx::query(
                "UPDATE credential_versions v SET verified_at=now() FROM credential_active a
            WHERE a.purpose=v.purpose AND a.version=v.version AND a.purpose=$1 AND a.version=$2"
            )
            .bind(purpose)
            .bind(&version)
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1,
            "Credential changed during verification. Retry verification"
        );
        tx.commit().await?;
        return Ok(json!({"verified":true,"origin":origin,"version":version}));
    }
    let stored: Option<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT value,origin FROM admin_secrets WHERE key=$1")
            .bind(purpose)
            .fetch_optional(pool)
            .await?;
    let from_database = stored.is_some();
    let key = match stored {
        Some((Some(value), Some(bound))) if bound == origin => value,
        Some(_) => bail!("Credential is unset or bound to a different origin"),
        None => env::var(purpose).context("Credential is not configured")?,
    };
    validate_fixed_key(purpose, &key)?;
    verify_fixed_key(purpose, &key).await?;
    // Record verification only if the same credential is still active.
    let mut tx = pool.begin().await?;
    lock_admin(&mut tx, false).await?;
    let still_active: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM admin_secrets WHERE key=$1)")
            .bind(purpose)
            .fetch_one(&mut *tx)
            .await?;
    ensure!(
        still_active == from_database,
        "Credential changed during verification. Retry verification"
    );
    if from_database {
        ensure!(
            sqlx::query(
                "UPDATE admin_secrets SET verified_at=now() WHERE key=$1 AND value=$2 AND origin=$3"
            )
            .bind(purpose)
            .bind(&key)
            .bind(&origin)
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1,
            "Credential changed during verification. Retry verification"
        );
    }
    tx.commit().await?;
    Ok(
        json!({"verified":true,"origin":origin,"model":model::GEMINI_MODEL}),
    )
}

async fn credential_history(
    pool: &PgPool,
    who: &Identity,
    req: &Value,
    restore: bool,
) -> Result<Value> {
    who.allow(Role::Administrator)?;
    ensure!(
        crate::secret_store::configured(),
        "Protected credential store is unavailable"
    );
    let purpose = required(req, "key")?;
    ensure!(
        runtime_config::is_credential(purpose) && purpose != "RED_LETTER_OPENROUTER_KEY",
        "Unknown or retired credential purpose"
    );
    if !restore {
        let rows: Vec<Value> = sqlx::query_scalar(
            "SELECT to_jsonb(v) || jsonb_build_object('active',a.version=v.version)
            FROM credential_versions v LEFT JOIN credential_active a ON a.purpose=v.purpose
            WHERE v.purpose=$1 ORDER BY v.created_at DESC LIMIT 50",
        )
        .bind(purpose)
        .fetch_all(pool)
        .await?;
        return Ok(json!(rows));
    }
    let version = required(req, "version")?;
    let origin: String = sqlx::query_scalar(
        "SELECT origin FROM credential_versions WHERE purpose=$1 AND version=$2",
    )
    .bind(purpose)
    .bind(version)
    .fetch_optional(pool)
    .await?
    .context("Unknown credential version")?;
    ensure!(
        runtime_config::credential_origin(&origin)? == origin,
        "Unbound legacy credentials must be re-entered and verified"
    );
    let value = crate::secret_store::read_version(purpose, version)?;
    let expected_endpoint = match purpose {
        model::GEMINI_KEY => model::GEMINI_URL.to_owned(),
        _ => configured_endpoint(&mut *pool.acquire().await?, purpose).await?,
    };
    ensure!(
        runtime_config::credential_origin(&expected_endpoint)? == origin,
        "Credential destination does not match its bound origin"
    );
    match purpose {
        model::GEMINI_KEY => {
            validate_fixed_key(purpose, &value)?;
            verify_fixed_key(purpose, &value).await?;
        }
        _ => verify_custom_key(&value, &expected_endpoint).await?,
    }
    let mut tx = pool.begin().await?;
    lock_admin(&mut tx, false).await?;
    if !matches!(purpose, model::GEMINI_KEY) {
        ensure!(
            configured_endpoint(&mut tx, purpose).await? == expected_endpoint,
            "Endpoint changed during verification. Retry the credential update"
        );
    }
    let previous = crate::secret_store::active(&mut tx, purpose)
        .await?
        .and_then(|r| r.0);
    ensure!(
        sqlx::query(
            "UPDATE credential_active SET version=$2,updated_at=now() WHERE purpose=$1
        AND EXISTS(SELECT 1 FROM credential_versions WHERE purpose=$1 AND version=$2)"
        )
        .bind(purpose)
        .bind(version)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1,
        "Unknown credential version"
    );
    sqlx::query("UPDATE credential_versions SET verified_at=now() WHERE purpose=$1 AND version=$2")
        .bind(purpose)
        .bind(version)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        who,
        "credential_rollback",
        purpose,
        json!({"version":previous}),
        json!({"version":version}),
    )
    .await?;
    tx.commit().await?;
    Ok(json!({"restored":true,"version":version}))
}

async fn list_feeds(pool: &PgPool) -> Result<Value> {
    let mut db = pool.acquire().await?;
    let overrides = runtime_config::overrides(&mut db).await?;
    let mut feeds =
        runtime_config::merge_registry(&runtime_config::base_registry()?, &overrides, true)?;
    let health: BTreeMap<String, Value> = sqlx::query_as::<_, (String, Value)>(
        "SELECT h.source_id,(to_jsonb(h)-'etag'-'last_modified') ||
          jsonb_build_object('next_poll_at',coalesce(j.due_at,h.next_poll_at),'lease_until',j.lease_until)
          FROM feed_health h LEFT JOIN feed_poll_jobs j ON j.source_id=h.source_id AND j.feed_url=h.feed_url",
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
    lock_admin(&mut tx, true).await?;
    let base = runtime_config::base_registry()?;
    let mut overrides = runtime_config::overrides(&mut tx).await?;
    let mut previous = runtime_config::merge_registry(&base, &overrides, true)?
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned();
    if let Some(ref mut previous) = previous {
        previous["override"] = json!(overrides.iter().any(|(key, _, _)| key == id));
    }
    if action == "feed_create" {
        ensure!(previous.is_none(), "Feed ID already exists");
    }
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
    let projection = match table {
        "report_embeddings" => "to_jsonb(t)-'embedding'",
        "newsroom_jobs" | "ops_admin_operations" | "feed_poll_jobs" | "feed_poll_attempts" => {
            "to_jsonb(t)-'lease_token'"
        }
        _ => "to_jsonb(t)",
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
    let full = active
        .iter()
        .filter(|e| {
            e["body_retrieval_allowed"] == true
                && e["body_model_allowed"] == true
                && e["article_evidence_allowed"] == true
        })
        .count();
    let brief = active
        .iter()
        .filter(|e| {
            e["feed_brief_allowed"] == true
                && !(e["body_retrieval_allowed"] == true
                    && e["body_model_allowed"] == true
                    && e["article_evidence_allowed"] == true)
        })
        .count();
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
        "analytics_dump" => {
            let hours = match req.get("hours") {
                Some(value) => value.as_i64().context("Expected integer hours")?,
                None => 168,
            };
            let mut report = crate::diagnostics::report(pool, hours).await?;
            let flags: std::collections::HashMap<String, Value> = sqlx::query_as(
                "SELECT key,value FROM admin_settings WHERE key LIKE 'RED_LETTER_%_PAUSED'",
            )
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();
            for stage in ["POLL", "EMBEDDING", "MODEL", "EDITOR", "WRITER", "VALIDATOR", "EDITION"] {
                let key = format!("RED_LETTER_{stage}_PAUSED");
                let paused = flags.get(&key).and_then(Value::as_bool)
                    .unwrap_or_else(|| env::var(&key).as_deref() == Ok("true"));
                report["paused"][stage] = json!(paused);
                if paused && let Some(issues) = report["issues"].as_array_mut() {
                    issues.push(json!(format!("{}_paused", stage.to_lowercase())));
                }
            }
            let mut db = pool.acquire().await?;
            let profile = configured_value(&mut db, "RED_LETTER_MODEL_PROFILE").await?;
            let mode = configured_value(&mut db, "RED_LETTER_NEWSROOM_MODE").await?;
            let free = matches!(profile.as_deref(), Some("gemini-free" | "openrouter-gemini-free" | "openrouter-nemotron-free"));
            report["configuration"] = json!({
                "modelProfile": if free { "gemini-free" } else { "custom" },
                "newsroomMode": if mode.as_deref() == Some("publish") { "publish" } else { "shadow" },
                "editorTarget": configured_value(&mut db, "RED_LETTER_EDITOR_TARGET").await?.and_then(|v| v.parse::<u32>().ok()),
                "geminiLiteDailyLimit": configured_value(&mut db, "RED_LETTER_GEMINI_DAILY_CALLS").await?.and_then(|v| v.parse::<u32>().ok()).unwrap_or(480).clamp(1,480),
            });
            if free && crate::secret_store::configured() {
                let configured: bool = sqlx::query_scalar("SELECT EXISTS(SELECT FROM credential_active WHERE purpose='RED_LETTER_GEMINI_KEY' AND version IS NOT NULL)").fetch_one(&mut *db).await?;
                report["configuration"]["geminiCredentialConfigured"] = json!(configured);
                if !configured && let Some(issues) = report["issues"].as_array_mut() {
                    issues.push(json!("gemini_credential_unconfigured"));
                }
            }
            Ok(report)
        }
        "analytics_status" => {
            crate::analytics::status(pool, req["hours"].as_i64().unwrap_or(24)).await
        }
        "analytics_trace" => crate::analytics::trace(pool, required(req, "id")?).await,
        "operation" => {
            who.allow(Role::Editor)?;
            crate::operations::inspect(pool, required(req, "id")?)
                .await?
                .context("Operation not found")
        }
        "edition_explain" => {
            let slot = req["slot"]
                .as_str()
                .map(str::parse::<chrono::DateTime<chrono::Utc>>)
                .transpose()
                .context("Edition slot must be an RFC 3339 timestamp")?;
            let plans: Vec<Value> = sqlx::query_scalar(
                "SELECT to_jsonb(p) FROM (SELECT slot,id,state,detail,updated_at FROM newsroom_edition_plans
                   WHERE ($1::timestamptz IS NULL OR slot=$1) ORDER BY slot DESC LIMIT 4) p")
                .bind(slot).fetch_all(pool).await?;
            let inventory: Vec<Value> = sqlx::query_scalar(
                "SELECT to_jsonb(v) FROM (SELECT edition_slot, status, count(*) AS stories
                   FROM newsroom_assignment_versions x JOIN newsroom_assignments a
                     ON a.id=x.assignment_id AND a.current_version=x.version
                   WHERE ($1::timestamptz IS NULL OR edition_slot=$1)
                     AND edition_slot >= now()-interval '24 hours'
                   GROUP BY edition_slot,status ORDER BY edition_slot DESC,status LIMIT 40) v",
            )
            .bind(slot)
            .fetch_all(pool)
            .await?;
            Ok(json!({"plans":plans,"inventory":inventory}))
        }
        "job_explain" => {
            who.allow(Role::Editor)?;
            let key = required(req, "id")?;
            let result: Option<Value> = sqlx::query_scalar(
                "SELECT jsonb_build_object('job',to_jsonb(j)-'lease_token','assignment',to_jsonb(v)-'evidence',
                  'events',COALESCE((SELECT jsonb_agg(to_jsonb(e) ORDER BY e.id) FROM newsroom_events e
                     WHERE e.job_key=j.key AND e.id IN (SELECT id FROM newsroom_events WHERE job_key=j.key ORDER BY id DESC LIMIT 30)), '[]'::jsonb))
                 FROM newsroom_jobs j JOIN newsroom_assignment_versions v
                  ON v.assignment_id=j.assignment_id AND v.version=j.version WHERE j.key=$1")
                .bind(key).fetch_optional(pool).await?;
            result.context("Job not found")
        }
        "settings" => {
            who.allow(Role::Editor)?;
            settings(pool).await
        }
        "setting_set" | "setting_reset" => {
            set_setting(pool, who, req, action == "setting_reset").await
        }
        "gemini_configure" => configure_provider(pool, who, req, model::GEMINI_KEY).await,
        "gemini_verify" => verify_provider(pool, who, model::GEMINI_KEY).await,
        "credential_history" | "credential_rollback" => {
            credential_history(pool, who, req, action == "credential_rollback").await
        }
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
            sqlx::query("UPDATE feed_poll_jobs SET due_at=now(),updated_at=now() WHERE source_id=$1 AND lease_token IS NULL")
                .bind(id).execute(&mut *tx).await?;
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
        "tables" => {
            who.allow(Role::Administrator)?;
            Ok(json!(
                TABLES.iter().map(|(name, _)| name).collect::<Vec<_>>()
            ))
        }
        "table" => {
            who.allow(Role::Administrator)?;
            table_rows(pool, req).await
        }
        "sql" => {
            ensure!(
                !crate::secret_store::configured(),
                "SQL console is disabled with protected credential storage"
            );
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
            let row:Option<(String,i32)>=sqlx::query_as("UPDATE newsroom_jobs j SET state='pending', attempts=0,failure_count=0,first_started_at=NULL,due_at=now(),reason=NULL,updated_at=now() FROM newsroom_assignments a WHERE j.key=$1 AND j.assignment_id=a.id AND j.version=a.current_version AND j.state='held' AND j.reason IS NOT NULL RETURNING j.assignment_id,j.version").bind(key).fetch_optional(&mut *tx).await?;
            let (assignment, version) =
                row.context("Only current jobs held by processing errors can be retried")?;
            sqlx::query("UPDATE newsroom_assignment_versions SET status='commissioned',updated_at=now() WHERE assignment_id=$1 AND version=$2 AND status='held'").bind(assignment).bind(version).execute(&mut *tx).await?;
            audit(&mut tx, who, action, key, json!("held"), json!("pending")).await?;
            tx.commit().await?;
            Ok(json!({"queued":true}))
        }
        "stage_now" | "publish_due" | "poll_all" => {
            who.allow(Role::Administrator)?;
            let kind = match action {
                "stage_now" => "stage",
                "publish_due" => "publish",
                _ => "poll",
            };
            let mut tx = pool.begin().await?;
            let id = crate::operations::request(&mut tx, kind, &who.label).await?;
            audit(
                &mut tx,
                who,
                action,
                &id,
                Value::Null,
                json!({"state":"pending"}),
            )
            .await?;
            tx.commit().await?;
            Ok(json!({"operationId":id,"state":"pending"}))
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
    fn custom_verification_uses_the_bound_origin_and_never_accepts_url_secrets() {
        assert_eq!(
            custom_metadata_url("https://api.example.test/v1/chat/completions")
                .unwrap()
                .as_str(),
            "https://api.example.test/v1/models"
        );
        assert_eq!(
            custom_metadata_url("https://api.example.test:8443/v1/embeddings")
                .unwrap()
                .as_str(),
            "https://api.example.test:8443/v1/models"
        );
        assert_eq!(
            custom_metadata_url("https://api.example.test/v1")
                .unwrap()
                .as_str(),
            "https://api.example.test/v1/models"
        );
        for endpoint in [
            "http://localhost/v1/embeddings",
            "https://user@api.example.test/v1/embeddings",
            "https://api.example.test/v1/embeddings?token=fixture",
        ] {
            assert!(custom_metadata_url(endpoint).is_err());
        }
    }

    #[test]
    fn fixed_keys_are_validated_without_accepting_cross_provider_values() {
        let gemini = "gemini-fixture-012345678901234567890123456789";
        assert!(validate_fixed_key(model::GEMINI_KEY, gemini).is_ok());
        assert!(validate_fixed_key(model::GEMINI_KEY, "bad\\nkey").is_err());
    }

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
