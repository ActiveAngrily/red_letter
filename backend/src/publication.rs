use crate::{
    ApiResult, LOCK_ID, Problem, SECTIONS,
    contract::Contract,
    reader::{articles, ids, valid_id},
    slot, timestamp, utc,
};
use anyhow::{Result, bail};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
    routing::put,
};
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::{collections::HashSet, sync::Arc};
use subtle::ConstantTimeEq;

struct Publisher {
    pool: PgPool,
    token: String,
    contract: Contract,
}

#[derive(Clone, Copy)]
enum Command {
    Article,
    Alias,
    Withdrawal,
    Edition,
    Stage,
    Live,
    Briefing,
}

impl Command {
    fn schema(self) -> &'static str {
        match self {
            Self::Article => "Article",
            Self::Alias => "Alias",
            Self::Withdrawal => "Withdrawal",
            Self::Edition | Self::Stage => "EditionInput",
            Self::Live => "LiveInput",
            Self::Briefing => "BriefingInput",
        }
    }
}

pub fn router(pool: PgPool, token: String, contract: Contract) -> Router {
    let state = Arc::new(Publisher {
        pool,
        token,
        contract,
    });
    let mut router = Router::new().route(
        "/v1/publish/catch-up",
        put(
            |State(state): State<Arc<Publisher>>,
             headers: HeaderMap,
             body: Result<Json<Value>, JsonRejection>| async move {
                publish(&state, headers, body, Command::Briefing, None).await
            },
        ),
    );
    for (path, command) in [
        ("/v1/publish/articles/{identifier}", Command::Article),
        ("/v1/publish/article-aliases/{identifier}", Command::Alias),
        (
            "/v1/publish/articles/{identifier}/withdrawal",
            Command::Withdrawal,
        ),
        ("/v1/publish/editions/{identifier}", Command::Edition),
        ("/v1/stage/editions/{identifier}", Command::Stage),
        ("/v1/publish/live/{identifier}", Command::Live),
    ] {
        router = router.route(
            path,
            put(
                move |State(state): State<Arc<Publisher>>,
                      headers: HeaderMap,
                      Path(id): Path<String>,
                      body: Result<Json<Value>, JsonRejection>| async move {
                    publish(&state, headers, body, command, Some(id)).await
                },
            ),
        );
    }
    router.with_state(state)
}

pub(crate) async fn locked(pool: &PgPool) -> ApiResult<Transaction<'_, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK_ID)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

async fn publish(
    state: &Publisher,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
    command: Command,
    path_id: Option<String>,
) -> ApiResult {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.as_bytes())
        .unwrap_or_default();
    if !bool::from(token.ct_eq(state.token.as_bytes())) {
        return Err(Problem::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "A valid publisher token is required.",
        ));
    }
    let Json(body) = body.map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Problem::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload_too_large",
                "Request exceeds the 4 MiB limit.",
            )
        } else {
            Problem::invalid()
        }
    })?;
    let data = state.contract.normalize(command.schema(), body)?;
    let payload_id = data["id"].as_str();
    let id = path_id
        .as_deref()
        .or(payload_id)
        .ok_or_else(Problem::invalid)?;
    if !valid_id(id) {
        return Err(Problem::invalid());
    }
    if payload_id.is_some_and(|value| value != id) {
        return Err(Problem::conflict(
            "Path and payload identifiers must match.",
        ));
    }
    validate(command, &data)?;
    let mut db = locked(&state.pool).await?;
    let replayed = match command {
        Command::Article => article(&mut db, id, &data).await?,
        Command::Alias => alias(&mut db, id, &data).await?,
        Command::Withdrawal => withdraw(&mut db, id, &data).await?,
        Command::Edition => activate(&mut db, id, &data).await?,
        Command::Stage => stage(&mut db, &data).await?,
        Command::Live => live(&mut db, id, &data).await?,
        Command::Briefing => briefing(&mut db, id, &data).await?,
    };
    db.commit().await?;
    Ok(Json(
        json!({"id":id, "revision":data["revision"], "replayed":replayed}),
    ))
}

fn list(value: &Value) -> ApiResult<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(Problem::invalid)
}

fn revision(data: &Value) -> ApiResult<i32> {
    data["revision"]
        .as_i64()
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(Problem::invalid)
}

fn unique_strings(value: &Value) -> bool {
    let items = ids(value);
    items.iter().collect::<HashSet<_>>().len() == items.len()
}

fn unique_ids(items: &[Value]) -> bool {
    items
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect::<HashSet<_>>()
        .len()
        == items.len()
}

