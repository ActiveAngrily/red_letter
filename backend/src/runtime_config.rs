//! Live configuration shared by the worker, scheduler, publisher and reader.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use std::{
    collections::BTreeMap,
    env,
    io::Read,
    sync::{OnceLock, RwLock},
    time::Duration,
};

#[derive(Default)]
struct Snapshot {
    settings: BTreeMap<String, Value>,
    secrets: BTreeMap<String, StoredCredential>,
    allow_credentials: bool,
    store_only: bool,
    registry: Option<Value>,
    available: bool,
}

// The key identifies the permitted consumer. The origin identifies the only
// destination to which the credential may be sent. A null value masks the
// corresponding environment variable, including after a process restart.
struct StoredCredential {
    value: Option<String>,
    origin: Option<String>,
}

pub enum Credential {
    Absent,
    Unset,
    Bound(String),
}

impl Credential {
    pub fn into_option(self) -> Option<String> {
        match self {
            Self::Bound(value) => Some(value),
            Self::Absent | Self::Unset => None,
        }
    }
}

pub fn is_credential(key: &str) -> bool {
    matches!(
        key,
        "RED_LETTER_OPENROUTER_KEY"
            | "RED_LETTER_GEMINI_KEY"
            | "RED_LETTER_EMBEDDING_KEY"
            | "RED_LETTER_SYNTHESIS_KEY"
            | "RED_LETTER_EDITOR_KEY"
            | "RED_LETTER_WRITER_KEY"
            | "RED_LETTER_VALIDATOR_KEY"
            | "RED_LETTER_EDITION_KEY"
    )
}

/// Return the normalized HTTPS origin, including any non-default port.
pub fn credential_origin(endpoint: &str) -> Result<String> {
    let url = url::Url::parse(endpoint).context("Invalid credential destination")?;
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Credential destination must use HTTPS without credentials, query or fragment"
    );
    Ok(url.origin().ascii_serialization())
}

fn fixed_origin(key: &str) -> Option<&'static str> {
    match key {
        "RED_LETTER_OPENROUTER_KEY" => Some("https://openrouter.ai"),
        "RED_LETTER_GEMINI_KEY" => Some("https://generativelanguage.googleapis.com"),
        _ => None,
    }
}

/// Environment credentials are bound to their matching environment URL.
/// A database URL override can never silently redirect an environment key.
pub fn environment_credential_origin(key: &str) -> Option<String> {
    if let Some(origin) = fixed_origin(key) {
        return Some(origin.to_owned());
    }
    if !is_credential(key) {
        return None;
    }
    let url_key = format!("{}_URL", key.strip_suffix("_KEY")?);
    let endpoint = env::var(&url_key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            if matches!(
                key,
                "RED_LETTER_EDITOR_KEY"
                    | "RED_LETTER_WRITER_KEY"
                    | "RED_LETTER_VALIDATOR_KEY"
                    | "RED_LETTER_EDITION_KEY"
            ) {
                env::var("RED_LETTER_SYNTHESIS_URL").ok()
            } else {
                None
            }
        })?;
    credential_origin(endpoint.trim()).ok()
}

fn resolve_credential(
    key: &str,
    endpoint: &str,
    stored: Option<&StoredCredential>,
    environment: Option<(String, Option<String>)>,
) -> Result<Credential> {
    ensure!(is_credential(key), "Unknown credential purpose");
    let (value, origin) = match stored {
        Some(record) => match &record.value {
            Some(value) if value.trim().is_empty() => return Ok(Credential::Unset),
            Some(value) => (value.clone(), record.origin.clone()),
            None => return Ok(Credential::Unset),
        },
        None => match environment {
            Some(pair) => pair,
            None => return Ok(Credential::Absent),
        },
    };
    let origin = origin
        .context("Credential has no verified destination. Re-enter it for the intended endpoint")?;
    ensure!(
        credential_origin(endpoint)? == origin,
        "Credential destination does not match its bound origin"
    );
    ensure!(
        !value.trim().is_empty() && !value.chars().any(char::is_control),
        "Invalid credential"
    );
    Ok(Credential::Bound(value))
}
static SNAPSHOT: OnceLock<RwLock<Snapshot>> = OnceLock::new();
fn cache() -> &'static RwLock<Snapshot> {
    SNAPSHOT.get_or_init(|| RwLock::new(Snapshot::default()))
}

// A stored empty value masks the environment just as a nonempty value does.
pub fn setting_value(stored: Option<&Value>, environment: impl FnOnce() -> Option<String>) -> Option<String> {
    stored
        .map(|value| value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string()))
        .or_else(environment)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

impl Snapshot {
    fn setting(&self, key: &str) -> Option<String> {
        if !self.available && self.registry.is_some() && key == "RED_LETTER_NEWSROOM_MODE" {
            return Some("shadow".into());
        }
        if is_credential(key) {
            return None;
        }
        setting_value(self.settings.get(key), || env::var(key).ok())
    }

