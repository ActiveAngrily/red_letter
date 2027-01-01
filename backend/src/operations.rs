//! Durable requests from the operator console. Effects use existing domain gates.
use crate::{discovery, newsroom, publication};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};

pub async fn request(db: &mut PgConnection, kind: &str, actor: &str) -> Result<String> {
    ensure!(
        matches!(kind, "poll" | "stage" | "publish"),
        "Unknown operation"
    );
    Ok(sqlx::query_scalar(
        "INSERT INTO ops_admin_operations(kind,actor) VALUES($1,$2) RETURNING id::text",
    )
    .bind(kind)
    .bind(actor)
    .fetch_one(db)
    .await?)
}

pub async fn inspect(pool: &PgPool, id: &str) -> Result<Option<Value>> {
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
        "Invalid operation ID"
    );
    Ok(sqlx::query_scalar(
        "SELECT to_jsonb(o)-'lease_token' FROM ops_admin_operations o WHERE id=$1::uuid",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?)
}

pub async fn tick(pool: &PgPool) -> Result<()> {
    // An expired final attempt is terminal, even if its worker died mid-operation.
    sqlx::query(
        "UPDATE ops_admin_operations SET state='failed',finished_at=clock_timestamp(),
        lease_token=NULL,lease_until=NULL,result='{\"reason\":\"lease_expired\"}'::jsonb
        WHERE state='running' AND lease_until < now() AND attempts>=3",
    )
    .execute(pool)
    .await?;
    let token = format!(
        "{:032x}",
        u128::from_be_bytes({
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes)
                .map_err(|_| anyhow::anyhow!("Cannot generate lease token"))?;
            bytes
        })
    );
    let item: Option<(String, String)> = sqlx::query_as(
        "WITH next AS (SELECT id FROM ops_admin_operations WHERE attempts<3 AND
           (state='pending' OR (state='running' AND lease_until<now()))
           ORDER BY requested_at FOR UPDATE SKIP LOCKED LIMIT 1)
         UPDATE ops_admin_operations o SET state='running',attempts=attempts+1,
           lease_token=$1,lease_until=now()+interval '30 minutes' FROM next
         WHERE o.id=next.id RETURNING o.id::text,o.kind",
    )
    .bind(&token)
    .fetch_optional(pool)
    .await?;
    let Some((id, kind)) = item else {
        return Ok(());
    };
    let work = async {
        match kind.as_str() {
            "poll" => discovery::poll(pool, true).await,
            "stage" => newsroom::stage(pool, true, false).await,
            "publish" => publication::activate_staged(pool)
                .await
                .map(|published| json!({"published":published}))
                .map_err(|error| anyhow::anyhow!("Publication held: {}", error.1["message"])),
            _ => unreachable!(),
        }
    };
    tokio::pin!(work);
    let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(30));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await;
    let result: Result<Value> = loop {
        tokio::select! {
            result = &mut work => break result,
            _ = heartbeat.tick() => {
                let changed = sqlx::query("UPDATE ops_admin_operations
                    SET lease_until=clock_timestamp()+interval '30 minutes'
                    WHERE id=$1::uuid AND lease_token=$2 AND state='running'
                      AND lease_until>clock_timestamp()")
                    .bind(&id).bind(&token).execute(pool).await?.rows_affected();
                ensure!(changed == 1, "Operator operation lease expired");
            }
        }
    };
    // Persist only bounded operational outcomes. Detailed domain records remain
    // in their canonical tables, and errors can contain provider/source data.
    let (state, detail) = match result {
        Ok(value) if value.to_string().len() <= 131072 => ("succeeded", value),
        Ok(_) => ("succeeded", json!({"reason":"result_omitted"})),
        Err(_) => ("failed", json!({"reason":"operation_failed"})),
    };
    let updated = sqlx::query(
        "UPDATE ops_admin_operations SET state=$3,finished_at=clock_timestamp(),
        result=$4,lease_token=NULL,lease_until=NULL
        WHERE id=$1::uuid AND lease_token=$2 AND state='running' AND lease_until>=now()",
    )
    .bind(id)
    .bind(token)
    .bind(state)
    .bind(detail)
    .execute(pool)
    .await?
    .rows_affected();
    ensure!(updated == 1, "Operation lease expired");
    Ok(())
}

pub async fn run(pool: PgPool) -> Result<()> {
    loop {
        if tick(&pool).await.is_err() {
            eprintln!("Operator operation processing failed");
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}