fn validate(command: Command, data: &Value) -> ApiResult<()> {
    match command {
        Command::Article => {
            let start = utc(&data["publishedAt"])?;
            let end = utc(&data["updatedAt"])?;
            let corrections = list(&data["corrections"])?;
            if start > end || !unique_ids(corrections) || !unique_strings(&data["sectionSlugs"]) {
                return Err(Problem::invalid());
            }
            for correction in corrections {
                if !(start..=end).contains(&utc(&correction["publishedAt"])?) {
                    return Err(Problem::invalid());
                }
            }
        }
        Command::Edition | Command::Stage => {
            let groups = data["groupsBySection"]
                .as_object()
                .ok_or_else(Problem::invalid)?;
            if groups.len() != SECTIONS.len() {
                return Err(Problem::invalid());
            }
            for key in SECTIONS {
                let section = list(&groups[key])?;
                let stories: Vec<_> = section
                    .iter()
                    .flat_map(|group| ids(&group["articleIds"]))
                    .collect();
                if section.is_empty()
                    || !unique_ids(section)
                    || stories.iter().collect::<HashSet<_>>().len() != stories.len()
                {
                    return Err(Problem::invalid());
                }
            }
        }
        Command::Live => {
            let start = utc(&data["publishedAt"])?;
            let end = utc(&data["updatedAt"])?;
            let updates = list(&data["updates"])?;
            let times: Vec<_> = updates
                .iter()
                .map(|item| utc(&item["publishedAt"]))
                .collect::<ApiResult<_>>()?;
            if times.iter().any(|time| *time < start)
                || times.iter().max() != Some(&end)
                || !unique_ids(updates)
                || !unique_strings(&data["relatedArticleIds"])
            {
                return Err(Problem::invalid());
            }
        }
        Command::Briefing if !unique_ids(list(&data["items"])?) => return Err(Problem::invalid()),
        _ => {}
    }
    Ok(())
}

async fn exists(db: &mut PgConnection, query: &str, id: &str) -> ApiResult<bool> {
    Ok(sqlx::query_scalar::<_, bool>(query)
        .bind(id)
        .fetch_one(db)
        .await?)
}

async fn invalidate(db: &mut PgConnection, kind: &str, id: &str) -> ApiResult<()> {
    sqlx::query(
        "WITH affected AS (
             SELECT ARRAY(
                 SELECT item->>'id' FROM jsonb_array_elements(content->'items') AS item
                 WHERE item->'target' = $1 AND NOT (item->>'id' = ANY(invalidated_ids))
             ) AS ids FROM briefing
         )
         UPDATE briefing SET invalidated_ids = invalidated_ids || affected.ids, changed_at = clock_timestamp()
         FROM affected WHERE cardinality(affected.ids) > 0")
        .bind(json!({"kind":kind,"id":id})).execute(db).await?;
    Ok(())
}

fn replay(prior: Option<&(i32, Value)>, proposed: &Value) -> ApiResult<bool> {
    let next = revision(proposed)?;
    if let Some((previous, content)) = prior {
        if next == *previous && proposed == content {
            return Ok(true);
        }
    }
    let expected = prior.map_or(1, |(last, _)| i64::from(*last) + 1);
    if i64::from(next) != expected {
        return Err(Problem::conflict(
            "Supply the next revision or replay the current identical revision.",
        ));
    }
    Ok(false)
}

fn check_update(prior: Option<&(i32, Value)>, data: &Value) -> ApiResult<()> {
    if utc(&data["updatedAt"])? > Utc::now() {
        return Err(Problem::conflict(
            "The update timestamp cannot be in the future.",
        ));
    }
    if let Some((_, previous)) = prior {
        if utc(&data["publishedAt"])? != utc(&previous["publishedAt"])? {
            return Err(Problem::conflict(
                "The original publication time is immutable.",
            ));
        }
        if utc(&data["updatedAt"])? < utc(&previous["updatedAt"])? {
            return Err(Problem::conflict(
                "The update timestamp cannot move backwards.",
            ));
        }
    }
    Ok(())
}

