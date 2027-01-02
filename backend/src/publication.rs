use crate::{
    ApiResult, LOCK_ID, Problem, SECTIONS,
    contract::Contract,
    coverage::Coverage,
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
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use subtle::ConstantTimeEq;

fn publisher_contract() -> ApiResult<&'static Contract> {
    Contract::publisher().map_err(|error| {
        eprintln!("Could not load publisher contract: {error:#}");
        Problem::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            "Publisher contract is unavailable.",
        )
    })
}

struct Publisher {
    pool: PgPool,
    token: String,
    contract: &'static Contract,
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

pub fn router(pool: PgPool, token: String, contract: &'static Contract) -> Router {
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
    // Publicly reachable publisher routes cannot manufacture newsroom approval.
    // Safety withdrawal is deliberately available even while publication is paused.
    if !matches!(command, Command::Withdrawal) {
        if !legacy_fixture_allowed(&mut db).await? {
            return Err(Problem::conflict(
                "Direct publication is disabled. Use the reviewed newsroom workflow.",
            ));
        }
        // Live and briefing writes check the mode inside their shared entry points.
        if !matches!(command, Command::Live | Command::Briefing) {
            require_publish_mode(&mut db).await?;
        }
    }
    let replayed = match command {
        Command::Article => article(&mut db, id, &data).await?,
        Command::Alias => alias(&mut db, id, &data).await?,
        Command::Withdrawal => withdraw(&mut db, id, &data).await?,
        Command::Edition => {
            let scheduled = utc(&data["scheduledAt"])?;
            let managed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM staged_editions WHERE scheduled_at = $1 AND bundle IS NOT NULL)
                 AND NOT EXISTS(SELECT 1 FROM editions WHERE id = $2)",
            ).bind(scheduled).bind(id).fetch_one(&mut *db).await?;
            if managed {
                return Err(Problem::conflict(
                    "A managed edition must be activated by the scheduler.",
                ));
            }
            activate(&mut db, id, &data).await?
        }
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

fn paragraph_count(markdown: &str) -> u64 {
    let mut count = 0;
    let mut in_paragraph = false;
    let mut fence: Option<&str> = None;
    for line in markdown.lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            let marker = if line.starts_with("```") {
                "```"
            } else {
                "~~~"
            };
            if fence == Some(marker) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(marker);
            }
            in_paragraph = false;
        } else if fence.is_some() || line.is_empty() {
            in_paragraph = false;
        } else if line.starts_with('#')
            || line.starts_with('>')
            || line.starts_with("- ")
            || line.starts_with("* ")
            || line.starts_with("+ ")
            || line
                .split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit()))
        {
            in_paragraph = false;
        } else if !in_paragraph {
            count += 1;
            in_paragraph = true;
        }
    }
    count
}

pub(crate) fn attach_legacy_citations(article: &mut Value, refs: &[(i64, i64, String)]) {
    if article.get("paragraphCitations").is_some() || refs.is_empty() {
        return;
    }
    let Some(sources) = article["sources"].as_array() else {
        return;
    };
    let mut ordered = Vec::new();
    let mut citations: Vec<Value> = Vec::new();
    for (paragraph, position, source_id) in refs {
        if *paragraph <= 0 || *position <= 0 {
            return;
        }
        let Some(source) = sources.iter().find(|s| s["id"].as_str() == Some(source_id)) else {
            return;
        };
        if !ordered.iter().any(|s: &Value| s["id"] == source["id"]) {
            ordered.push(source.clone());
        }
        if *paragraph as usize == citations.len() + 1 && *position == 1 {
            citations.push(json!({"paragraph":paragraph,"sourceIds":[source_id]}));
        } else if *paragraph as usize == citations.len() {
            let ids = citations.last_mut().unwrap()["sourceIds"]
                .as_array_mut()
                .unwrap();
            if *position as usize != ids.len() + 1 {
                return;
            }
            ids.push(json!(source_id));
        } else {
            return;
        }
    }
    if ordered.len() != sources.len() {
        return;
    }
    let mut projected = article.clone();
    projected["sources"] = json!(ordered);
    projected["paragraphCitations"] = json!(citations);
    if validate(Command::Article, &projected).is_ok() {
        *article = projected;
    }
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
            if let Some(citations) = data["paragraphCitations"].as_array() {
                let paragraphs =
                    paragraph_count(data["bodyMarkdown"].as_str().ok_or_else(Problem::invalid)?);
                let sources = list(&data["sources"])?;
                let source_ids: Vec<_> = sources
                    .iter()
                    .filter_map(|source| source["id"].as_str())
                    .collect();
                let mut seen = HashSet::new();
                let mut order = Vec::new();
                if !unique_ids(sources) || citations.len() as u64 != paragraphs {
                    return Err(Problem::invalid());
                }
                for (index, citation) in citations.iter().enumerate() {
                    if citation["paragraph"].as_u64() != Some(index as u64 + 1) {
                        return Err(Problem::invalid());
                    }
                    let references = list(&citation["sourceIds"])?;
                    if references.is_empty() || !unique_strings(&citation["sourceIds"]) {
                        return Err(Problem::invalid());
                    }
                    for reference in references {
                        let id = reference.as_str().ok_or_else(Problem::invalid)?;
                        if !source_ids.contains(&id) {
                            return Err(Problem::invalid());
                        }
                        if seen.insert(id) {
                            order.push(id);
                        }
                    }
                }
                if order != source_ids {
                    return Err(Problem::invalid());
                }
            }
            if let Some(placements) = data["inlineMedia"].as_array() {
                let mut last = 0;
                let paragraphs =
                    paragraph_count(data["bodyMarkdown"].as_str().ok_or_else(Problem::invalid)?);
                for placement in placements {
                    let paragraph = placement["afterParagraph"]
                        .as_u64()
                        .ok_or_else(Problem::invalid)?;
                    if paragraph <= last || paragraph > paragraphs {
                        return Err(Problem::invalid());
                    }
                    last = paragraph;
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
                if (key == "frontpage" && section.is_empty())
                    || section
                        .iter()
                        .any(|group| ids(&group["articleIds"]).is_empty())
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

fn complete_desk_coverage(data: &Value) -> ApiResult<bool> {
    let groups = data["groupsBySection"]
        .as_object()
        .ok_or_else(Problem::invalid)?;
    Ok(SECTIONS.iter().all(|section| {
        groups
            .get(*section)
            .and_then(Value::as_array)
            .is_some_and(|g| !g.is_empty())
    }))
}

// Validate under the publisher lock at staging and activation. Future slots
// always need every desk, including on the first edition.
fn validate_desk_coverage(data: &Value, now: DateTime<Utc>) -> ApiResult<()> {
    if !complete_desk_coverage(data)? && utc(&data["scheduledAt"])? != slot(now) {
        return Err(Problem::conflict(
            "Every desk must be represented when staging a future edition.",
        ));
    }
    Ok(())
}

// A new identifier alone is insufficient when an approved draft covers a
// recently published story. Existing identifiers never count as new, even
// when the proposed draft is a revision or the public article was withdrawn.
fn fresh_ids(candidates: &[&Value], published: &[(String, Value, bool)]) -> HashSet<String> {
    let existing_ids: HashSet<_> = published.iter().map(|(id, _, _)| id.as_str()).collect();
    let recent: Vec<_> = published
        .iter()
        .filter(|(_, _, recent)| *recent)
        .map(|(_, article, _)| Coverage::new(article))
        .collect();
    candidates
        .iter()
        .filter_map(|article| {
            let id = article["id"].as_str()?;
            if existing_ids.contains(id) {
                return None;
            }
            let signature = Coverage::new(article);
            (!recent.iter().any(|other| signature.same_as(other))).then(|| id.to_owned())
        })
        .collect()
}

pub(crate) async fn fresh_article_ids(
    db: &mut PgConnection,
    candidates: &[&Value],
    now: DateTime<Utc>,
) -> ApiResult<HashSet<String>> {
    let ids: Vec<_> = candidates.iter().filter_map(|a| a["id"].as_str()).collect();
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let published: Vec<(String, Value, bool)> = sqlx::query_as(
        "SELECT id, content, withdrawal IS NULL AND
           (content->>'updatedAt')::timestamptz > $2::timestamptz - interval '3 days' AS recent
         FROM articles WHERE id = ANY($1) OR (withdrawal IS NULL AND
           (content->>'updatedAt')::timestamptz > $2::timestamptz - interval '3 days')",
    )
    .bind(ids)
    .bind(now)
    .fetch_all(db)
    .await?;
    Ok(fresh_ids(candidates, &published))
}

pub(crate) async fn has_new_coverage(
    db: &mut PgConnection,
    candidates: &[&Value],
    now: DateTime<Utc>,
) -> ApiResult<bool> {
    Ok(!fresh_article_ids(db, candidates, now).await?.is_empty())
}

#[cfg(test)]
fn distinct_new_coverage(candidates: &[&Value], published: &[(String, Value, bool)]) -> bool {
    !fresh_ids(candidates, published).is_empty()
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

fn managed_media_url(value: &Value) -> bool {
    let Some(url) = value.as_str().and_then(|raw| url::Url::parse(raw).ok()) else {
        return false;
    };
    let Some(segments) = url.path_segments() else {
        return false;
    };
    let segments: Vec<_> = segments.collect();
    segments.windows(2).any(|pair| pair == ["v1", "media"])
}

fn uses_managed_media(data: &Value) -> bool {
    managed_media_url(&data["image"]["url"])
        || data["inlineMedia"].as_array().is_some_and(|placements| {
            placements
                .iter()
                .any(|placement| managed_media_url(&placement["image"]["url"]))
        })
}

// Verified publication is required for managed media and newsroom revisions.
pub(crate) async fn article(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    if uses_managed_media(data) {
        return Err(Problem::conflict(
            "Managed media requires verified publication with candidate evidence.",
        ));
    }
    lock_newsroom(db).await?;
    let protected: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM article_revision_evidence WHERE article_id = $1)
         OR EXISTS(SELECT 1 FROM newsroom_assignments WHERE article_id = $1)",
    )
    .bind(id)
    .fetch_one(&mut *db)
    .await?;
    if protected {
        return Err(Problem::conflict(
            "Newsroom articles require verified publication for every revision.",
        ));
    }
    write_article(db, id, data).await
}

// Lock order is publisher, then editor. This also protects unclaimed IDs
// against concurrent newsroom assignment creation.
async fn lock_newsroom(db: &mut PgConnection) -> ApiResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(crate::newsroom::EDITOR_LOCK)
        .execute(db)
        .await?;
    Ok(())
}

fn publish_mode(preferred: Option<&str>, fallback: Option<&str>) -> bool {
    preferred
        .map(str::trim)
        .filter(|mode| !mode.is_empty())
        .or_else(|| fallback.map(str::trim).filter(|mode| !mode.is_empty()))
        == Some("publish")
}

// Called only while holding LOCK_ID. Administration writes to either mode
// acquire the same lock before updating admin_settings.
async fn require_publish_mode(db: &mut PgConnection) -> ApiResult<()> {
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT key,value FROM admin_settings WHERE key = ANY($1)")
            .bind(&["RED_LETTER_NEWSROOM_MODE", "RED_LETTER_NEWS_MODE"][..])
            .fetch_all(db)
            .await?;
    let settings: HashMap<_, _> = rows.into_iter().collect();
    let get = |key: &str| {
        settings
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| std::env::var(key).ok())
    };
    let preferred = get("RED_LETTER_NEWSROOM_MODE");
    let fallback = get("RED_LETTER_NEWS_MODE");
    if !publish_mode(preferred.as_deref(), fallback.as_deref()) {
        return Err(Problem::conflict(
            "Newsroom publication is disabled in shadow mode.",
        ));
    }
    Ok(())
}

