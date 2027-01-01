//! A single read-only snapshot. Only project approved dimensions in the SQL,
//! never raw rows, request bodies, URLs, provider responses, or freeform errors.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sqlx::PgPool;

pub async fn report(pool: &PgPool, hours: i64) -> Result<Value> {
    ensure!(
        (1..=720).contains(&hours),
        "Diagnostic window must be between 1 and 720 hours"
    );
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SET LOCAL statement_timeout = '12s'")
        .execute(&mut *tx)
        .await?;
    let base = crate::runtime_config::base_registry()?;
    let overrides = crate::runtime_config::overrides(&mut tx).await?;
    let registry = crate::runtime_config::merge_registry(&base, &overrides, false)?;
    let active: Vec<Value> = registry.as_array().context("Invalid active registry")?
        .iter().map(|entry| json!({"id":entry["id"],"url":entry["url"]})).collect();
    // Only identifiers from the checked-in production registry are exported.
    // Custom identifiers and all feed URLs remain in the private Sources view.
    let public: Value = serde_json::from_str(include_str!("../config/feeds/production.json"))?;
    let public_ids: Vec<&str> = public.as_array().context("Invalid built-in registry")?
        .iter().filter_map(|entry| entry["id"].as_str()).collect();
    let result = sqlx::query_scalar(include_str!("diagnostics.sql"))
        .bind(hours as i32)
        .bind(json!(active))
        .bind(public_ids)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result)
}
