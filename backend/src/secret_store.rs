//! Versioned, permission-protected credential files. Database rows contain
//! references only. The host and container root remain trusted.
use crate::runtime_config;
use anyhow::{Context, Result, ensure};
use sqlx::{PgConnection, PgPool};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

pub fn configured() -> bool {
    env::var_os("RED_LETTER_CREDENTIAL_STORE").is_some()
}

fn path(purpose: &str, version: &str) -> Result<PathBuf> {
    ensure!(
        runtime_config::is_credential(purpose),
        "Unknown credential purpose"
    );
    ensure!(
        version.len() == 64
            && version
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "Invalid credential version"
    );
    Ok(PathBuf::from(
        env::var_os("RED_LETTER_CREDENTIAL_STORE").context("Credential store is unavailable")?,
    )
    .join(format!("{purpose}.{version}")))
}

pub fn new_version() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("Could not generate credential version"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn write_version(purpose: &str, version: &str, value: &str) -> Result<()> {
    ensure!(
        !value.trim().is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control),
        "Invalid credential"
    );
    let path = path(purpose, version)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o440);
    let mut file = options
        .open(&path)
        .context("Create protected credential version")?;
    file.write_all(value.as_bytes())
        .context("Write protected credential version")?;
    file.sync_all()
        .context("Sync protected credential version")?;
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?
            .sync_all()
            .context("Sync credential store")?;
    }
    Ok(())
}

pub fn read_version(purpose: &str, version: &str) -> Result<String> {
    let path = path(purpose, version)?;
    let meta = fs::symlink_metadata(&path).context("Credential version is unavailable")?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink(),
        "Invalid credential file"
    );
    #[cfg(unix)]
    ensure!(
        meta.permissions().mode() & 0o337 == 0,
        "Credential file permissions are too broad"
    );
    let mut value = String::new();
    fs::File::open(path)?
        .take(4097)
        .read_to_string(&mut value)?;
    ensure!(
        !value.trim().is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control),
        "Invalid credential file"
    );
    Ok(value)
}

pub async fn active(
    db: &mut PgConnection,
    purpose: &str,
) -> Result<
    Option<(
        Option<String>,
        Option<String>,
        Option<chrono::DateTime<chrono::Utc>>,
    )>,
> {
    Ok(sqlx::query_as("SELECT a.version,v.origin,v.verified_at FROM credential_active a
        LEFT JOIN credential_versions v ON v.purpose=a.purpose AND v.version=a.version WHERE a.purpose=$1")
        .bind(purpose).fetch_optional(db).await?)
}

// Caller holds the admin advisory lock. Version files are immutable. A failed
// transaction can leave an unreferenced file, which is safe to clean up later.
pub async fn activate(
    db: &mut PgConnection,
    purpose: &str,
    value: Option<&str>,
    origin: Option<&str>,
    verified: bool,
) -> Result<()> {
    ensure!(
        runtime_config::is_credential(purpose),
        "Unknown credential purpose"
    );
    let version = if let Some(value) = value {
        let origin = origin.context("Credential origin is required")?;
        ensure!(
            runtime_config::credential_origin(origin)? == origin,
            "Invalid credential origin"
        );
        let version = new_version()?;
        write_version(purpose, &version, value)?;
        sqlx::query(
            "INSERT INTO credential_versions(purpose,version,origin,verified_at)
            VALUES($1,$2,$3,CASE WHEN $4 THEN now() ELSE NULL END)",
        )
        .bind(purpose)
        .bind(&version)
        .bind(origin)
        .bind(verified)
        .execute(&mut *db)
        .await?;
        Some(version)
    } else {
        None
    };
    sqlx::query(
        "INSERT INTO credential_active(purpose,version) VALUES($1,$2)
        ON CONFLICT(purpose) DO UPDATE SET version=excluded.version,updated_at=now()",
    )
    .bind(purpose)
    .bind(version)
    .execute(db)
    .await?;
    Ok(())
}

// Run only with the migration owner's connection. Legacy rows are retained
// unchanged for the compatibility window. Unbound custom keys are skipped.
pub async fn migrate(pool: &PgPool) -> Result<serde_json::Value> {
    ensure!(configured(), "Credential store is not configured");
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(20541030)")
        .execute(&mut *tx)
        .await?;
    let rows: Vec<(String, Option<String>, Option<String>, bool)> =
        sqlx::query_as("SELECT key,value,origin,verified_at IS NOT NULL FROM admin_secrets")
            .fetch_all(&mut *tx)
            .await?;
    let (mut copied, mut skipped) = (0, 0);
    for (purpose, value, origin, verified) in rows {
        ensure!(
            runtime_config::is_credential(&purpose),
            "Unsupported legacy credential purpose. Resolve it privately before migration"
        );
        let current = active(&mut tx, &purpose).await?;
        if let Some(value) = value.as_deref().filter(|s| !s.is_empty()) {
            let valid_origin = origin.as_deref().filter(|o| {
                runtime_config::credential_origin(o).is_ok_and(|normalized| normalized == *o)
            });
            if current.is_none() && valid_origin.is_some() {
                activate(&mut tx, &purpose, Some(value), valid_origin, verified).await?;
                copied += 1;
            } else {
                // Preserve unbound or superseded values without making them active.
                let version = new_version()?;
                write_version(&purpose, &version, value)?;
                sqlx::query(
                    "INSERT INTO credential_versions(purpose,version,origin) VALUES($1,$2,$3)",
                )
                .bind(&purpose)
                .bind(&version)
                .bind(valid_origin.unwrap_or("unbound"))
                .execute(&mut *tx)
                .await?;
                if current.is_none() {
                    activate(&mut tx, &purpose, None, None, false).await?;
                }
                if valid_origin.is_none() {
                    skipped += 1;
                } else {
                    copied += 1;
                }
            }
            // Preserve a non-null tombstone for the compatibility schema.
            sqlx::query("UPDATE admin_secrets SET value='',origin=NULL,verified_at=NULL,updated_at=now() WHERE key=$1")
                .bind(&purpose).execute(&mut *tx).await?;
        } else if current.is_none() {
            activate(&mut tx, &purpose, None, None, false).await?;
        }
    }
    // Environment-only legacy keys are imported once with their configured origin.
    for purpose in [
        "RED_LETTER_OPENROUTER_KEY",
        "RED_LETTER_GEMINI_KEY",
        "RED_LETTER_EMBEDDING_KEY",
        "RED_LETTER_SYNTHESIS_KEY",
        "RED_LETTER_EDITOR_KEY",
        "RED_LETTER_WRITER_KEY",
        "RED_LETTER_VALIDATOR_KEY",
        "RED_LETTER_EDITION_KEY",
    ] {
        if active(&mut tx, purpose).await?.is_some() {
            continue;
        }
        // A legacy row, including an unbound one, takes precedence over env.
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM admin_secrets WHERE key=$1)")
                .bind(purpose)
                .fetch_one(&mut *tx)
                .await?;
        if exists {
            continue;
        }
        if let Ok(value) = env::var(purpose) {
            if value.trim().is_empty() {
                continue;
            }
            if let Some(origin) = runtime_config::environment_credential_origin(purpose) {
                activate(&mut tx, purpose, Some(&value), Some(&origin), false).await?;
                copied += 1;
            } else {
                skipped += 1;
            }
        }
    }
    tx.commit().await?;
    Ok(serde_json::json!({"copied":copied,"skipped":skipped}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_reject_untrusted_names() {
        assert!(path("../secret", &"a".repeat(64)).is_err());
        assert!(path("RED_LETTER_GEMINI_KEY", "../secret").is_err());
    }
}
