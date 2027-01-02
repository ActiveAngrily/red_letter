use crate::{
    ApiResult, Problem, SECTIONS,
    publication::{self, PreviewSelection},
    slot, timestamp, utc,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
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
        .route("/v1/article-cards", get(article_cards))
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
        .route("/v1/article-cards", get(preview_article_cards))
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

fn rights_unavailable(_: anyhow::Error) -> Problem {
    Problem::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "rights_unavailable",
        "Publication permissions are temporarily unavailable.",
    )
}

fn image_candidate(image: &Value) -> Option<String> {
    let url = url::Url::parse(image["url"].as_str()?).ok()?;
    url.query_pairs()
        .find(|(key, _)| key == "candidate")
        .map(|(_, value)| value.into_owned())
}

async fn public_record(
    db: &mut PgConnection,
    mut content: Value,
    snapshots: &[String],
    candidates: &[String],
    registry: &Value,
) -> ApiResult<Option<Value>> {
    if !crate::retrieval::public_text_allowed(db, snapshots, registry)
        .await
        .map_err(rights_unavailable)?
    {
        return Ok(None);
    }
    // Suppress only the specific image whose grant has been revoked.
    let mut allowed = std::collections::HashSet::new();
    for candidate in candidates {
        if crate::retrieval::public_image_allowed(db, snapshots, candidate, registry)
            .await
            .map_err(rights_unavailable)?
        {
            allowed.insert(candidate.clone());
        }
    }
    let visible = |image: &Value| image_candidate(image).is_some_and(|id| allowed.contains(&id));
    if !content["image"].is_null() && !visible(&content["image"]) {
        content["image"] = Value::Null;
    }
    if let Some(inline) = content["inlineMedia"].as_array_mut() {
        inline.retain(|item| visible(&item["image"]));
    }
    Ok(Some(content))
}

pub async fn articles(db: &mut PgConnection, ids: &[String]) -> ApiResult<HashMap<String, Value>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let registry = crate::retrieval::rights_registry(db)
        .await
        .map_err(rights_unavailable)?;
    let rows: Vec<(String, Value, Option<Vec<String>>, Option<Vec<String>>)> = sqlx::query_as(
        "SELECT a.id,a.content,e.snapshot_ids,e.image_candidate_ids FROM articles a
         LEFT JOIN article_revision_evidence e ON e.article_id=a.id AND e.revision=a.revision
         WHERE a.id=ANY($1) AND a.withdrawal IS NULL",
    )
    .bind(ids)
    .fetch_all(&mut *db)
    .await?;
    let mut public = HashMap::new();
    for (id, content, snapshots, candidates) in rows {
        let (Some(snapshots), Some(candidates)) = (snapshots, candidates) else {
            if publication::legacy_fixture_allowed(db).await? {
                public.insert(id, content);
            }
            continue;
        };
        if let Some(content) =
            public_record(db, content, &snapshots, &candidates, &registry).await?
        {
            public.insert(id, content);
        }
    }
    Ok(public)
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

fn card(article: &Value, include_missing: bool) -> Value {
    let fields = ["id", "headline", "summary", "sectionSlugs", "kind", "publishedAt", "image"]
        .into_iter()
        .filter_map(|key| {
            article.get(key).or(include_missing.then_some(&Value::Null))
                .map(|value| (key.into(), value.clone()))
        })
        .collect();
    Value::Object(fields)
}

fn edition_response(
    all_groups: &Value,
    records: &HashMap<String, Value>,
    section: Option<String>,
    mut response: Value,
) -> ApiResult {
    let mut grouped = serde_json::Map::new();
    for (name, group_list) in all_groups
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| section.as_ref().is_none_or(|key| key == *name))
    {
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
                    .filter(|article| {
                        name == "frontpage" || ids(&article["sectionSlugs"]).contains(name)
                    })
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
                    .map(|article| card(article, true))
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
    edition_response(
        &groups,
        &records,
        section,
        json!({
            "id":row.try_get::<String,_>("id")?,
            "scheduledAt":timestamp(scheduled), "publishedAt":timestamp(row.try_get("published_at")?),
            "isDelayed":scheduled < slot(Utc::now())
        }),
    )
}