// Legacy fixture writes require both an explicit nonproduction setting and
// an independently identifiable disposable database.
pub(crate) async fn legacy_fixture_allowed(db: &mut PgConnection) -> ApiResult<bool> {
    if crate::is_production()
        || std::env::var("RED_LETTER_DISPOSABLE_FIXTURES").as_deref() != Ok("true")
    {
        return Ok(false);
    }
    let database: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(db)
        .await?;
    Ok(disposable_database(&database))
}

fn disposable_database(name: &str) -> bool {
    name.strip_prefix("red_letter_test_").is_some_and(|suffix| {
        !suffix.is_empty()
            && suffix
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    })
}

async fn write_article(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    validate(Command::Article, data)?;
    if data["id"] != id {
        return Err(Problem::invalid());
    }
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

pub(crate) async fn withdraw(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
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
    // Any live timeline can contain copied claims from this article. Redact
    // every dependent timeline in the same transaction as the withdrawal.
    let dependent: Vec<(String, i32, Value)> = sqlx::query_as(
        "SELECT id,revision,content FROM live_events
         WHERE content->'relatedArticleIds' @> $1 FOR UPDATE",
    )
    .bind(json!([id]))
    .fetch_all(&mut *db)
    .await?;
    let base = std::env::var("RED_LETTER_MEDIA_BASE_URL")
        .unwrap_or_else(|_| "http://localhost:8080".into());
    let notice_url = format!("{}/v1/articles/{id}", base.trim_end_matches('/'));
    for (live_id, live_revision, mut live_content) in dependent {
        let next = live_revision.checked_add(1).ok_or_else(Problem::invalid)?;
        live_content["revision"] = json!(next);
        live_content["status"] = json!("ended");
        live_content["relatedArticleIds"] = json!([]);
        live_content["headline"] = json!("Coverage withdrawn");
        live_content["summary"] =
            json!("This coverage was withdrawn because supporting material is no longer eligible.");
        if let Some(updates) = live_content["updates"].as_array_mut() {
            for update in updates {
                update["text"] = json!(
                    "This update was withdrawn because its supporting material is no longer eligible."
                );
                update["sources"] = json!([{"id":id,"publisher":"Red Letter","url":notice_url}]);
            }
        }
        // Safety redaction is independent of ordinary publication validation.
        sqlx::query("UPDATE live_events SET revision=$2,content=$3 WHERE id=$1")
            .bind(&live_id)
            .bind(next)
            .bind(&live_content)
            .execute(&mut *db)
            .await?;
        sqlx::query("INSERT INTO live_revisions VALUES ($1,$2,$3)")
            .bind(&live_id)
            .bind(next)
            .bind(&live_content)
            .execute(&mut *db)
            .await?;
        invalidate(db, "live", &live_id).await?;
    }
    Ok(false)
}

#[derive(Clone)]
struct Evidence {
    at: DateTime<Utc>,
    snapshots: Vec<String>,
    images: Vec<String>,
}

#[derive(Clone)]
struct BundleEntry {
    article: Value,
    evidence: Evidence,
    assignment: Option<String>,
    assignment_version: Option<i32>,
}

impl BundleEntry {
    fn json(&self) -> Value {
        json!({
            "article":self.article, "evidenceAt":timestamp(self.evidence.at),
            "assignmentId":self.assignment, "assignmentVersion":self.assignment_version,
            "snapshotIds":self.evidence.snapshots,
            "imageCandidateIds":self.evidence.images
        })
    }
}

fn bundle_ids(value: Option<&Value>, required: bool) -> ApiResult<Vec<String>> {
    let Some(value) = value else {
        return if required {
            Err(Problem::invalid())
        } else {
            Ok(Vec::new())
        };
    };
    let values = list(value)?;
    let mut result = Vec::with_capacity(values.len());
    let mut seen = HashSet::new();
    for value in values {
        let id = value
            .as_str()
            .filter(|id| valid_id(id))
            .ok_or_else(Problem::invalid)?;
        if !seen.insert(id) {
            return Err(Problem::invalid());
        }
        result.push(id.to_owned());
    }
    if required && result.is_empty() {
        return Err(Problem::invalid());
    }
    Ok(result)
}

fn bundle_entry(contract: &Contract, value: &Value) -> ApiResult<BundleEntry> {
    let fields = value.as_object().ok_or_else(Problem::invalid)?;
    if fields.keys().any(|key| {
        ![
            "article",
            "evidenceAt",
            "assignmentId",
            "assignmentVersion",
            "snapshotIds",
            "imageCandidateIds",
        ]
        .contains(&key.as_str())
    }) {
        return Err(Problem::invalid());
    }
    let article = contract.normalize("Article", value["article"].clone())?;
    validate(Command::Article, &article)?;
    let assignment = match value.get("assignmentId") {
        None | Some(Value::Null) => None,
        Some(id) => Some(
            id.as_str()
                .filter(|id| valid_id(id))
                .ok_or_else(Problem::invalid)?
                .to_owned(),
        ),
    };
    let assignment_version = match value.get("assignmentVersion") {
        None | Some(Value::Null) => None,
        Some(version) => {
            let version = version
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .filter(|v| *v > 0)
                .ok_or_else(Problem::invalid)?;
            if assignment.is_none() {
                return Err(Problem::invalid());
            }
            Some(version)
        }
    };
    Ok(BundleEntry {
        article,
        evidence: Evidence {
            at: utc(&value["evidenceAt"])?,
            snapshots: bundle_ids(value.get("snapshotIds"), true)?,
            images: bundle_ids(value.get("imageCandidateIds"), false)?,
        },
        assignment,
        assignment_version,
    })
}

async fn allowed(db: &mut PgConnection, evidence: &Evidence, article: &Value) -> ApiResult<()> {
    // A claimed cutoff cannot precede the actual retrieval of any snapshot.
    let observed: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM source_snapshots WHERE id = ANY($1) AND fetched_at <= $2 FOR SHARE",
    )
    .bind(&evidence.snapshots)
    .bind(evidence.at)
    .fetch_all(&mut *db)
    .await?;
    if observed.len() != evidence.snapshots.len() {
        return Err(Problem::conflict(
            "Article evidence predates a referenced source snapshot.",
        ));
    }
    let permitted =
        crate::retrieval::publication_allowed(db, &evidence.snapshots, &evidence.images, article)
            .await
            .map_err(|error| {
                eprintln!("Could not check publication evidence: {error}");
                Problem::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "Publication evidence is temporarily unavailable.",
                )
            })?;
    if !permitted {
        return Err(Problem::conflict(
            "The article's sources or images are no longer eligible for publication.",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum AssignmentUse {
    Edition,
    Immediate,
}

fn assignment_status_allowed(status: Option<&str>, usage: AssignmentUse, replayed: bool) -> bool {
    match status {
        Some("ready" | "staged") => true,
        Some("validating") => matches!(usage, AssignmentUse::Immediate),
        Some("published") => replayed,
        _ => false,
    }
}

async fn validate_assignment(
    db: &mut PgConnection,
    entry: &BundleEntry,
    usage: AssignmentUse,
    replayed: bool,
) -> ApiResult<()> {
    lock_newsroom(db).await?;
    let article_id = entry.article["id"].as_str().ok_or_else(Problem::invalid)?;
    let rows: Vec<(String, String, i32)> = sqlx::query_as(
        "SELECT id, article_id, current_version FROM newsroom_assignments
         WHERE id = $1 OR article_id = $2 FOR SHARE",
    )
    .bind(entry.assignment.as_deref())
    .bind(article_id)
    .fetch_all(&mut *db)
    .await?;
    if rows.is_empty() {
        return Err(Problem::conflict("The newsroom assignment does not exist."));
    }
    let [(assignment, assigned_article, current)] = rows.as_slice() else {
        return Err(Problem::conflict(
            "The assignment and article identifiers do not match.",
        ));
    };
    if entry.assignment.as_ref() != Some(assignment)
        || assigned_article != article_id
        || entry.assignment_version != Some(*current)
    {
        return Err(Problem::conflict(
            "The newsroom assignment version is no longer current.",
        ));
    }
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM newsroom_assignment_versions
         WHERE assignment_id = $1 AND version = $2 FOR SHARE",
    )
    .bind(assignment)
    .bind(current)
    .fetch_optional(&mut *db)
    .await?;
    if !assignment_status_allowed(status.as_deref(), usage, replayed) {
        return Err(Problem::conflict(
            "The newsroom assignment is no longer ready for publication.",
        ));
    }
    // A version can have several draft attempts. Only its latest approved
    // draft may enter the edition or the immediate publication path.
    let draft: Option<(String, Value)> = sqlx::query_as(
        "SELECT id, entry FROM newsroom_drafts WHERE assignment_id = $1 AND version = $2
         ORDER BY attempt DESC LIMIT 1 FOR SHARE",
    )
    .bind(assignment)
    .bind(current)
    .fetch_optional(&mut *db)
    .await?;
    let Some((draft_id, saved)) = draft else {
        return Err(Problem::conflict(
            "The newsroom assignment has no approved draft.",
        ));
    };
    let decisions: Vec<bool> = sqlx::query_scalar(
        "SELECT COALESCE(decision='approve' AND policy_version='claims-v1'
            AND context_hash=(SELECT context_hash FROM newsroom_drafts WHERE id=$1), false)
         FROM newsroom_reviews WHERE draft_id=$1 FOR SHARE",
    )
    .bind(draft_id)
    .fetch_all(&mut *db)
    .await?;
    if decisions.as_slice() != [true] || saved != entry.json() {
        return Err(Problem::conflict(
            "The submitted article is not the latest approved newsroom draft.",
        ));
    }
    Ok(())
}

async fn current_evidence(
    db: &mut PgConnection,
    keys: &[String],
) -> ApiResult<HashMap<String, Evidence>> {
    let rows: Vec<(String, DateTime<Utc>, Vec<String>, Vec<String>)> = sqlx::query_as(
        "SELECT e.article_id, e.evidence_at, e.snapshot_ids, e.image_candidate_ids
         FROM article_revision_evidence e
         JOIN articles a ON a.id = e.article_id AND a.revision = e.revision
         WHERE e.article_id = ANY($1)",
    )
    .bind(keys)
    .fetch_all(&mut *db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, at, snapshots, images)| {
            (
                id,
                Evidence {
                    at,
                    snapshots,
                    images,
                },
            )
        })
        .collect())
}