    fn credential(&self, key: &str, endpoint: &str) -> Result<Credential> {
        if !self.allow_credentials {
            return Ok(Credential::Absent);
        }
        let environment = if self.store_only || self.secrets.contains_key(key) {
            None
        } else {
            env::var(key)
                .ok()
                .map(|value| (value, environment_credential_origin(key)))
                .filter(|(value, _)| !value.trim().is_empty())
        };
        resolve_credential(key, endpoint, self.secrets.get(key), environment)
    }
}

pub fn setting(key: &str) -> Option<String> {
    cache().read().unwrap().setting(key)
}

pub fn read_settings<T>(read: impl FnOnce(&dyn Fn(&str) -> Option<String>) -> T) -> T {
    let snapshot = cache().read().unwrap();
    read(&|key| snapshot.setting(key))
}

/// Read configuration and its bound credentials from one consistent snapshot.
pub fn read_provider_settings<T>(
    read: impl FnOnce(&dyn Fn(&str) -> Option<String>, &dyn Fn(&str, &str) -> Result<Credential>) -> T,
) -> T {
    let snapshot = cache().read().unwrap();
    read(&|key| snapshot.setting(key), &|key, endpoint| {
        snapshot.credential(key, endpoint)
    })
}

pub fn custom_settings() -> Value {
    let snapshot = cache().read().unwrap();
    json!(
        snapshot
            .settings
            .iter()
            .filter(|(k, _)| k.starts_with("custom."))
            .collect::<BTreeMap<_, _>>()
    )
}

pub fn base_registry() -> Result<Value> {
    let mut content = String::new();
    if let Some(path) = env::var_os("RED_LETTER_FEED_REGISTRY") {
        std::fs::File::open(path)
            .context("Open configured feed registry")?
            .take(1024 * 1024 + 1)
            .read_to_string(&mut content)?;
        ensure!(content.len() <= 1024 * 1024, "Feed registry exceeds 1 MiB");
    } else {
        content = include_str!("../config/feeds/default.json").to_owned();
    }
    Ok(serde_json::from_str(&content)?)
}

pub type Overrides = Vec<(String, Value, bool)>;
pub fn merge_registry(
    base: &Value,
    overrides: &Overrides,
    include_disabled: bool,
) -> Result<Value> {
    let mut entries = BTreeMap::new();
    for entry in base.as_array().context("Feed registry must be an array")? {
        let id = entry["id"].as_str().context("Missing source ID")?;
        entries.insert(id.to_owned(), (entry.clone(), true));
    }
    for (id, entry, enabled) in overrides {
        ensure!(entry["id"] == *id, "Feed override ID mismatch");
        entries.insert(id.clone(), (entry.clone(), *enabled));
    }
    let rows: Vec<Value> = entries
        .into_values()
        .filter_map(|(mut entry, enabled)| {
            if include_disabled {
                entry["enabled"] = json!(enabled);
                Some(entry)
            } else if enabled {
                Some(entry)
            } else {
                None
            }
        })
        .collect();
    Ok(json!(rows))
}

pub async fn overrides(db: &mut PgConnection) -> Result<Overrides> {
    Ok(sqlx::query_as(
        "SELECT source_id,entry,enabled FROM admin_feed_overrides ORDER BY source_id",
    )
    .fetch_all(db)
    .await?)
}

pub fn registry() -> Result<Value> {
    let snapshot = cache().read().unwrap();
    match &snapshot.registry {
        Some(registry) if snapshot.available => Ok(registry.clone()),
        Some(_) => anyhow::bail!("Live configuration is temporarily unavailable"),
        None => base_registry(),
    }
}

pub async fn refresh(pool: &PgPool, include_secrets: bool) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let settings: Vec<(String, Value)> = sqlx::query_as("SELECT key,value FROM admin_settings")
        .fetch_all(&mut *tx)
        .await?;
    let store_only = crate::secret_store::configured();
    let secrets: Vec<(String, Option<String>, Option<String>)> = if include_secrets && store_only {
        let refs: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT a.purpose,a.version,v.origin FROM credential_active a LEFT JOIN credential_versions v ON v.purpose=a.purpose AND v.version=a.version")
            .fetch_all(&mut *tx).await?;
        refs.into_iter()
            .map(|(purpose, version, origin)| {
                let value = version
                    .as_deref()
                    .map(|v| crate::secret_store::read_version(&purpose, v))
                    .transpose()?;
                Ok((purpose, value, origin))
            })
            .collect::<Result<Vec<_>>>()?
    } else if include_secrets {
        sqlx::query_as("SELECT key,value,origin FROM admin_secrets")
            .fetch_all(&mut *tx)
            .await?
    } else {
        Vec::new()
    };
    let registry = merge_registry(&base_registry()?, &overrides(&mut tx).await?, false)?;
    tx.commit().await?;
    *cache().write().unwrap() = Snapshot {
        settings: settings.into_iter().collect(),
        secrets: secrets
            .into_iter()
            .map(|(key, value, origin)| (key, StoredCredential { value, origin }))
            .collect(),
        allow_credentials: include_secrets,
        store_only,
        registry: Some(registry),
        available: true,
    };
    Ok(())
}