async fn preview_current(pool: &PgPool, section: Option<String>) -> ApiResult {
    let Some(preview) = publication::read_staged_preview(pool, PreviewSelection::Edition).await?
    else {
        return current(pool, section).await;
    };
    let groups = &preview.edition["groupsBySection"];
    let mut tx = snapshot(pool).await?;
    let mut records = articles(&mut tx, &edition_references(groups, section.as_deref())).await?;
    for entry in preview.entries {
        let id = entry.article["id"]
            .as_str()
            .ok_or_else(Problem::invalid)?
            .to_owned();
        records.insert(id, entry.article);
    }
    if records.is_empty() {
        return current(pool, section).await;
    }
    edition_response(
        groups,
        &records,
        section,
        json!({
            "id":preview.edition["id"], "scheduledAt":preview.edition["scheduledAt"],
            "publishedAt":timestamp(Utc::now()), "isDelayed":false, "isPreview":true
        }),
    )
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
    if let Some(preview) =
        publication::read_staged_preview(&pool, PreviewSelection::Article(&id)).await?
    {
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
    let (canonical_id, withdrawal): (String, Option<Value>) = sqlx::query_as(
        "SELECT id,withdrawal FROM articles WHERE id = $1 OR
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
    let Some(mut content) = articles(&mut tx, std::slice::from_ref(&canonical_id))
        .await?
        .remove(&canonical_id)
    else {
        return Err(Problem::new(
            StatusCode::GONE,
            "publication_ineligible",
            "This article is no longer available because its supporting material is ineligible.",
        ));
    };
    if content.get("paragraphCitations").is_none() {
        let refs = sqlx::query_as(
            "SELECT paragraph,position,source_id FROM published_article_citations
             WHERE article_id=$1 AND revision=$2 ORDER BY paragraph,position",
        )
        .bind(content["id"].as_str())
        .bind(
            content["revision"]
                .as_i64()
                .and_then(|revision| i32::try_from(revision).ok()),
        )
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

// Saved-story lookups share one consistent rights snapshot and never return
// article bodies. Canonical IDs are supplied by the reader's saved list.
async fn article_cards(State(pool): State<PgPool>, Query(query): Query<HashMap<String, String>>) -> ApiResult {
    let value = query.get("ids").ok_or_else(Problem::invalid)?;
    let ids: Vec<String> = value.split(',').map(str::to_owned).collect();
    if ids.is_empty() || ids.len() > 12 || ids.iter().any(|id| !valid_id(id)) {
        return Err(Problem::invalid());
    }
    let mut tx = snapshot(&pool).await?;
    let states: Vec<(String, bool)> = sqlx::query_as(
        "SELECT id,withdrawal IS NOT NULL FROM articles WHERE id=ANY($1)"
    ).bind(&ids).fetch_all(&mut *tx).await?;
    let public = articles(&mut tx, &ids).await?;
    let result: Vec<_> = ids.iter().map(|id| {
        if let Some(article) = public.get(id) {
            let card = card(article, false);
            json!({"id":id,"status":"ok","card":card})
        } else {
            let state = match states.iter().find(|(key,_)| key == id) {
                Some((_,true)) => "withdrawn",
                Some(_) => "unavailable",
                None => "missing",
            };
            json!({"id":id,"status":state})
        }
    }).collect();
    Ok(Json(json!(result)))
}

fn apply_preview_card(items: &mut [Value], article: &Value) {
    for item in items.iter_mut().filter(|item| item["id"] == article["id"]) {
        if matches!(item["status"].as_str(), Some("missing" | "ok")) {
            *item = json!({"id":article["id"],"status":"ok","card":card(article, false)});
        }
    }
}

async fn preview_article_cards(
    State(pool): State<PgPool>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let Json(mut cards) = article_cards(State(pool.clone()), Query(query)).await?;
    let items = cards.as_array_mut().ok_or_else(Problem::invalid)?;
    let requested: Vec<_> = items
        .iter()
        .filter(|item| matches!(item["status"].as_str(), Some("missing" | "ok")))
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect();
    if !requested.is_empty() {
        if let Some(preview) =
            publication::read_staged_preview(&pool, PreviewSelection::Cards(&requested)).await?
        {
            for entry in preview.entries {
                apply_preview_card(items, &entry.article);
            }
        }
    }
    Ok(Json(cards))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_preserve_explicit_null_and_omit_absent_saved_fields() {
        let article = json!({"id":"story-1", "image":null, "bodyMarkdown":"Private"});
        let saved = card(&article, false);
        assert_eq!(saved.get("image"), Some(&Value::Null));
        assert!(saved.get("summary").is_none());
        assert!(saved.get("bodyMarkdown").is_none());
        let edition = card(&article, true);
        assert_eq!(edition.get("summary"), Some(&Value::Null));
        assert!(edition.get("bodyMarkdown").is_none());
    }

    #[test]
    fn preview_cards_include_approved_revisions_and_respect_public_holds() {
        let mut cards = ["ok", "missing", "withdrawn", "unavailable"]
            .map(|state| json!({"id":"story","status":state}));
        apply_preview_card(
            &mut cards,
            &json!({"id":"story","headline":"Revised","body":"Private copy"}),
        );
        assert_eq!(cards[0]["card"]["headline"], "Revised");
        assert!(cards[0]["card"].get("body").is_none());
        assert_eq!(cards[1], cards[0]);
        assert_eq!(cards[2]["status"], "withdrawn");
        assert_eq!(cards[3]["status"], "unavailable");
    }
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
    if references.iter().any(|id| !records.contains_key(id)) {
        return Err(Problem::missing());
    }
    content["relatedArticles"] = json!(
        references
            .iter()
            .filter_map(|id| records.get(id))
            .map(|article| card(article, true))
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

async fn live_copy_allowed(db: &mut PgConnection, id: &str) -> ApiResult<bool> {
    let content: Option<Value> = sqlx::query_scalar("SELECT content FROM live_events WHERE id=$1")
        .bind(id)
        .fetch_optional(&mut *db)
        .await?;
    let Some(content) = content else {
        return Ok(false);
    };
    let references = ids(&content["relatedArticleIds"]);
    let records = articles(db, &references).await?;
    Ok(references.iter().all(|id| records.contains_key(id)))
}

async fn catch_up(State(pool): State<PgPool>) -> ApiResult<Response> {
    let mut tx = snapshot(&pool).await?;
    let row: Option<(Value, Vec<String>, DateTime<Utc>)> =
        sqlx::query_as("SELECT content, invalidated_ids, changed_at FROM briefing")
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((content, excluded, changed)) = row {
        let targets: Vec<String> = content["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| item["target"]["kind"] == "article")
            .filter_map(|item| item["target"]["id"].as_str().map(str::to_owned))
            .collect();
        let public = articles(&mut tx, &targets).await?;
        let mut items = Vec::new();
        for item in content["items"].as_array().into_iter().flatten() {
            if !item["id"]
                .as_str()
                .is_some_and(|id| !excluded.iter().any(|e| e == id))
            {
                continue;
            }
            let target = &item["target"];
            let eligible = match (target["kind"].as_str(), target["id"].as_str()) {
                (Some("article"), Some(id)) => public.contains_key(id),
                (Some("live"), Some(id)) => live_copy_allowed(&mut tx, id).await?,
                _ => false,
            };
            if eligible {
                items.push(item);
            }
        }
        if !items.is_empty() {
            return Ok(Json(
                json!({"id":content["id"],"updatedAt":timestamp(changed),"items":items}),
            )
            .into_response());
        }
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