async fn validate_references(
    db: &mut PgConnection,
    data: &Value,
    overlay: &HashMap<String, (Value, DateTime<Utc>)>,
    cutoff: DateTime<Utc>,
) -> ApiResult<()> {
    let mut references = Vec::new();
    for (section, groups) in data["groupsBySection"]
        .as_object()
        .ok_or_else(Problem::invalid)?
    {
        for group in list(groups)? {
            references.extend(
                ids(&group["articleIds"])
                    .into_iter()
                    .map(|id| (section, id)),
            );
        }
    }
    let keys: Vec<_> = references.iter().map(|(_, id)| id.clone()).collect();
    let articles = articles(db, &keys).await?;
    let evidence = current_evidence(db, &keys).await?;
    let archived_cutoffs: HashMap<String, DateTime<Utc>> = sqlx::query_as(
        "SELECT article_id, evidence_at FROM news_drafts WHERE article_id = ANY($1)",
    )
    .bind(&keys)
    .fetch_all(&mut *db)
    .await?
    .into_iter()
    .collect();
    for (section, id) in references {
        let (article, at) =
            if let Some((article, at)) = overlay.get(&id) {
                (article, *at)
            } else {
                let article = articles.get(&id).ok_or_else(|| Problem::conflict(
                "Every referenced article must be publicly readable or included in the bundle.",
            ))?;
                let at = if let Some(record) = evidence.get(&id) {
                    // articles() already checked current text rights and removed
                    // individually revoked images from the public projection.
                    record.at
                } else if let Some(at) = archived_cutoffs.get(&id) {
                    *at
                } else {
                    utc(&article["updatedAt"])?
                };
                (article, at)
            };
        if section != "frontpage" && !ids(&article["sectionSlugs"]).contains(section) {
            return Err(Problem::conflict(&format!(
                "Article selection does not match the {section} section."
            )));
        }
        if at > cutoff {
            return Err(Problem::conflict(
                "Edition evidence must be available by the editorial cutoff.",
            ));
        }
    }
    Ok(())
}

