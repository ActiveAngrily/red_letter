use crate::{ApiResult, Problem, SECTIONS, publication::{self, PreviewSelection}, slot, timestamp, utc};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use std::collections::HashMap;

pub fn router(pool: PgPool) -> Router {
    Router::new()
        .route("/v1/editions/current", get(edition))
        .route("/v1/sections/{section}", get(section))
        .route("/v1/articles/{identifier}", get(article))
        .route("/v1/live/{identifier}", get(live))
        .route("/v1/catch-up", get(catch_up))
        .with_state(pool.clone())
        .merge(crate::retrieval::media_router(pool))
}

/// This router is served exclusively on the staging container's loopback port.
pub(crate) fn preview_router(pool: PgPool) -> Router {
    Router::new()
        .route("/v1/editions/current", get(preview_edition))
        .route("/v1/sections/{section}", get(preview_section))
        .route("/v1/articles/{identifier}", get(preview_article))
        .route("/v1/live/{identifier}", get(live))
        .route("/v1/catch-up", get(catch_up))
        .route("/v1/media/{asset_id}", get(crate::retrieval::preview_media))
        .with_state(pool)
}

async fn snapshot(pool: &PgPool) -> ApiResult<Transaction<'_, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub fn valid_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    id.len() <= 128
        && bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub async fn articles(db: &mut PgConnection, ids: &[String]) -> ApiResult<HashMap<String, Value>> {
    let rows = sqlx::query_as::<_, (String, Value)>(
        "SELECT id, content FROM articles WHERE id = ANY($1) AND withdrawal IS NULL",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().collect())
}

pub fn ids(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn card(context: &Value) -> Value {
    let mut result = serde_json::Map::new();
    for key in ["id", "headline", "kind", "publishedAt", "summary", "image", "sectionSlugs"] {
        result.insert(key.into(), context[key].clone());
    }
    Value::Object(result)
}

fn edition_response(
    all_groups: &Value,
    records: &HashMap<String, Value>,
    section: Option<String>,
    mut response: Value,
) -> ApiResult {
    let mut grouped = serde_json::Map::new();
    for (name, group_list) in all_groups.as_object().into_iter().flatten()
        .filter(|(name, _)| section.as_ref().is_none_or(|key| key == *name)) {
        let mut seen = std::collections::HashSet::new();
        let mut coverage = Vec::new();
        let public: Vec<_> = group_list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|group| {
                let cards: Vec<_> = ids(&group["articleIds"])
                    .iter()
                    .filter_map(|id| records.get(id))
                    .filter(|article| name == "frontpage" || ids(&article["sectionSlugs"]).contains(name))
                    .filter(|article| {
                        let signature = crate::coverage::Coverage::new(article);
                        if !seen.insert(article["id"].as_str().unwrap_or("").to_owned())
                            || coverage.iter().any(|other| signature.same_as(other))
                        {
                            return false;
                        }
                        coverage.push(signature);
                        true
                    })
                    .map(card)
                    .collect();
                (!cards.is_empty())
                    .then(|| json!({"id":group["id"],"heading":group["heading"],"articles":cards}))
            })
            .collect();
        grouped.insert(name.clone(), json!(public));
    }
    if let Some(key) = section {
        response["groups"] = grouped.remove(&key).unwrap_or_else(|| json!([]));
        response["section"] = json!(key);
    } else {
        response["groupsBySection"] = Value::Object(grouped);
    }
    Ok(Json(response))
}

fn edition_references(groups: &Value, section: Option<&str>) -> Vec<String> {
    groups
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| section.is_none_or(|key| key == name.as_str()))
        .flat_map(|(_, list)| list.as_array().into_iter().flatten())
        .flat_map(|group| ids(&group["articleIds"]))
        .collect()
}

async fn current(pool: &PgPool, section: Option<String>) -> ApiResult {
    let mut tx = snapshot(pool).await?;
    let row = sqlx::query("SELECT id, scheduled_at, published_at, groups FROM editions ORDER BY scheduled_at DESC LIMIT 1")
        .fetch_optional(&mut *tx).await?
        .ok_or_else(|| Problem::new(StatusCode::SERVICE_UNAVAILABLE, "edition_unavailable",
            "The first complete edition has not published."))?;
    let groups: Value = row.try_get("groups")?;
    let records = articles(&mut tx, &edition_references(&groups, section.as_deref())).await?;
    let scheduled: DateTime<Utc> = row.try_get("scheduled_at")?;
    edition_response(&groups, &records, section, json!({
        "id":row.try_get::<String,_>("id")?,
        "scheduledAt":timestamp(scheduled), "publishedAt":timestamp(row.try_get("published_at")?),
        "isDelayed":scheduled < slot(Utc::now())
    }))
}