pub(crate) async fn article(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    if exists(
        db,
        "SELECT EXISTS(SELECT 1 FROM article_aliases WHERE alias = $1)",
        id,
    )
    .await?
    {
        return Err(Problem::conflict(
            "This identifier is reserved as an article alias.",
        ));
    }
    let row: Option<(i32, Value, Option<Value>)> =
        sqlx::query_as("SELECT revision, content, withdrawal FROM articles WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *db)
            .await?;
    if row.as_ref().is_some_and(|(_, _, notice)| notice.is_some()) {
        return Err(Problem::conflict(
            "A withdrawn article cannot be republished under its original identifier.",
        ));
    }
    let prior = row.map(|(rev, value, _)| (rev, value));
    if replay(prior.as_ref(), data)? {
        return Ok(true);
    }
    check_update(prior.as_ref(), data)?;
    if let Some((_, previous)) = &prior {
        if !list(&data["corrections"])?.starts_with(list(&previous["corrections"])?) {
            return Err(Problem::conflict(
                "Existing correction notes must remain in the revision history.",
            ));
        }
    }
    let rev = revision(data)?;
    sqlx::query(
        "INSERT INTO articles (id, revision, content) VALUES ($1, $2, $3)
        ON CONFLICT (id) DO UPDATE SET revision = EXCLUDED.revision, content = EXCLUDED.content",
    )
    .bind(id)
    .bind(rev)
    .bind(data)
    .execute(&mut *db)
    .await?;
    sqlx::query("INSERT INTO article_revisions VALUES ($1, $2, $3)")
        .bind(id)
        .bind(rev)
        .bind(data)
        .execute(&mut *db)
        .await?;
    invalidate(db, "article", id).await?;
    Ok(false)
}

async fn alias(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    let target = data["articleId"].as_str().ok_or_else(Problem::invalid)?;
    if exists(
        db,
        "SELECT EXISTS(SELECT 1 FROM articles WHERE id = $1)",
        id,
    )
    .await?
    {
        return Err(Problem::conflict(
            "An alias cannot reuse a canonical article identifier.",
        ));
    }
    if !exists(
        db,
        "SELECT EXISTS(SELECT 1 FROM articles WHERE id = $1)",
        target,
    )
    .await?
    {
        return Err(Problem::missing());
    }
    if let Some(previous) =
        sqlx::query_scalar::<_, String>("SELECT article_id FROM article_aliases WHERE alias = $1")
            .bind(id)
            .fetch_optional(&mut *db)
            .await?
    {
        if previous == target {
            return Ok(true);
        }
        return Err(Problem::conflict(
            "An existing alias cannot point to a different article.",
        ));
    }
    sqlx::query("INSERT INTO article_aliases VALUES ($1, $2)")
        .bind(id)
        .bind(target)
        .execute(db)
        .await?;
    Ok(false)
}

async fn withdraw(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    let (previous, content, withdrawal): (i32, Value, Option<Value>) =
        sqlx::query_as("SELECT revision, content, withdrawal FROM articles WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *db)
            .await?
            .ok_or_else(Problem::missing)?;
    let rev = revision(data)?;
    if let Some(notice) = withdrawal {
        if previous == rev && notice["notice"] == data["notice"] {
            return Ok(true);
        }
        return Err(Problem::conflict("This article already has a withdrawal."));
    }
    if i64::from(rev) != i64::from(previous) + 1 {
        return Err(Problem::conflict(
            "Withdrawal requires the next article revision.",
        ));
    }
    let notice = json!({"headline":content["headline"], "withdrawnAt":timestamp(Utc::now()),"notice":data["notice"]});
    sqlx::query("UPDATE articles SET revision = $1, withdrawal = $2 WHERE id = $3")
        .bind(rev)
        .bind(&notice)
        .bind(id)
        .execute(&mut *db)
        .await?;
    sqlx::query("INSERT INTO article_revisions VALUES ($1, $2, $3)")
        .bind(id)
        .bind(rev)
        .bind(notice)
        .execute(&mut *db)
        .await?;
    invalidate(db, "article", id).await?;
    Ok(false)
}

async fn activate(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    let scheduled = utc(&data["scheduledAt"])?;
    let groups = &data["groupsBySection"];
    if let Some((previous, layout)) = sqlx::query_as::<_, (DateTime<Utc>, Value)>(
        "SELECT scheduled_at, groups FROM editions WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *db)
    .await?
    {
        if previous == scheduled && layout == *groups {
            return Ok(true);
        }
        return Err(Problem::conflict(
            "This edition identifier already represents another publication.",
        ));
    }
    let now = Utc::now();
    if scheduled != slot(now) {
        return Err(Problem::conflict(
            "Only the current 00:00 or 12:00 UTC slot can be published.",
        ));
    }
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at >= $1)",
    )
    .bind(scheduled)
    .fetch_one(&mut *db)
    .await?
    {
        return Err(Problem::conflict(
            "This slot or a newer slot already has an edition.",
        ));
    }
    let mut references = Vec::new();
    for (section, group_list) in groups.as_object().ok_or_else(Problem::invalid)? {
        for group in list(group_list)? {
            references.extend(
                ids(&group["articleIds"])
                    .into_iter()
                    .map(|id| (section, id)),
            );
        }
    }
    let keys: Vec<_> = references.iter().map(|(_, id)| id.clone()).collect();
    let articles = articles(db, &keys).await?;
    let cutoffs: std::collections::HashMap<String, DateTime<Utc>> = sqlx::query_as(
        "SELECT article_id, evidence_at FROM news_drafts WHERE article_id = ANY($1)",
    )
    .bind(&keys)
    .fetch_all(&mut *db)
    .await?
    .into_iter()
    .collect();
    for (section, id) in references {
        let article = articles.get(&id).ok_or_else(|| {
            Problem::conflict("Every referenced article must be publicly readable.")
        })?;
        if section != "frontpage" && !ids(&article["sectionSlugs"]).contains(section) {
            return Err(Problem::conflict(&format!(
                "Article selection does not match the {section} section."
            )));
        }
        if cutoffs
            .get(&id)
            .copied()
            .unwrap_or(utc(&article["publishedAt"])?)
            > scheduled
        {
            return Err(Problem::conflict(
                "Edition stories must be published by the editorial cutoff.",
            ));
        }
    }
    sqlx::query("INSERT INTO editions VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(scheduled)
        .bind(now)
        .bind(groups)
        .execute(db)
        .await?;
    Ok(false)
}

pub(crate) async fn stage(db: &mut PgConnection, data: &Value) -> ApiResult<bool> {
    let scheduled = utc(&data["scheduledAt"])?;
    let current = slot(Utc::now());
    if ![current, current + Duration::hours(12)].contains(&scheduled) {
        return Err(Problem::conflict(
            "Stage an edition for the current or next UTC slot.",
        ));
    }
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at = $1)",
    )
    .bind(scheduled)
    .fetch_one(&mut *db)
    .await?
    {
        return Err(Problem::conflict(
            "This slot already has a published edition.",
        ));
    }
    let previous: Option<Value> =
        sqlx::query_scalar("SELECT content FROM staged_editions WHERE scheduled_at = $1")
            .bind(scheduled)
            .fetch_optional(&mut *db)
            .await?;
    if previous.as_ref() == Some(data) {
        return Ok(true);
    }
    sqlx::query(
        "INSERT INTO staged_editions VALUES ($1, $2)
        ON CONFLICT (scheduled_at) DO UPDATE SET content = EXCLUDED.content",
    )
    .bind(scheduled)
    .bind(data)
    .execute(db)
    .await?;
    Ok(false)
}