async fn activate(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
    activate_at(db, id, data, utc(&data["scheduledAt"])?).await
}

async fn activate_at(
    db: &mut PgConnection,
    id: &str,
    data: &Value,
    cutoff: DateTime<Utc>,
) -> ApiResult<bool> {
    validate(Command::Edition, data)?;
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
    validate_desk_coverage(data, now)?;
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
    validate_references(db, data, &HashMap::new(), cutoff).await?;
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
    validate(Command::Stage, data)?;
    validate_desk_coverage(data, Utc::now())?;
    let scheduled = utc(&data["scheduledAt"])?;
    let current = slot(Utc::now());
    if ![current, current + Duration::hours(12)].contains(&scheduled) {
        return Err(Problem::conflict(
            "Stage an edition for the current or next UTC slot.",
        ));
    }
    // Direct staging has no private evidence overlay. Validate every public
    // reference against the same slot cutoff used on activation.
    validate_references(db, data, &HashMap::new(), scheduled).await?;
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
    let previous: Option<(Value, Option<Value>)> =
        sqlx::query_as("SELECT content, bundle FROM staged_editions WHERE scheduled_at = $1")
            .bind(scheduled)
            .fetch_optional(&mut *db)
            .await?;
    if previous
        .as_ref()
        .is_some_and(|(_, bundle)| bundle.is_some())
    {
        return Err(Problem::conflict(
            "This slot contains a privately staged article bundle.",
        ));
    }
    if previous
        .as_ref()
        .is_some_and(|(content, _)| content == data)
    {
        return Ok(true);
    }
    sqlx::query(
        "INSERT INTO staged_editions (scheduled_at, content, bundle) VALUES ($1, $2, NULL)
        ON CONFLICT (scheduled_at) DO UPDATE SET content = EXCLUDED.content, bundle = NULL",
    )
    .bind(scheduled)
    .bind(data)
    .execute(db)
    .await?;
    Ok(false)
}