async fn preview_current(pool: &PgPool, section: Option<String>) -> ApiResult {
    let Some(preview) = publication::read_staged_preview(pool, PreviewSelection::Edition).await? else {
        return current(pool, section).await;
    };
    let groups = &preview.edition["groupsBySection"];
    let mut tx = snapshot(pool).await?;
    let mut records = articles(&mut tx, &edition_references(groups, section.as_deref())).await?;
    for entry in preview.entries {
        let id = entry.article["id"].as_str().ok_or_else(Problem::invalid)?.to_owned();
        records.insert(id, entry.article);
    }
    if records.is_empty() {
        return current(pool, section).await;
    }
    edition_response(groups, &records, section, json!({
        "id":preview.edition["id"], "scheduledAt":preview.edition["scheduledAt"],
        "publishedAt":timestamp(Utc::now()), "isDelayed":false, "isPreview":true
    }))
}

async fn preview_edition(State(pool): State<PgPool>) -> ApiResult {
    preview_current(&pool, None).await
}

async fn preview_section(State(pool): State<PgPool>, Path(section): Path<String>) -> ApiResult {
    if !SECTIONS[1..].contains(&section.as_str()) {
        return Err(Problem::missing());
    }
    preview_current(&pool, Some(section)).await
}

async fn preview_article(State(pool): State<PgPool>, Path(id): Path<String>) -> ApiResult {
    if !valid_id(&id) {
        return Err(Problem::invalid());
    }
    if let Some(preview) = publication::read_staged_preview(&pool, PreviewSelection::Article(&id)).await? {
        if let Some(entry) = preview.entries.into_iter().next() {
            return Ok(Json(entry.article));
        }
    }
    article(State(pool), Path(id)).await
}

async fn edition(State(pool): State<PgPool>) -> ApiResult {
    current(&pool, None).await
}

async fn section(State(pool): State<PgPool>, Path(section): Path<String>) -> ApiResult {
    if !SECTIONS[1..].contains(&section.as_str()) {
        return Err(Problem::missing());
    }
    current(&pool, Some(section)).await
}

async fn article(State(pool): State<PgPool>, Path(id): Path<String>) -> ApiResult {
    if !valid_id(&id) {
        return Err(Problem::invalid());
    }
    let mut tx = snapshot(&pool).await?;
    let (mut content, withdrawal): (Value, Option<Value>) = sqlx::query_as(
        "SELECT content, withdrawal FROM articles WHERE id = $1 OR
         id = (SELECT article_id FROM article_aliases WHERE alias = $1)
         ORDER BY (id = $1) DESC LIMIT 1",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::missing)?;
    if let Some(notice) = withdrawal {
        let mut error = Problem::new(
            StatusCode::GONE,
            "withdrawn",
            "This article has been withdrawn.",
        );
        error.1["withdrawal"] = notice;
        return Err(error);
    }
    if content.get("paragraphCitations").is_none() {
        let refs = sqlx::query_as(
            "SELECT paragraph,position,source_id FROM published_article_citations
             WHERE article_id=$1 AND revision=$2 ORDER BY paragraph,position",
        )
        .bind(content["id"].as_str())
        .bind(content["revision"].as_i64().and_then(|revision| i32::try_from(revision).ok()))
        .fetch_all(&mut *tx)
        .await?;
        publication::attach_legacy_citations(&mut content, &refs);
    }
    let event: Option<String> = sqlx::query_scalar(
        "SELECT id FROM live_events WHERE content->'relatedArticleIds' @> $1
         ORDER BY (content->>'updatedAt')::timestamptz DESC, id LIMIT 1",
    )
    .bind(json!([content["id"]]))
    .fetch_optional(&mut *tx)
    .await?;
    content["relatedLiveId"] = json!(event);
    Ok(Json(content))
}

async fn live(State(pool): State<PgPool>, Path(id): Path<String>) -> ApiResult {
    if !valid_id(&id) {
        return Err(Problem::invalid());
    }
    let mut tx = snapshot(&pool).await?;
    let mut content: Value = sqlx::query_scalar("SELECT content FROM live_events WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(Problem::missing)?;
    let references = ids(&content
        .as_object_mut()
        .and_then(|value| value.remove("relatedArticleIds"))
        .unwrap_or_default());
    let records = articles(&mut tx, &references).await?;
    content["relatedArticles"] = json!(
        references
            .iter()
            .filter_map(|id| records.get(id))
            .map(card)
            .collect::<Vec<_>>()
    );
    if let Some(updates) = content["updates"].as_array_mut() {
        updates.sort_by(|left, right| {
            utc(&right["publishedAt"])
                .ok()
                .cmp(&utc(&left["publishedAt"]).ok())
                .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
        });
    }
    if Utc::now() - utc(&content["updatedAt"])? >= Duration::hours(24) {
        content["status"] = json!("ended");
    }
    Ok(Json(content))
}

async fn catch_up(State(pool): State<PgPool>) -> ApiResult<Response> {
    let mut tx = snapshot(&pool).await?;
    let row: Option<(Value, Vec<String>, DateTime<Utc>)> =
        sqlx::query_as("SELECT content, invalidated_ids, changed_at FROM briefing")
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((content, excluded, changed)) = row {
        let items: Vec<_> = content["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| {
                item["id"]
                    .as_str()
                    .is_some_and(|id| !excluded.iter().any(|e| e == id))
            })
            .collect();
        if !items.is_empty() {
            return Ok(Json(
                json!({"id":content["id"],"updatedAt":timestamp(changed),"items":items}),
            )
            .into_response());
        }
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