async fn require_articles(db: &mut PgConnection, ids: &[String]) -> ApiResult<()> {
    let articles = articles(db, ids).await?;
    if ids.iter().any(|id| !articles.contains_key(id)) {
        return Err(Problem::conflict(
            "Every referenced article must be publicly readable.",
        ));
    }
    Ok(())
}

pub(crate) async fn live(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    let prior: Option<(i32, Value)> =
        sqlx::query_as("SELECT revision, content FROM live_events WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *db)
            .await?;
    if replay(prior.as_ref(), data)? {
        return Ok(true);
    }
    check_update(prior.as_ref(), data)?;
    let existing = prior
        .as_ref()
        .map(|(_, previous)| ids(&previous["relatedArticleIds"]))
        .unwrap_or_default();
    let added: Vec<_> = ids(&data["relatedArticleIds"])
        .into_iter()
        .filter(|id| !existing.contains(id))
        .collect();
    require_articles(db, &added).await?;
    if let Some((_, previous)) = &prior {
        let last = utc(&previous["updatedAt"])?;
        let updated = utc(&data["updatedAt"])?;
        let was_ended = previous["status"] == "ended" || Utc::now() - last >= Duration::hours(24);
        if was_ended
            && data["status"] == "active"
            && (updated <= last || Utc::now() - updated >= Duration::hours(24))
        {
            return Err(Problem::conflict(
                "Reopening requires a new substantive update within 24 hours.",
            ));
        }
        let changes = list(&data["updates"])?;
        for item in list(&previous["updates"])? {
            let retained = changes
                .iter()
                .find(|candidate| candidate["id"] == item["id"]);
            if retained.and_then(|value| utc(&value["publishedAt"]).ok())
                != Some(utc(&item["publishedAt"])?)
            {
                return Err(Problem::conflict(
                    "Keep previously published live entries and their original timestamps.",
                ));
            }
        }
    }
    let rev = revision(data)?;
    sqlx::query(
        "INSERT INTO live_events (id, revision, content) VALUES ($1, $2, $3)
        ON CONFLICT (id) DO UPDATE SET revision = EXCLUDED.revision, content = EXCLUDED.content",
    )
    .bind(id)
    .bind(rev)
    .bind(data)
    .execute(&mut *db)
    .await?;
    sqlx::query("INSERT INTO live_revisions VALUES ($1, $2, $3)")
        .bind(id)
        .bind(rev)
        .bind(data)
        .execute(&mut *db)
        .await?;
    invalidate(db, "live", id).await?;
    Ok(false)
}

pub(crate) async fn briefing(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    let current: Option<(String, i32, Value, Vec<String>)> =
        sqlx::query_as("SELECT id, revision, content, invalidated_ids FROM briefing")
            .fetch_optional(&mut *db)
            .await?;
    if current.as_ref().is_some_and(|(key, _, _, _)| key != id) {
        return Err(Problem::conflict("Reuse the current briefing identifier."));
    }
    let (prior, invalidated) = current
        .map(|(_, rev, content, excluded)| (Some((rev, content)), excluded))
        .unwrap_or_default();
    if replay(prior.as_ref(), data)? {
        return Ok(true);
    }
    let updated = utc(&data["updatedAt"])?;
    if updated > Utc::now() {
        return Err(Problem::conflict(
            "The briefing timestamp cannot be in the future.",
        ));
    }
    let items = list(&data["items"])?;
    if let Some((_, previous)) = &prior {
        let prior_time = utc(&previous["updatedAt"])?;
        let visible: Vec<_> = list(&previous["items"])?
            .iter()
            .filter(|item| {
                item["id"]
                    .as_str()
                    .is_some_and(|id| !invalidated.iter().any(|excluded| excluded == id))
            })
            .cloned()
            .collect();
        if updated < prior_time || (visible != items) != (updated > prior_time) {
            return Err(Problem::conflict(
                "Advance the briefing timestamp only when the displayed items change.",
            ));
        }
    }
    let mut article_ids = Vec::new();
    let mut live_ids = Vec::new();
    for target in items.iter().map(|item| &item["target"]) {
        if let Some(id) = target["id"].as_str() {
            if target["kind"] == "article" {
                article_ids.push(id.to_owned());
            } else {
                live_ids.push(id.to_owned());
            }
        }
    }
    require_articles(db, &article_ids).await?;
    let live_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM live_events WHERE id = ANY($1)")
        .bind(&live_ids)
        .fetch_one(&mut *db)
        .await?;
    if live_count as usize != live_ids.iter().collect::<HashSet<_>>().len() {
        return Err(Problem::conflict("Each linked live event must exist."));
    }
    sqlx::query("INSERT INTO briefing (id, revision, content, changed_at) VALUES ($1, $2, $3, $4)
        ON CONFLICT (singleton) DO UPDATE SET revision = EXCLUDED.revision, content = EXCLUDED.content,
        invalidated_ids = ARRAY[]::text[], changed_at = GREATEST(briefing.changed_at, EXCLUDED.changed_at)")
        .bind(id).bind(revision(data)?).bind(data).bind(updated).execute(db).await?;
    Ok(false)
}

async fn activate_staged(pool: &PgPool) -> ApiResult<Option<String>> {
    let mut db = locked(pool).await?;
    let slot = slot(Utc::now());
    let staged: Option<Value> = sqlx::query_scalar(
        "SELECT content FROM staged_editions s WHERE s.scheduled_at = $1
         AND NOT EXISTS (SELECT 1 FROM editions e WHERE e.scheduled_at = s.scheduled_at)",
    )
    .bind(slot)
    .fetch_optional(&mut *db)
    .await?;
    let Some(data) = staged else {
        return Ok(None);
    };
    let id = data["id"].as_str().ok_or_else(Problem::invalid)?;
    activate(&mut db, id, &data).await?;
    db.commit().await?;
    Ok(Some(id.to_owned()))
}

pub async fn schedule(pool: &PgPool, once: bool) -> Result<()> {
    loop {
        match activate_staged(pool).await {
            Ok(Some(id)) => eprintln!("Published edition {id}"),
            Ok(None) => {}
            Err(error) if once => bail!("Edition held: {}", error.1["message"]),
            Err(error) => eprintln!("Edition held: {}", error.1["message"]),
        }
        if once {
            return Ok(());
        }
        let now = Utc::now().timestamp();
        tokio::time::sleep(std::time::Duration::from_secs(
            (1200 - now.rem_euclid(1200)) as u64,
        ))
        .await;
    }
}