async fn prepare_entry(
    db: &mut PgConnection,
    entry: &BundleEntry,
    now: DateTime<Utc>,
    usage: AssignmentUse,
) -> ApiResult<BundleEntry> {
    let id = entry.article["id"].as_str().ok_or_else(Problem::invalid)?;
    if entry.evidence.at > now {
        return Err(Problem::conflict(
            "Article evidence cannot be in the future.",
        ));
    }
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
    let prior: Option<(i32, Value, Option<Value>)> =
        sqlx::query_as("SELECT revision, content, withdrawal FROM articles WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *db)
            .await?;
    if prior
        .as_ref()
        .is_some_and(|(_, _, withdrawn)| withdrawn.is_some())
    {
        return Err(Problem::conflict(
            "A withdrawn article cannot be republished.",
        ));
    }
    let replayed = prior
        .as_ref()
        .is_some_and(|(rev, _, _)| revision(&entry.article).ok() == Some(*rev));
    let mut article = entry.article.clone();
    match prior {
        Some((rev, content, _)) if revision(&article)? == rev => {
            // An already published article keeps its actual timestamps.
            article["publishedAt"] = content["publishedAt"].clone();
            article["updatedAt"] = content["updatedAt"].clone();
            if article != content {
                return Err(Problem::conflict(
                    "Supply the next revision or the identical published article.",
                ));
            }
        }
        Some((rev, content, _)) => {
            if i64::from(revision(&article)?) != i64::from(rev) + 1 {
                return Err(Problem::conflict("Supply the next article revision."));
            }
            article["publishedAt"] = content["publishedAt"].clone();
            article["updatedAt"] = json!(timestamp(now));
            check_update(Some(&(rev, content.clone())), &article)?;
            if !list(&article["corrections"])?.starts_with(list(&content["corrections"])?) {
                return Err(Problem::conflict(
                    "Existing correction notes must remain in the revision history.",
                ));
            }
        }
        None => {
            if revision(&article)? != 1 || !list(&article["corrections"])?.is_empty() {
                return Err(Problem::conflict(
                    "A new article must start at revision one without corrections.",
                ));
            }
            article["publishedAt"] = json!(timestamp(now));
            article["updatedAt"] = json!(timestamp(now));
        }
    }
    validate(Command::Article, &article)?;
    validate_assignment(db, entry, usage, replayed).await?;
    if replayed {
        verify_saved_evidence(db, entry).await?;
    }
    allowed(db, &entry.evidence, &article).await?;
    Ok(BundleEntry {
        article,
        evidence: entry.evidence.clone(),
        assignment: entry.assignment.clone(),
        assignment_version: entry.assignment_version,
    })
}

// Resolve drafts against the current public revisions without writing anything.
// The same checks run again when the scheduler activates the staged bundle.
async fn preview_bundle(
    db: &mut PgConnection,
    edition: &Value,
    entries: &[BundleEntry],
    now: DateTime<Utc>,
    cutoff: DateTime<Utc>,
) -> ApiResult<Vec<BundleEntry>> {
    validate(Command::Stage, edition)?;
    validate_desk_coverage(edition, now)?;
    let referenced: HashSet<_> = edition["groupsBySection"]
        .as_object()
        .ok_or_else(Problem::invalid)?
        .values()
        .flat_map(|groups| groups.as_array().into_iter().flatten())
        .flat_map(|group| ids(&group["articleIds"]))
        .collect();
    let mut overlay = HashMap::new();
    let mut prepared = Vec::with_capacity(entries.len());
    for entry in entries {
        let id = entry.article["id"].as_str().ok_or_else(Problem::invalid)?;
        if !referenced.contains(id) || overlay.contains_key(id) {
            return Err(Problem::conflict(
                "Bundle articles must be unique and referenced by the edition.",
            ));
        }
        if entry.evidence.at > cutoff {
            return Err(Problem::conflict(
                "Article evidence was received after the editorial cutoff.",
            ));
        }
        let entry = prepare_entry(db, entry, now, AssignmentUse::Edition).await?;
        let article = &entry.article;
        overlay.insert(id.to_owned(), (article.clone(), entry.evidence.at));
        prepared.push(entry);
    }
    // Recheck under the publisher lock, including on activation. An article
    // may have been published since the newsroom prepared the plan.
    let candidates: Vec<_> = prepared.iter().map(|entry| &entry.article).collect();
    let fresh = fresh_article_ids(db, &candidates, now).await?;
    if fresh.is_empty() || !referenced.is_subset(&fresh) {
        return Err(Problem::conflict(
            "Every newsroom edition reference must be fresh, approved coverage.",
        ));
    }
    validate_references(db, edition, &overlay, cutoff).await?;
    Ok(prepared)
}

pub(crate) fn is_launch_bundle(bundle: &Value) -> bool {
    bundle
        .as_array()
        .and_then(|entries| entries.last())
        .is_some_and(|entry| entry.get("launchCutoff").is_some())
}

fn staged_items(bundle: &Value) -> ApiResult<(&[Value], Option<DateTime<Utc>>)> {
    let items = list(bundle)?;
    match items.last().and_then(|entry| entry.get("launchCutoff")) {
        Some(cutoff) => Ok((&items[..items.len() - 1], Some(utc(cutoff)?))),
        None => Ok((items, None)),
    }
}

fn check_launch_order(saved: &Value, cutoff: DateTime<Utc>) -> ApiResult<()> {
    if is_launch_bundle(saved) {
        let last = saved
            .as_array()
            .and_then(|entries| entries.last())
            .ok_or_else(Problem::invalid)?;
        if utc(&last["launchCutoff"])? > cutoff {
            return Err(Problem::conflict(
                "A newer launch edition has already been staged.",
            ));
        }
    }
    Ok(())
}

fn valid_launch_cutoff(
    scheduled: DateTime<Utc>,
    cutoff: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    cutoff <= now && slot(cutoff) == scheduled
}

pub(crate) enum PreviewSelection<'a> {
    Edition,
    Article(&'a str),
    Cards(&'a [String]),
    Image(&'a str),
}

pub(crate) struct StagedPreview {
    pub edition: Value,
    pub entries: Vec<PreviewEntry>,
}

pub(crate) struct PreviewEntry {
    pub article: Value,
    pub snapshots: Vec<String>,
}

/// Read the latest reviewed bundle for the local preview reader. Use the same
/// assignment, evidence and image checks as publication, without writing any
/// articles, changing the editorial cutoff or activating the edition.
pub(crate) async fn read_staged_preview(
    pool: &PgPool,
    selection: PreviewSelection<'_>,
) -> ApiResult<Option<StagedPreview>> {
    let mut db = locked(pool).await?;
    let now = Utc::now();
    let staged: Option<(Value, Value)> = sqlx::query_as(
        "SELECT content,bundle FROM staged_editions s
         WHERE s.scheduled_at >= $1 AND s.bundle IS NOT NULL
         AND NOT EXISTS (SELECT 1 FROM editions e WHERE e.scheduled_at >= s.scheduled_at)
         ORDER BY s.scheduled_at LIMIT 1",
    )
    .bind(slot(now))
    .fetch_optional(&mut *db)
    .await?;
    let Some((edition, bundle)) = staged else {
        return Ok(None);
    };
    let contract = publisher_contract()?;
    let references: HashSet<_> = edition["groupsBySection"]
        .as_object()
        .ok_or_else(Problem::invalid)?
        .values()
        .flat_map(|groups| groups.as_array().into_iter().flatten())
        .flat_map(|group| ids(&group["articleIds"]))
        .collect();
    let (entries, launch_cutoff) = staged_items(&bundle)?;
    let cutoff = match launch_cutoff {
        Some(cutoff) => cutoff,
        None => utc(&edition["scheduledAt"])?,
    };
    let mut approved = Vec::new();
    for value in entries {
        let Some(id) = value["article"]["id"].as_str() else {
            continue;
        };
        if !references.contains(id) {
            continue;
        }
        let requested = match selection {
            PreviewSelection::Edition => true,
            PreviewSelection::Article(article) => id == article,
            PreviewSelection::Cards(keys) => keys.iter().any(|key| key == id),
            PreviewSelection::Image(candidate) => ids(&value["imageCandidateIds"])
                .iter()
                .any(|id| id == candidate),
        };
        if !requested {
            continue;
        }
        let entry = bundle_entry(contract, value)?;
        if entry.evidence.at > cutoff {
            continue;
        }
        match prepare_entry(&mut db, &entry, now, AssignmentUse::Edition).await {
            Ok(_) => {
                let mut article = entry.article.clone();
                if matches!(selection, PreviewSelection::Article(_))
                    && article.get("paragraphCitations").is_none()
                {
                    let refs = sqlx::query_as(
                        "SELECT c.paragraph,c.position,c.source_id
                         FROM reviewed_draft_citations c JOIN newsroom_drafts d ON d.id=c.draft_id
                         WHERE d.assignment_id=$1 AND d.version=$2 AND d.entry=$3
                         ORDER BY c.paragraph,c.position",
                    )
                    .bind(&entry.assignment)
                    .bind(entry.assignment_version)
                    .bind(entry.json())
                    .fetch_all(&mut *db)
                    .await?;
                    attach_legacy_citations(&mut article, &refs);
                }
                article["isPreview"] = json!(true);
                approved.push(PreviewEntry {
                    article,
                    snapshots: entry.evidence.snapshots,
                });
            }
            Err(error) if error.0 == StatusCode::CONFLICT => continue,
            Err(error) => return Err(error),
        }
    }
    db.rollback().await?;
    Ok(Some(StagedPreview {
        edition,
        entries: approved,
    }))
}

/// Stage a complete edition and its private article revisions. Activation is
/// performed by the scheduler under the same publisher lock as manual writes.
pub(crate) async fn stage_bundle(
    db: &mut PgConnection,
    edition: &Value,
    articles: &[Value],
    launch_cutoff: Option<DateTime<Utc>>,
) -> ApiResult<bool> {
    let contract = publisher_contract()?;
    let edition = contract.normalize("EditionInput", edition.clone())?;
    validate(Command::Stage, &edition)?;
    let entries = articles
        .iter()
        .map(|value| bundle_entry(contract, value))
        .collect::<ApiResult<Vec<_>>>()?;
    let mut entries_json: Vec<_> = entries.iter().map(BundleEntry::json).collect();
    let scheduled = utc(&edition["scheduledAt"])?;
    let now = Utc::now();
    if let Some(cutoff) = launch_cutoff {
        if !valid_launch_cutoff(scheduled, cutoff, now) {
            return Err(Problem::conflict(
                "Launch cutoff must be in the current slot.",
            ));
        }
    }
    let cutoff = launch_cutoff.unwrap_or(scheduled);
    if let Some(cutoff) = launch_cutoff {
        // The database stores bundles as arrays. A final metadata entry
        // distinguishes a launch from a normal scheduled bundle.
        entries_json.push(json!({"launchCutoff":timestamp(cutoff)}));
    }
    let bundle = Value::Array(entries_json);
    let id = edition["id"].as_str().ok_or_else(Problem::invalid)?;
    require_publish_mode(db).await?;
    let prior: Option<(Value, Option<Value>)> =
        sqlx::query_as("SELECT content, bundle FROM staged_editions WHERE scheduled_at = $1")
            .bind(scheduled)
            .fetch_optional(&mut *db)
            .await?;
    let published: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at = $1 AND id = $2)",
    )
    .bind(scheduled)
    .bind(id)
    .fetch_one(&mut *db)
    .await?;
    // A normal planning pass must never replace a staged launch with the
    // earlier slot cutoff.
    if launch_cutoff.is_none()
        && prior
            .as_ref()
            .is_some_and(|(_, saved)| saved.as_ref().is_some_and(is_launch_bundle))
    {
        return Err(Problem::conflict(
            "This slot contains a staged launch edition.",
        ));
    }
    if let (Some(cutoff), Some(saved)) = (
        launch_cutoff,
        prior.as_ref().and_then(|(_, saved)| saved.as_ref()),
    ) {
        check_launch_order(saved, cutoff)?;
    }
    if prior
        .as_ref()
        .is_some_and(|(content, saved)| content == &edition && saved.as_ref() == Some(&bundle))
    {
        // An exact published replay performs no writes. Its articles are no
        // longer new, so the pre-publication coverage check does not apply.
        if published {
            return Ok(true);
        }
        if scheduled < slot(Utc::now()) && !published {
            return Err(Problem::conflict("This edition slot has expired."));
        }
        preview_bundle(db, &edition, &entries, Utc::now(), cutoff).await?;
        return Ok(true);
    }
    let current = slot(Utc::now());
    if ![current, current + Duration::hours(12)].contains(&scheduled) {
        return Err(Problem::conflict(
            "Stage an edition for the current or next UTC slot.",
        ));
    }
    if prior
        .as_ref()
        .is_some_and(|(content, _)| content["id"] != id)
    {
        return Err(Problem::conflict(
            "This slot is already staged with another edition identifier.",
        ));
    }
    let occupied: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at >= $1 OR id = $2)
         OR EXISTS(SELECT 1 FROM staged_editions WHERE scheduled_at <> $1 AND content->>'id' = $2)",
    )
    .bind(scheduled)
    .bind(id)
    .fetch_one(&mut *db)
    .await?;
    if occupied {
        return Err(Problem::conflict(
            "This edition identifier or slot is already occupied.",
        ));
    }
    preview_bundle(db, &edition, &entries, Utc::now(), cutoff).await?;
    sqlx::query(
        "INSERT INTO staged_editions (scheduled_at, content, bundle) VALUES ($1, $2, $3)
         ON CONFLICT (scheduled_at) DO UPDATE SET content = EXCLUDED.content, bundle = EXCLUDED.bundle",
    ).bind(scheduled).bind(&edition).bind(&bundle).execute(&mut *db).await?;
    Ok(false)
}

