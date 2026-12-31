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
    secrets: BTreeMap<String, String>,
    registry: Option<Value>,
    available: bool,
}
static SNAPSHOT: OnceLock<RwLock<Snapshot>> = OnceLock::new();
fn cache() -> &'static RwLock<Snapshot> {
    SNAPSHOT.get_or_init(|| RwLock::new(Snapshot::default()))
}

impl Snapshot {
    fn setting(&self, key: &str) -> Option<String> {
        if !self.available && self.registry.is_some() && key == "RED_LETTER_NEWSROOM_MODE" {
            return Some("shadow".into());
        }
        self.secrets.get(key).cloned()
            .or_else(|| self.settings.get(key).map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())))
            .or_else(|| env::var(key).ok())
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    }
}

pub fn setting(key: &str) -> Option<String> {
    cache().read().unwrap().setting(key)
}

pub fn read_settings<T>(read: impl FnOnce(&dyn Fn(&str) -> Option<String>) -> T) -> T {
    let snapshot = cache().read().unwrap();
    read(&|key| snapshot.setting(key))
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
    let secrets: Vec<(String, String)> = if include_secrets {
        sqlx::query_as("SELECT key,value FROM admin_secrets")
            .fetch_all(&mut *tx)
            .await?
    } else {
        Vec::new()
    };
    let registry = merge_registry(&base_registry()?, &overrides(&mut tx).await?, false)?;
    tx.commit().await?;
    *cache().write().unwrap() = Snapshot {
        settings: settings.into_iter().collect(),
        secrets: secrets.into_iter().collect(),
        registry: Some(registry),
        available: true,
    };
    Ok(())
}

pub async fn initialize(pool: &PgPool, include_secrets: bool, continuous: bool) -> Result<()> {
    refresh(pool, include_secrets)
        .await
        .context("Load live administration configuration")?;
    if continuous {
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
    }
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