pub async fn initialize(pool: &PgPool, include_secrets: bool) -> Result<()> {
    refresh(pool, include_secrets)
        .await
        .context("Load live administration configuration")?;
    let pool = pool.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if let Err(error) = refresh(&pool, include_secrets).await {
                cache().write().unwrap().available = false;
                eprintln!("Live configuration refresh failed: {error:#}");
            }
        }
    });
    Ok(())
}

pub fn available() -> bool {
    let snapshot = cache().read().unwrap();
    snapshot.registry.is_none() || snapshot.available
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_settings_mask_the_environment_even_when_empty() {
        assert_eq!(setting_value(None, || Some(" env ".into())).as_deref(), Some("env"));
        assert_eq!(setting_value(Some(&json!("  ")), || Some("env".into())), None);
        assert_eq!(setting_value(Some(&json!(42)), || Some("env".into())).as_deref(), Some("42"));
        let snapshot = Snapshot {
            registry: Some(json!([])),
            settings: [("RED_LETTER_NEWSROOM_MODE".into(), json!("publish"))].into(),
            ..Snapshot::default()
        };
        assert_eq!(snapshot.setting("RED_LETTER_NEWSROOM_MODE").as_deref(), Some("shadow"));
    }

    #[test]
    fn revoked_credentials_do_not_fall_back_to_environment() {
        let revoked = StoredCredential {
            value: Some(String::new()),
            origin: None,
        };
        let resolved = resolve_credential(
            "RED_LETTER_GEMINI_KEY",
            "https://generativelanguage.googleapis.com/v1beta/models",
            Some(&revoked),
            Some((
                "fixture-old-key".into(),
                Some("https://generativelanguage.googleapis.com".into()),
            )),
        );
        assert!(matches!(resolved, Ok(Credential::Unset)));
    }

    #[test]
    fn credential_binding_checks_the_normalized_origin_before_returning_a_key() {
        let stored = StoredCredential {
            value: Some("fixture-key".into()),
            origin: Some("https://api.example.test".into()),
        };
        let key = "RED_LETTER_WRITER_KEY";
        assert!(matches!(
            resolve_credential(
                key,
                "https://api.example.test:443/v1/chat/completions",
                Some(&stored),
                None
            ),
            Ok(Credential::Bound(_))
        ));
        for destination in [
            "https://other.example.test/v1/chat/completions",
            "https://api.example.test:8443/v1/chat/completions",
            "http://api.example.test/v1/chat/completions",
            "https://api.example.test@other.example.test/v1",
            "https://api.example.test/v1?key=value",
        ] {
            assert!(resolve_credential(key, destination, Some(&stored), None).is_err());
        }
    }

    #[test]
    fn unset_and_legacy_credentials_never_fall_back_to_environment() {
        let key = "RED_LETTER_WRITER_KEY";
        let endpoint = "https://api.example.test/v1/chat/completions";
        let environment = || {
            Some((
                "old-fixture-key".into(),
                Some("https://api.example.test".into()),
            ))
        };
        let unset = StoredCredential {
            value: None,
            origin: None,
        };
        assert!(matches!(
            resolve_credential(key, endpoint, Some(&unset), environment()),
            Ok(Credential::Unset)
        ));
        let legacy = StoredCredential {
            value: Some("legacy-fixture-key".into()),
            origin: None,
        };
        assert!(resolve_credential(key, endpoint, Some(&legacy), environment()).is_err());
        assert!(
            resolve_credential(key, endpoint, None, Some(("fixture-key".into(), None))).is_err()
        );
        assert!(matches!(
            resolve_credential(key, endpoint, None, environment()),
            Ok(Credential::Bound(_))
        ));
        assert!(matches!(
            resolve_credential(key, endpoint, None, None),
            Ok(Credential::Absent)
        ));
    }

    #[test]
    fn fixed_credentials_are_bound_to_their_provider_origins() {
        let env = Some((
            "fixture-key".into(),
            fixed_origin("RED_LETTER_OPENROUTER_KEY").map(str::to_owned),
        ));
        assert!(
            resolve_credential(
                "RED_LETTER_OPENROUTER_KEY",
                "https://generativelanguage.googleapis.com/v1beta",
                None,
                env
            )
            .is_err()
        );
        assert!(
            resolve_credential("NOT_A_CREDENTIAL", "https://api.example.test", None, None).is_err()
        );
    }

    #[test]
    fn overrides_preserve_other_default_feeds_and_disabled_entries() {
        let base = json!([{"id":"one","url":"original"},{"id":"two"}]);
        let overrides = vec![
            ("one".into(), json!({"id":"one","url":"edited"}), false),
            ("three".into(), json!({"id":"three"}), true),
        ];
        assert_eq!(
            merge_registry(&base, &overrides, false).unwrap(),
            json!([{"id":"three"},{"id":"two"}])
        );
        assert_eq!(
            merge_registry(&base, &overrides, true).unwrap()[0]["enabled"],
            false
        );
    }
}