async fn record_evidence(db: &mut PgConnection, entry: &BundleEntry) -> ApiResult<()> {
    let id = entry.article["id"].as_str().ok_or_else(Problem::invalid)?;
    let rev = revision(&entry.article)?;
    sqlx::query(
        "INSERT INTO article_revision_evidence
         (article_id, revision, evidence_at, assignment_id, snapshot_ids, image_candidate_ids, assignment_version)
         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(rev)
    .bind(entry.evidence.at)
    .bind(&entry.assignment)
    .bind(&entry.evidence.snapshots)
    .bind(&entry.evidence.images)
    .bind(entry.assignment_version)
    .execute(&mut *db)
    .await?;
    verify_saved_evidence(db, entry).await
}

async fn verify_saved_evidence(db: &mut PgConnection, entry: &BundleEntry) -> ApiResult<()> {
    let matches: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM article_revision_evidence
         WHERE article_id=$1 AND revision=$2 AND evidence_at=$3
           AND assignment_id IS NOT DISTINCT FROM $4 AND snapshot_ids=$5
           AND image_candidate_ids=$6 AND assignment_version IS NOT DISTINCT FROM $7)",
    )
    .bind(entry.article["id"].as_str())
    .bind(revision(&entry.article)?)
    .bind(entry.evidence.at)
    .bind(&entry.assignment)
    .bind(&entry.evidence.snapshots)
    .bind(&entry.evidence.images)
    .bind(entry.assignment_version)
    .fetch_one(db)
    .await?;
    if !matches {
        return Err(Problem::conflict(
            "Published revision evidence cannot be changed.",
        ));
    }
    Ok(())
}

/// Publish an urgent verified article or correction through the publisher.
/// The same evidence checks and revision history apply as for an edition.
pub(crate) async fn publish_verified(db: &mut PgConnection, entry: &Value) -> ApiResult<bool> {
    let contract = publisher_contract()?;
    let entry = bundle_entry(contract, entry)?;
    require_publish_mode(db).await?;
    let entry = prepare_entry(db, &entry, Utc::now(), AssignmentUse::Immediate).await?;
    let id = entry.article["id"].as_str().ok_or_else(Problem::invalid)?;
    let replayed = write_article(db, id, &entry.article).await?;
    record_evidence(db, &entry).await?;
    Ok(replayed)
}

async fn activate_bundle(
    db: &mut PgConnection,
    edition: &Value,
    bundle: &Value,
) -> ApiResult<bool> {
    // activate_staged holds LOCK_ID and has checked publication mode.
    let now = Utc::now();
    if utc(&edition["scheduledAt"])? != slot(now) {
        return Err(Problem::conflict(
            "Only the current 00:00 or 12:00 UTC slot can be published.",
        ));
    }
    let contract = publisher_contract()?;
    let scheduled = utc(&edition["scheduledAt"])?;
    // Only internally staged launch bundles carry a separate editorial
    // cutoff. Validate it again on activation, including the slot boundary.
    let (items, launch_cutoff) = staged_items(bundle)?;
    let cutoff = if let Some(cutoff) = launch_cutoff {
        if !valid_launch_cutoff(scheduled, cutoff, now) {
            return Err(Problem::conflict("Invalid launch cutoff for this slot."));
        }
        cutoff
    } else {
        scheduled
    };
    let entries = items
        .iter()
        .map(|value| bundle_entry(contract, value))
        .collect::<ApiResult<Vec<_>>>()?;
    let prepared = preview_bundle(db, edition, &entries, now, cutoff).await?;
    for entry in &prepared {
        let id = entry.article["id"].as_str().ok_or_else(Problem::invalid)?;
        write_article(db, id, &entry.article).await?;
        record_evidence(db, entry).await?;
    }
    let id = edition["id"].as_str().ok_or_else(Problem::invalid)?;
    activate_at(db, id, edition, cutoff).await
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
    require_publish_mode(db).await?;
    write_live(db, id, data).await
}

async fn write_live(db: &mut PgConnection, id: &str, data: &Value) -> ApiResult<bool> {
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
    require_publish_mode(db).await?;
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

/// Revalidate a staged bundle before treating a plan as a replay.
pub(crate) async fn staged_bundle_valid(
    pool: &PgPool,
    scheduled: DateTime<Utc>,
) -> ApiResult<bool> {
    let mut db = locked(pool).await?;
    staged_bundle_valid_in(&mut db, scheduled).await
}

pub(crate) async fn staged_bundle_valid_in(
    db: &mut PgConnection,
    scheduled: DateTime<Utc>,
) -> ApiResult<bool> {
    let row: Option<(Value, Option<Value>)> =
        sqlx::query_as("SELECT content,bundle FROM staged_editions WHERE scheduled_at=$1")
            .bind(scheduled)
            .fetch_optional(&mut *db)
            .await?;
    let Some((edition, Some(bundle))) = row else {
        return Ok(false);
    };
    let contract = publisher_contract()?;
    let (items, launch_cutoff) = staged_items(&bundle)?;
    let cutoff = if let Some(cutoff) = launch_cutoff {
        if !valid_launch_cutoff(scheduled, cutoff, Utc::now()) {
            return Ok(false);
        }
        cutoff
    } else {
        scheduled
    };
    let entries = items
        .iter()
        .map(|value| bundle_entry(contract, value))
        .collect::<ApiResult<Vec<_>>>()?;
    match preview_bundle(db, &edition, &entries, Utc::now(), cutoff).await {
        Ok(_) => Ok(true),
        Err(error) if error.0 == StatusCode::CONFLICT => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) async fn activate_staged(pool: &PgPool) -> ApiResult<Option<String>> {
    let mut db = locked(pool).await?;
    require_publish_mode(&mut db).await?;
    let slot = slot(Utc::now());
    let staged: Option<(Value, Option<Value>)> = sqlx::query_as(
        "SELECT content, bundle FROM staged_editions s WHERE s.scheduled_at = $1
         AND NOT EXISTS (SELECT 1 FROM editions e WHERE e.scheduled_at = s.scheduled_at)",
    )
    .bind(slot)
    .fetch_optional(&mut *db)
    .await?;
    let Some((data, bundle)) = staged else {
        return Ok(None);
    };
    let id = data["id"].as_str().ok_or_else(Problem::invalid)?;
    if let Some(bundle) = bundle {
        activate_bundle(&mut db, &data, &bundle).await?;
    } else {
        if !legacy_fixture_allowed(&mut db).await? {
            return Err(Problem::conflict(
                "Legacy staged editions cannot be activated.",
            ));
        }
        activate(&mut db, id, &data).await?;
    }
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
            (60 - now.rem_euclid(60)) as u64,
        ))
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures_require_an_identifiable_disposable_database() {
        assert!(disposable_database("red_letter_test_newsroom_1"));
        for name in [
            "red_letter",
            "red_letter_test_",
            "red_letter_test_prod/live",
            "postgres",
        ] {
            assert!(!disposable_database(name));
        }
    }

    #[test]
    fn launch_cutoff_is_limited_to_the_current_slot_and_present() {
        let scheduled = "2026-12-30T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let now = "2026-12-30T15:30:00Z".parse::<DateTime<Utc>>().unwrap();
        assert!(valid_launch_cutoff(scheduled, scheduled, now));
        assert!(valid_launch_cutoff(scheduled, now, now));
        assert!(!valid_launch_cutoff(
            scheduled,
            now + Duration::seconds(1),
            now
        ));
        assert!(!valid_launch_cutoff(
            scheduled,
            scheduled - Duration::seconds(1),
            now
        ));
        assert!(!valid_launch_cutoff(
            scheduled + Duration::hours(12),
            now,
            now
        ));
    }

    #[test]
    fn only_a_final_launch_marker_identifies_a_launch_bundle() {
        assert!(!is_launch_bundle(&json!([])));
        assert!(!is_launch_bundle(&json!([{"article":{}}])));
        assert!(is_launch_bundle(&json!([
            {"article":{}},
            {"launchCutoff":"2026-12-30T15:30:00Z"}
        ])));
        assert!(!is_launch_bundle(&json!([
            {"launchCutoff":"2026-12-30T15:30:00Z"},
            {"article":{}}
        ])));
        let bundle = json!([{"article":{}}, {"launchCutoff":"2026-12-30T15:30:00Z"}]);
        let (entries, cutoff) = staged_items(&bundle).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(cutoff.map(timestamp).as_deref(), Some("2026-12-30T15:30:00Z"));
        assert!(staged_items(&json!([{"launchCutoff":null}])).is_err());
        assert!(staged_items(&json!({"launchCutoff":"2026-12-30T15:30:00Z"})).is_err());
        let normal = json!([{"launchCutoff":"invalid"}, {"article":{}}]);
        let (entries, cutoff) = staged_items(&normal).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(cutoff.is_none());
    }

    #[test]
    fn older_launch_plans_cannot_replace_newer_ones() {
        let cutoff = "2026-12-30T15:30:00Z".parse::<DateTime<Utc>>().unwrap();
        let saved = json!([{"launchCutoff":"2026-12-30T15:30:00Z"}]);
        assert!(check_launch_order(&saved, cutoff).is_ok());
        assert!(check_launch_order(&saved, cutoff + Duration::seconds(1)).is_ok());
        assert!(check_launch_order(&saved, cutoff - Duration::seconds(1)).is_err());
        assert!(check_launch_order(&json!([{"launchCutoff":"invalid"}]), cutoff).is_err());
        assert!(check_launch_order(&json!([]), cutoff).is_ok());
    }

    fn article_fixture() -> Value {
        json!({
            "id":"story-1", "revision":1, "headline":"A report", "kind":"news",
            "publishedAt":"2026-12-01T00:00:00Z", "updatedAt":"2026-12-01T00:00:00Z",
            "bodyMarkdown":"# Report\n\nFirst paragraph.\n\nSecond paragraph.",
            "sectionSlugs":["world"], "publicationByline":"Red Letter",
            "sources":[{"id":"source-1","publisher":"Example","url":"https://example.org/story"}]
        })
    }

    #[test]
    fn article_citations_follow_paragraph_and_source_order() {
        let contract = Contract::publisher().unwrap();
        let mut article = article_fixture();
        article["sources"].as_array_mut().unwrap().push(json!({
            "id":"source-2","publisher":"Other","url":"https://example.net/story"
        }));
        let mut article = contract.normalize("Article", article).unwrap();
        let original = article.clone();
        attach_legacy_citations(
            &mut article,
            &[
                (1, 1, "source-2".into()),
                (1, 2, "source-1".into()),
                (2, 1, "source-1".into()),
            ],
        );
        assert_eq!(article["sources"][0]["id"], "source-2");
        assert_eq!(
            article["paragraphCitations"],
            json!([
                {"paragraph":1,"sourceIds":["source-2","source-1"]},
                {"paragraph":2,"sourceIds":["source-1"]}
            ])
        );
        assert!(validate(Command::Article, &article).is_ok());
        article["paragraphCitations"][0]["sourceIds"] = json!(["source-1", "source-2"]);
        assert!(validate(Command::Article, &article).is_err());
        let mut incomplete = original.clone();
        attach_legacy_citations(&mut incomplete, &[(1, 1, "source-2".into())]);
        assert_eq!(incomplete, original);
    }

    #[test]
    fn bundle_entries_require_unique_evidence_and_validate_article() {
        let contract = Contract::publisher().unwrap();
        let entry = json!({
            "article":article_fixture(), "evidenceAt":"2026-12-01T05:30:00+05:30",
            "assignmentId":"assignment-1", "assignmentVersion":2,
            "snapshotIds":["ss_123"], "imageCandidateIds":[]
        });
        let parsed = bundle_entry(contract, &entry).unwrap();
        assert_eq!(timestamp(parsed.evidence.at), "2026-12-01T00:00:00Z");
        assert_eq!(parsed.assignment.as_deref(), Some("assignment-1"));
        assert_eq!(parsed.assignment_version, Some(2));
        assert_eq!(parsed.json()["assignmentVersion"], 2);
        assert_eq!(parsed.evidence.snapshots, ["ss_123"]);
        for invalid in [
            json!({"article":article_fixture(),"evidenceAt":"2026-12-01T00:00:00Z"}),
            json!({"article":article_fixture(),"evidenceAt":"2026-12-01T00:00:00Z","snapshotIds":["ss_1","ss_1"]}),
            json!({"article":article_fixture(),"evidenceAt":"2026-12-01T00:00:00Z","snapshotIds":["ss_1"],"extra":true}),
            json!({"article":article_fixture(),"evidenceAt":"2026-12-01T00:00:00Z","snapshotIds":["ss_1"],"assignmentVersion":1}),
            json!({"article":article_fixture(),"evidenceAt":"2026-12-01T00:00:00Z","snapshotIds":["ss_1"],"assignmentId":"a","assignmentVersion":0}),
            json!({"article":{},"evidenceAt":"2026-12-01T00:00:00Z","snapshotIds":["ss_1"]}),
        ] {
            assert!(bundle_entry(contract, &invalid).is_err());
        }
    }

    #[test]
    fn managed_publication_requires_publish_mode_and_current_ready_work() {
        assert!(!publish_mode(None, None));
        assert!(!publish_mode(Some("shadow"), Some("publish")));
        assert!(!publish_mode(Some("invalid"), Some("publish")));
        assert!(publish_mode(Some(" publish "), None));
        assert!(publish_mode(Some(" "), Some("publish")));
        assert!(assignment_status_allowed(
            Some("ready"),
            AssignmentUse::Edition,
            false
        ));
        assert!(assignment_status_allowed(
            Some("staged"),
            AssignmentUse::Edition,
            false
        ));
        assert!(!assignment_status_allowed(
            Some("validating"),
            AssignmentUse::Edition,
            false
        ));
        assert!(assignment_status_allowed(
            Some("validating"),
            AssignmentUse::Immediate,
            false
        ));
        assert!(!assignment_status_allowed(
            Some("published"),
            AssignmentUse::Immediate,
            false
        ));
        assert!(assignment_status_allowed(
            Some("published"),
            AssignmentUse::Immediate,
            true
        ));
        assert!(!assignment_status_allowed(
            Some("superseded"),
            AssignmentUse::Edition,
            true
        ));
    }

    #[test]
    fn inline_images_are_ordered_and_fit_body_paragraphs() {
        let contract = Contract::publisher().unwrap();
        let image = json!({"url":"https://example.org/image.jpg","alt":"A scene"});
        let mut article = article_fixture();
        article["inlineMedia"] = json!([
            {"afterParagraph":1,"image":image},
            {"afterParagraph":2,"image":image}
        ]);
        let normalized = contract.normalize("Article", article.clone()).unwrap();
        assert!(validate(Command::Article, &normalized).is_ok());
        article["inlineMedia"][1]["afterParagraph"] = json!(1);
        assert!(
            validate(
                Command::Article,
                &contract.normalize("Article", article.clone()).unwrap()
            )
            .is_err()
        );
        article["inlineMedia"][1]["afterParagraph"] = json!(3);
        assert!(
            validate(
                Command::Article,
                &contract.normalize("Article", article).unwrap()
            )
            .is_err()
        );
        assert_eq!(
            paragraph_count("# Heading\n\nOne line\ncontinued.\n\n```\ncode\n\ncode\n```\n\nTwo."),
            2
        );
    }

    #[test]
    fn manual_articles_cannot_reference_managed_media() {
        let mut article = article_fixture();
        article["image"] = json!({"url":"https://example.org/photo.jpg","alt":"Photo"});
        assert!(!uses_managed_media(&article));
        article["image"]["url"] = json!("https://reader.example/v1/media/ma_123?candidate=im_123");
        assert!(uses_managed_media(&article));
        article["image"]["url"] = json!("https://example.org/photo.jpg");
        article["inlineMedia"] = json!([{
            "afterParagraph":1,
            "image":{"url":"https://reader.example/prefix/v1/media/ma_123?candidate=im_123","alt":"Photo"}
        }]);
        assert!(uses_managed_media(&article));
        article["inlineMedia"][0]["image"]["url"] = json!("https://example.org/inline.jpg");
        assert!(!uses_managed_media(&article));
    }

    #[test]
    fn edition_requires_all_sections_and_no_duplicate_stories_in_a_section() {
        let groups: serde_json::Map<_, _> = SECTIONS
            .iter()
            .map(|section| {
                (
                    section.to_string(),
                    json!([{"id":section,"articleIds":["story-1"]}]),
                )
            })
            .collect();
        let mut edition =
            json!({"id":"issue-1","scheduledAt":"2026-12-01T00:00:00Z","groupsBySection":groups});
        assert!(validate(Command::Stage, &edition).is_ok());
        edition["groupsBySection"]["world"][0]["articleIds"] = json!(["story-1", "story-1"]);
        assert!(validate(Command::Stage, &edition).is_err());
        edition["groupsBySection"]
            .as_object_mut()
            .unwrap()
            .remove("world");
        assert!(validate(Command::Stage, &edition).is_err());
    }

    #[test]
    fn current_edition_can_have_empty_desks_but_requires_a_front_page() {
        let groups: serde_json::Map<_, _> = SECTIONS
            .iter()
            .map(|section| {
                let groups = if *section == "frontpage" || *section == "world" {
                    json!([{"id":section,"articleIds":["story-1"]}])
                } else {
                    json!([])
                };
                (section.to_string(), groups)
            })
            .collect();
        let edition =
            json!({"id":"issue-1","scheduledAt":"2026-12-01T00:00:00Z","groupsBySection":groups});
        let contract = Contract::publisher().unwrap();
        let normalized = contract.normalize("EditionInput", edition.clone()).unwrap();
        assert!(validate(Command::Stage, &normalized).is_ok());
        assert!(validate(Command::Edition, &normalized).is_ok());

        let mut no_frontpage = edition.clone();
        no_frontpage["groupsBySection"]["frontpage"] = json!([]);
        assert!(
            contract
                .normalize("EditionInput", no_frontpage.clone())
                .is_err()
        );
        assert!(validate(Command::Stage, &no_frontpage).is_err());
        let mut missing_desk = edition.clone();
        missing_desk["groupsBySection"]
            .as_object_mut()
            .unwrap()
            .remove("india");
        assert!(contract.normalize("EditionInput", missing_desk).is_err());
        let mut empty_group = edition;
        empty_group["groupsBySection"]["india"] = json!([{"id":"india","articleIds":[]}]);
        assert!(
            contract
                .normalize("EditionInput", empty_group.clone())
                .is_err()
        );
        assert!(validate(Command::Stage, &empty_group).is_err());
    }

    #[test]
    fn partial_desk_coverage_is_limited_to_the_current_slot() {
        let now = "2026-12-01T04:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let groups: serde_json::Map<_, _> = SECTIONS
            .iter()
            .map(|section| {
                let groups = if *section == "frontpage" {
                    json!([{"id":"lead","articleIds":["story-1"]}])
                } else {
                    json!([])
                };
                (section.to_string(), groups)
            })
            .collect();
        let mut edition =
            json!({"id":"issue-1","scheduledAt":"2026-12-01T00:00:00Z","groupsBySection":groups});
        assert!(validate_desk_coverage(&edition, now).is_ok());
        edition["scheduledAt"] = json!("2026-12-01T12:00:00Z");
        assert!(validate_desk_coverage(&edition, now).is_err());
        edition["scheduledAt"] = json!("2026-11-30T12:00:00Z");
        assert!(validate_desk_coverage(&edition, now).is_err());
        for section in SECTIONS {
            edition["groupsBySection"][section] = json!([{"id":section,"articleIds":["story-1"]}]);
        }
        edition["scheduledAt"] = json!("2026-12-01T12:00:00Z");
        assert!(validate_desk_coverage(&edition, now).is_ok());
    }

    #[test]
    fn new_coverage_excludes_existing_ids_and_recent_duplicate_stories() {
        let old = json!({"id":"old","headline":"Court approves national election challenge","kind":"news"});
        let duplicate = json!({"id":"copy","headline":"Court approves national election challenge","kind":"news"});
        let new = json!({"id":"new","headline":"Researchers map ocean temperatures near Antarctica","kind":"news"});
        let published = vec![("old".into(), old.clone(), true)];
        assert_eq!(
            fresh_ids(&[&old, &duplicate, &new], &published),
            HashSet::from(["new".to_owned()])
        );
        assert!(!distinct_new_coverage(&[], &published));
        assert!(!distinct_new_coverage(&[&old, &duplicate], &published));
        assert!(distinct_new_coverage(&[&duplicate, &new], &published));
        let historical = vec![("old".into(), old.clone(), false)];
        assert!(!distinct_new_coverage(&[&old], &historical));
        assert!(distinct_new_coverage(&[&duplicate], &historical));
    }

    #[tokio::test]
    #[ignore = "requires TEST_PUBLICATION_DATABASE_URL pointing to a disposable database"]
    async fn new_coverage_checks_published_rows() -> anyhow::Result<()> {
        use sqlx::Connection;
        let url = std::env::var("TEST_PUBLICATION_DATABASE_URL")?;
        let mut conn = PgConnection::connect(&url).await?;
        let name: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&mut conn)
            .await?;
        anyhow::ensure!(
            disposable_database(&name),
            "A disposable test database is required"
        );
        let mut tx = conn.begin().await?;
        sqlx::query("CREATE TEMP TABLE articles (id text PRIMARY KEY, content jsonb, withdrawal jsonb) ON COMMIT DROP")
            .execute(&mut *tx).await?;
        sqlx::query("SET LOCAL search_path = pg_temp, pg_catalog")
            .execute(&mut *tx)
            .await?;
        let now = Utc::now();
        let old = json!({"id":"old","headline":"Court approves national election challenge","kind":"news","updatedAt":timestamp(now)});
        sqlx::query("INSERT INTO articles(id,content) VALUES($1,$2)")
            .bind("old")
            .bind(&old)
            .execute(&mut *tx)
            .await?;
        let duplicate = json!({"id":"copy","headline":"Court approves national election challenge","kind":"news"});
        let new = json!({"id":"new","headline":"Researchers map ocean temperatures near Antarctica","kind":"news"});
        assert!(
            !has_new_coverage(&mut tx, &[&old, &duplicate], now)
                .await
                .unwrap()
        );
        assert!(
            has_new_coverage(&mut tx, &[&duplicate, &new], now)
                .await
                .unwrap()
        );
        sqlx::query("UPDATE articles SET withdrawal='{}'::jsonb WHERE id='old'")
            .execute(&mut *tx)
            .await?;
        assert!(!has_new_coverage(&mut tx, &[&old], now).await.unwrap());
        tx.rollback().await?;
        Ok(())
    }
}
