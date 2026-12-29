use crate::{
    Problem, SECTIONS,
    contract::Contract,
    feeds::{self, Report},
    publication, slot, source_body,
    synthesis::{self, Evidence},
    timestamp, utc,
};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, Utc};
use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool, Row};
use std::{
    collections::{BTreeSet, HashSet},
    env,
    time::Duration as StdDuration,
};

const CLUSTER_LOCK: i64 = crate::LOCK_ID + 1;
const DRAFTS_PER_SECTION: i64 = 3;
fn evidence_age() -> Duration {
    let days = if enabled("RED_LETTER_PILOT_BACKFILL") {
        env::var("RED_LETTER_PILOT_BACKFILL_DAYS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(3)
            .clamp(3, 30)
    } else {
        3
    };
    Duration::days(days)
}

fn stable_id(prefix: &str, value: &str) -> String {
    let digest = format!("{:x}", Sha256::digest(value.as_bytes()));
    format!("{prefix}-{}", &digest[..32])
}

fn title_tokens(title: &str) -> BTreeSet<String> {
    title
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| {
            (word.len() >= 3 || word.chars().all(|ch| ch.is_ascii_digit()))
                && !word.is_empty()
                && !matches!(
                    *word,
                    "the"
                        | "and"
                        | "for"
                        | "with"
                        | "after"
                        | "from"
                        | "into"
                        | "over"
                        | "this"
                        | "that"
                        | "has"
                        | "have"
                )
        })
        .map(str::to_owned)
        .collect()
}

fn same_story(left: &BTreeSet<String>, right: &BTreeSet<String>) -> bool {
    let overlap = left.intersection(right).count();
    let numbers = |tokens: &BTreeSet<String>| {
        tokens
            .iter()
            .filter(|word| !word.is_empty() && word.chars().all(|ch| ch.is_ascii_digit()))
            .cloned()
            .collect::<BTreeSet<_>>()
    };
    let a = numbers(left);
    let b = numbers(right);
    if !a.is_empty() && !b.is_empty() && a != b {
        return false;
    }
    overlap >= 4 && overlap * 100 >= left.union(right).count() * 65
}

fn near_duplicate(previous: &BTreeSet<String>, candidate: &BTreeSet<String>) -> bool {
    same_story(previous, candidate) && candidate.difference(previous).count() < 2
}

fn feed_client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("Red Letter pilot RSS reader")
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(StdDuration::from_secs(6))
        .timeout(StdDuration::from_secs(14))
        .build()?)
}

async fn ingest(pool: &PgPool, client: &Client) -> Result<Value> {
    let source_registry = registry()?;
    let policies = feeds::source_policies(&source_registry)?;
    sync_source_policies(pool, &policies).await?;
    let outcome = feeds::fetch_all(client, &source_registry).await?;
    let mut counts = Vec::new();
    let mut successful = 0;
    for entry in outcome {
        let mut tx = pool.begin().await?;
        let error_code = entry.error_code;
        let (state, count, inserted) = match entry.result {
            Ok(reports) => {
                successful += 1;
                let mut inserted = 0i32;
                for report in &reports {
                    inserted += save_report(&mut tx, report).await? as i32;
                }
                ("ok", reports.len() as i32, inserted)
            }
            Err(_) => ("error", 0, 0),
        };
        sqlx::query(
            "INSERT INTO feed_health (source_id,attempted_at,succeeded_at,report_count,new_count,state,error_code)
             VALUES ($1, now(), CASE WHEN $2 = 'ok' THEN now() END, $3, $4, $2, $5)
             ON CONFLICT (source_id) DO UPDATE SET attempted_at = EXCLUDED.attempted_at,
                 succeeded_at = COALESCE(EXCLUDED.succeeded_at, feed_health.succeeded_at),
                 report_count = EXCLUDED.report_count, new_count = EXCLUDED.new_count,
                 state = EXCLUDED.state, error_code = EXCLUDED.error_code",
        )
        .bind(&entry.source_id).bind(state).bind(count).bind(inserted).bind(error_code)
        .execute(&mut *tx).await?;
        tx.commit().await?;
        counts.push(json!({"id":entry.source_id,"state":state,"fetched":count,"new":inserted,"errorCode":error_code}));
    }
    if successful == 0 {
        bail!("No feeds could be fetched successfully. Prior reports and editions are retained.");
    }
    Ok(json!({"feeds": counts}))
}

async fn sync_source_policies(
    pool: &PgPool,
    policies: &std::collections::HashMap<String, feeds::SourcePolicy>,
) -> Result<()> {
    let policy_rows = json!(
        policies
            .iter()
            .map(|(source_id, policy)| json!({
                "source_id":source_id,
                "public_reuse":policy.public_reuse,
                "synthesis_allowed":policy.synthesis_allowed
            }))
            .collect::<Vec<_>>()
    );
    let active_ids = policies.keys().cloned().collect::<Vec<_>>();
    let mut tx = publication::locked(pool).await.map_err(as_error)?;
    sqlx::query(
        "WITH source_policies AS (
             SELECT * FROM jsonb_to_recordset($1::jsonb)
                 AS configured(source_id text, public_reuse boolean, synthesis_allowed boolean)
         )
         UPDATE feed_reports report
         SET public_reuse = configured.public_reuse,
             synthesis_allowed = configured.synthesis_allowed
         FROM source_policies configured
         WHERE report.source_id = configured.source_id
           AND (report.public_reuse IS DISTINCT FROM configured.public_reuse
                OR report.synthesis_allowed IS DISTINCT FROM configured.synthesis_allowed)",
    )
    .bind(policy_rows)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE feed_reports SET public_reuse = false, synthesis_allowed = false
         WHERE source_id <> ALL($1) AND (public_reuse OR synthesis_allowed)",
    )
    .bind(&active_ids)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

fn registry() -> Result<String> {
    if let Some(path) = env::var_os("RED_LETTER_FEED_REGISTRY") {
        let file = std::fs::File::open(path).context("Open configured feed registry")?;
        let mut content = String::new();
        use std::io::Read;
        file.take(256 * 1024 + 1).read_to_string(&mut content)?;
        if content.len() > 256 * 1024 {
            bail!("Feed registry exceeds 256 KiB");
        }
        Ok(content)
    } else {
        Ok(include_str!("../feeds.json").into())
    }
}

async fn save_report(db: &mut PgConnection, report: &Report) -> Result<u64, sqlx::Error> {
    if !SECTIONS[1..].contains(&report.section.as_str()) {
        return Ok(0);
    }
    let now = Utc::now();
    let published = report
        .published_at
        .filter(|time| *time <= now + Duration::minutes(5));
    // URL collisions keep the first source's evidence and rights classification.
    let result = sqlx::query(
        "INSERT INTO feed_reports (id, url, source_id, publisher, headline, summary, source_published_at, section, public_reuse, synthesis_allowed)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
         ON CONFLICT (url) DO NOTHING",
    ).bind(stable_id("report", &report.url)).bind(&report.url).bind(&report.source_id)
     .bind(&report.publisher).bind(&report.headline).bind(&report.summary).bind(published)
     .bind(&report.section).bind(report.public_reuse).bind(report.synthesis_allowed).execute(db).await?;
    Ok(result.rows_affected())
}

async fn cluster(pool: &PgPool) -> Result<usize> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(CLUSTER_LOCK)
        .execute(&mut *tx)
        .await?;
    let recent = sqlx::query_as::<_, (String, String, DateTime<Utc>, String, bool, bool)>(
        "SELECT c.id, f.headline, COALESCE(f.source_published_at,f.discovered_at), f.section, f.public_reuse, f.synthesis_allowed
         FROM news_clusters c JOIN feed_reports f ON f.id = c.anchor_report_id
         WHERE c.created_at > now() - interval '4 days' ORDER BY c.created_at, c.id LIMIT 6000",
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut anchors: Vec<_> = recent
        .into_iter()
        .map(
            |(id, headline, time, section, public_reuse, synthesis_allowed)| {
                (
                    id,
                    title_tokens(&headline),
                    time,
                    section,
                    public_reuse,
                    synthesis_allowed,
                )
            },
        )
        .collect();
    let incoming = sqlx::query_as::<_, (String, String, DateTime<Utc>, String, bool, bool)>(
        "SELECT f.id, f.headline, COALESCE(f.source_published_at, f.discovered_at), f.section, f.public_reuse, f.synthesis_allowed FROM feed_reports f
         WHERE f.discovered_at > now() - interval '3 days'
           AND COALESCE(f.source_published_at,f.discovered_at) > $1
           AND NOT EXISTS (SELECT 1 FROM news_cluster_reports r WHERE r.report_id = f.id)
         ORDER BY f.discovered_at, f.id LIMIT 800",
    ).bind(Utc::now() - evidence_age()).fetch_all(&mut *tx).await?;
    let count = incoming.len();
    for (report, headline, time, section, public_reuse, synthesis_allowed) in incoming {
        let tokens = title_tokens(&headline);
        let matching = anchors.iter().find(
            |(
                _,
                previous,
                previous_time,
                previous_section,
                previous_public_reuse,
                previous_synthesis_allowed,
            )| {
                previous_section == &section
                    && previous_public_reuse == &public_reuse
                    && previous_synthesis_allowed == &synthesis_allowed
                    && (time - *previous_time).abs() <= Duration::hours(36)
                    && same_story(&tokens, previous)
            },
        );
        let id = if let Some((id, _, _, _, _, _)) = matching {
            id.clone()
        } else {
            let id = stable_id("news", &report);
            sqlx::query("INSERT INTO news_clusters (id, anchor_report_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
                .bind(&id).bind(&report).execute(&mut *tx).await?;
            anchors.push((
                id.clone(),
                tokens,
                time,
                section,
                public_reuse,
                synthesis_allowed,
            ));
            id
        };
        sqlx::query("INSERT INTO news_cluster_reports VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(report)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(count)
}

#[derive(Debug)]
struct StoryReport {
    id: String,
    publisher: String,
    source_id: String,
    url: String,
    headline: String,
    summary: Option<String>,
    published: Option<DateTime<Utc>>,
    discovered: DateTime<Utc>,
}

impl StoryReport {
    fn evidence(&self) -> Evidence {
        Evidence {
            id: self.id.clone(),
            publisher: self.publisher.clone(),
            url: self.url.clone(),
            headline: self.headline.clone(),
            summary: self.summary.clone(),
        }
    }

    fn public_source(&self) -> Value {
        json!({"id": self.id,"publisher":self.publisher,"url":self.url,"title":self.headline,
            "publishedAt": self.published.map(timestamp)})
    }
}

async fn evidence(pool: &PgPool, id: &str) -> Result<Vec<StoryReport>> {
    let rows = sqlx::query(
        "SELECT f.* FROM news_cluster_reports r JOIN feed_reports f ON f.id = r.report_id
         WHERE r.cluster_id = $1 ORDER BY f.discovered_at, f.id LIMIT 12",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(StoryReport {
                id: row.try_get("id")?,
                publisher: row.try_get("publisher")?,
                source_id: row.try_get("source_id")?,
                url: row.try_get("url")?,
                headline: row.try_get("headline")?,
                summary: row.try_get("summary")?,
                published: row.try_get("source_published_at")?,
                discovered: row.try_get("discovered_at")?,
            })
        })
        .collect()
}

async fn candidates(pool: &PgPool) -> Result<Vec<(String, String)>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(CLUSTER_LOCK)
        .execute(&mut *tx)
        .await?;
    let options = sqlx::query_as::<_, (String, String)>(
        "SELECT id, section FROM (
             SELECT c.id, f.section, row_number() OVER (
                 PARTITION BY f.section ORDER BY COALESCE(f.source_published_at,f.discovered_at) DESC, c.id
             ) AS position
             FROM news_clusters c JOIN feed_reports f ON f.id = c.anchor_report_id
             WHERE c.retry_after <= now() AND c.created_at > now() - interval '3 days'
             AND NOT EXISTS (SELECT 1 FROM news_drafts d WHERE d.cluster_id = c.id)
             AND NOT EXISTS (
                 SELECT 1 FROM news_cluster_reports r JOIN feed_reports member ON member.id = r.report_id
                 WHERE r.cluster_id = c.id AND (
                     member.public_reuse IS DISTINCT FROM f.public_reuse
                     OR member.synthesis_allowed IS DISTINCT FROM f.synthesis_allowed
                 )
             )
             AND f.synthesis_allowed
         ) work WHERE position <= $1 ORDER BY position, section",
    ).bind(DRAFTS_PER_SECTION).fetch_all(&mut *tx).await?;
    let ids: Vec<_> = options.iter().map(|(id, _)| id.clone()).collect();
    sqlx::query(
        "UPDATE news_clusters SET retry_after = now() + interval '20 minutes' WHERE id = ANY($1)",
    )
    .bind(ids)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(options)
}

fn as_error(error: Problem) -> anyhow::Error {
    anyhow::anyhow!("{}", error.1["message"])
}

fn enabled(setting: &str) -> bool {
    env::var(setting).is_ok_and(|value| value == "true")
}

async fn draft_news(
    pool: &PgPool,
    client: &Client,
    source_client: &Client,
    contract: &Contract,
) -> Result<(usize, usize)> {
    let mut saved = 0;
    let mut held = 0;
    for (id, section) in candidates(pool).await? {
        let sources = evidence(pool, &id).await?;
        let mut inputs: Vec<_> = sources.iter().map(StoryReport::evidence).collect();
        let mut retrieved = Vec::new();
        // Source bodies are only sent to the optional editorial style, never reused as a raw public feed excerpt.
        if enabled("RED_LETTER_RETRIEVE_BODY")
            && env::var("RED_LETTER_SYNTHESIS_STYLE").as_deref() == Ok("editorial")
            && env::var("RED_LETTER_SYNTHESIS_URL").is_ok_and(|url| !url.trim().is_empty())
        {
            for (report, input) in sources.iter().zip(&mut inputs).take(3) {
                match source_body::fetch(source_client, &report.source_id, &report.url).await {
                    Ok(Some(body)) => {
                        input.summary = Some(body);
                        retrieved.push(report.id.clone());
                    }
                    Ok(None) => {}
                    Err(_) => {
                        eprintln!("A configured content API failed; using its feed evidence.")
                    }
                }
            }
        }
        let draft = match synthesis::draft(client, &inputs).await {
            Ok(draft) => draft,
            Err(_) => {
                held += 1;
                continue;
            }
        };
        let now = Utc::now();
        let Some(cutoff) = sources
            .iter()
            .map(|report| {
                if enabled("RED_LETTER_PILOT_BACKFILL") {
                    report
                        .published
                        .filter(|time| *time <= report.discovered)
                        .unwrap_or(report.discovered)
                } else {
                    report.discovered
                }
            })
            .max()
        else {
            continue;
        };
        let time = timestamp(now);
        let markdown = if enabled("RED_LETTER_PILOT_BACKFILL") && cutoff < now - Duration::days(3) {
            format!(
                "Local pilot backfill from source coverage dated {}.

{}",
                cutoff.format("%-d %B %Y"),
                draft.markdown
            )
        } else {
            draft.markdown
        };
        let body = json!({
            "id":id,"revision":1,"kind":"news","headline":draft.headline,
            "summary":draft.summary,"bodyMarkdown":markdown,"sectionSlugs":[section],
            "publicationByline":draft.byline,"publishedAt":time,"updatedAt":time,
            "sources":sources.iter().map(StoryReport::public_source).collect::<Vec<_>>(),
        });
        let normalized = match contract.normalize("Article", body) {
            Ok(value) => value,
            Err(_) => {
                held += 1;
                continue;
            }
        };
        let evidence = json!({"retrievedReportIds":retrieved, "sources":inputs.iter().map(|source|
            json!({"id":source.id,"headline":source.headline,"text":source.summary})).collect::<Vec<_>>()});
        saved += sqlx::query(
            "INSERT INTO news_drafts (article_id, cluster_id, evidence_at, content, evidence, requires_review)
             VALUES ($1,$1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
        ).bind(id).bind(cutoff).bind(normalized).bind(evidence).bind(draft.requires_review)
         .execute(pool).await?.rows_affected() as usize;
    }
    Ok((saved, held))
}

async fn commit_drafts(pool: &PgPool) -> Result<usize> {
    let mut tx = publication::locked(pool).await.map_err(as_error)?;
    let now = timestamp(Utc::now());
    let drafts = sqlx::query_as::<_, (String, Value)>(
        "SELECT d.article_id, d.content FROM news_drafts d
         WHERE d.evidence_at > $1
           AND (NOT d.requires_review OR d.approved_at IS NOT NULL)
           AND NOT EXISTS (SELECT 1 FROM articles a WHERE a.id = d.article_id)
           AND EXISTS (
               SELECT 1 FROM news_clusters c JOIN feed_reports anchor ON anchor.id = c.anchor_report_id
               WHERE c.id = d.cluster_id AND anchor.public_reuse AND anchor.synthesis_allowed
           )
           AND NOT EXISTS (
               SELECT 1 FROM news_cluster_reports r JOIN feed_reports member ON member.id = r.report_id
               WHERE r.cluster_id = d.cluster_id AND (NOT member.public_reuse OR NOT member.synthesis_allowed)
           )
         ORDER BY d.evidence_at DESC, d.article_id LIMIT 75",
    )
    .bind(Utc::now() - evidence_age())
    .fetch_all(&mut *tx)
    .await?;
    let mut published = 0;
    for (id, mut body) in drafts {
        body["publishedAt"] = json!(now);
        body["updatedAt"] = json!(now);
        if !publication::article(&mut tx, &id, &body)
            .await
            .map_err(as_error)?
        {
            published += 1;
        }
    }
    tx.commit().await?;
    Ok(published)
}

async fn edition_from_news(pool: &PgPool) -> Result<Value> {
    let mut tx = publication::locked(pool).await.map_err(as_error)?;
    let cutoff = slot(Utc::now());
    let already: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM editions WHERE scheduled_at = $1)
          OR EXISTS(SELECT 1 FROM staged_editions WHERE scheduled_at = $1 AND content->>'id' NOT LIKE 'news-edition-%')",
    ).bind(cutoff).fetch_one(&mut *tx).await?;
    if already {
        return Ok(json!({"state":"slot_already_managed","slot":timestamp(cutoff)}));
    }
    let rows = sqlx::query_as::<_, (String, String, i64, DateTime<Utc>)>(
        "SELECT id, section, source_count, evidence_at FROM (
             SELECT a.id, f.section, d.evidence_at,
             (SELECT count(DISTINCT source.publisher) FROM news_cluster_reports member
              JOIN feed_reports source ON source.id=member.report_id WHERE member.cluster_id=d.cluster_id) AS source_count,
             row_number() OVER (PARTITION BY f.section ORDER BY d.evidence_at DESC, a.id) AS position
             FROM news_drafts d JOIN articles a ON a.id = d.article_id
             JOIN news_clusters c ON c.id = d.cluster_id JOIN feed_reports f ON f.id = c.anchor_report_id
             WHERE d.evidence_at <= $1 AND d.evidence_at > $2
               AND a.withdrawal IS NULL AND a.content->'sectionSlugs' ? f.section
         ) stories WHERE position <= 4 ORDER BY position, section, id",
    ).bind(cutoff).bind(cutoff - evidence_age())
     .fetch_all(&mut *tx).await?;
    let mut groups = serde_json::Map::new();
    let mut lead = Vec::new();
    let mut missing = Vec::new();
    for section in &SECTIONS[1..] {
        let ids: Vec<_> = rows
            .iter()
            .filter(|(_, key, _, _)| key == section)
            .map(|(id, _, _, _)| id)
            .collect();
        if let Some(first) = ids.first() {
            let row = rows
                .iter()
                .find(|(id, _, _, _)| id == *first)
                .expect("selected lead exists");
            lead.push((*first, row.2, row.3));
            groups.insert(
                section.to_string(),
                json!([{"id":section,"heading":null,"articleIds":ids}]),
            );
        } else {
            missing.push(*section);
        }
    }
    if !missing.is_empty() {
        return Ok(json!({"state":"held","slot":timestamp(cutoff),"missingSections":missing}));
    }
    lead.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.cmp(b.0))
    });
    let lead: Vec<_> = lead.into_iter().map(|(id, _, _)| id).collect();
    groups.insert(
        "frontpage".into(),
        json!([
            {"id":"lead","heading":null,"articleIds":[lead[0]]},
            {"id":"top-stories","heading":"Top stories","articleIds":&lead[1..]}
        ]),
    );
    let id = format!("news-edition-{}", cutoff.format("%Y%m%d-%H"));
    let edition = json!({"id":id,"scheduledAt":timestamp(cutoff),"groupsBySection":groups});
    let replayed = publication::stage(&mut tx, &edition)
        .await
        .map_err(as_error)?;
    tx.commit().await?;
    Ok(json!({"state":"staged","id":id,"replayed":replayed}))
}

async fn catch_up(pool: &PgPool) -> Result<bool> {
    const BRIEFING: &str = "news-catch-up";
    let mut tx = publication::locked(pool).await.map_err(as_error)?;
    let prior: Option<(String, i32, Value, Vec<String>)> =
        sqlx::query_as("SELECT id, revision, content, invalidated_ids FROM briefing")
            .fetch_optional(&mut *tx)
            .await?;
    if prior.as_ref().is_some_and(|(id, _, _, _)| id != BRIEFING) {
        return Ok(false);
    }
    let latest = sqlx::query_as::<_, (String, Value, Option<String>, Option<Value>)>(
        "SELECT a.id, a.content, event.id, event.content FROM news_drafts d JOIN articles a ON a.id = d.article_id
         LEFT JOIN LATERAL (
             SELECT id, content FROM live_events
             WHERE content->>'status' = 'active' AND content->'relatedArticleIds' @> jsonb_build_array(a.id)
                 AND (content->>'updatedAt')::timestamptz > now() - interval '24 hours'
             ORDER BY (content->>'updatedAt')::timestamptz DESC, id LIMIT 1
         ) event ON true
         WHERE a.withdrawal IS NULL AND d.evidence_at > now() - interval '2 days'
         ORDER BY (event.id IS NOT NULL) DESC,
             (SELECT count(DISTINCT f.publisher) FROM news_cluster_reports r JOIN feed_reports f ON f.id=r.report_id
              WHERE r.cluster_id=d.cluster_id) DESC, d.evidence_at DESC, a.id LIMIT 5",
    ).fetch_all(&mut *tx).await?;
    let items: Vec<_> = latest
        .into_iter()
        .filter_map(|(id, content, event_id, event)| {
            if let (Some(event_id), Some(event)) = (event_id, event) {
                Some(
                    json!({"id":id,"headline":event["headline"],"summary":event["summary"],
                "target":{"kind":"live","id":event_id}}),
                )
            } else if content["summary"].is_string() {
                Some(
                    json!({"id":id,"headline":content["headline"],"summary":content["summary"],
                "target":{"kind":"article","id":id}}),
                )
            } else {
                None
            }
        })
        .collect();
    let revision = if let Some((_, revision, previous, excluded)) = &prior {
        let visible: Vec<_> = previous["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| {
                !item["id"]
                    .as_str()
                    .is_some_and(|id| excluded.iter().any(|value| value == id))
            })
            .cloned()
            .collect();
        if visible == items {
            return Ok(false);
        }
        revision.checked_add(1).context("Catch-up revision limit")?
    } else {
        if items.is_empty() {
            return Ok(false);
        }
        1
    };
    let briefing =
        json!({"id":BRIEFING,"revision":revision,"updatedAt":timestamp(Utc::now()),"items":items});
    publication::briefing(&mut tx, BRIEFING, &briefing)
        .await
        .map_err(as_error)?;
    tx.commit().await?;
    Ok(true)
}

fn has_live_term(headline: &str) -> bool {
    let tokens = title_tokens(headline);
    [
        "emergency",
        "evacuation",
        "earthquake",
        "flooding",
        "outbreak",
        "wildfire",
        "warning",
        "ongoing",
    ]
    .iter()
    .any(|term| tokens.contains(*term))
}

async fn live_news(pool: &PgPool, contract: &Contract) -> Result<usize> {
    if !enabled("RED_LETTER_AUTO_LIVE") {
        return Ok(0);
    }
    // Oldest outstanding membership first ensures a busy stream cannot starve older events.
    let jobs: Vec<String> = sqlx::query_scalar(
        "SELECT a.id FROM news_drafts d JOIN articles a ON a.id=d.article_id
         JOIN news_clusters c ON c.id=d.cluster_id JOIN feed_reports anchor ON anchor.id=c.anchor_report_id
         LEFT JOIN news_live_progress p ON p.article_id=a.id
         JOIN LATERAL (
             SELECT min(r.sequence) AS first_sequence FROM news_cluster_reports r
             JOIN feed_reports f ON f.id=r.report_id
             WHERE r.cluster_id=d.cluster_id AND r.sequence > COALESCE(p.last_sequence,0)
               AND f.public_reuse AND f.synthesis_allowed
               AND f.discovered_at > now() - interval '24 hours'
         ) work ON work.first_sequence IS NOT NULL
         WHERE a.withdrawal IS NULL AND anchor.public_reuse AND anchor.synthesis_allowed
           AND NOT EXISTS (
               SELECT 1 FROM news_cluster_reports r JOIN feed_reports f ON f.id=r.report_id
               WHERE r.cluster_id=d.cluster_id AND (NOT f.public_reuse OR NOT f.synthesis_allowed)
           )
           AND NOT COALESCE(p.saturated,false)
         ORDER BY work.first_sequence, a.id LIMIT 20",
    )
    .fetch_all(pool)
    .await?;
    let mut changed = 0;
    for article_id in jobs {
        let id = stable_id("live", &article_id);
        let mut tx = publication::locked(pool).await.map_err(as_error)?;
        // Re-read under the lock to honor a withdrawal or correction since job selection.
        let article: Option<Value> =
            sqlx::query_scalar("SELECT a.content FROM articles a JOIN news_drafts d ON a.id=d.article_id
             JOIN news_clusters c ON c.id=d.cluster_id JOIN feed_reports anchor ON anchor.id=c.anchor_report_id
             WHERE a.id=$1 AND a.withdrawal IS NULL AND anchor.public_reuse AND anchor.synthesis_allowed
               AND NOT EXISTS (
                   SELECT 1 FROM news_cluster_reports r JOIN feed_reports f ON f.id=r.report_id
                   WHERE r.cluster_id=d.cluster_id AND (NOT f.public_reuse OR NOT f.synthesis_allowed)
               )")
                .bind(&article_id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(article) = article else {
            continue;
        };
        // Re-read after acquiring the publisher lock: another worker may have completed it.
        let previous: Option<Value> =
            sqlx::query_scalar("SELECT content FROM live_events WHERE id=$1")
                .bind(&id)
                .fetch_optional(&mut *tx)
                .await?;
        let progress: Option<(i64, Option<DateTime<Utc>>, Value, Option<DateTime<Utc>>, Vec<String>)> =
            sqlx::query_as("SELECT last_sequence, baseline, publishers, live_term_at, pending_ids FROM news_live_progress WHERE article_id=$1")
                .bind(&article_id).fetch_optional(&mut *tx).await?;
        // Keep the upgrade watermark across every page, not only the first one.
        let default_baseline = previous
            .as_ref()
            .and_then(|value| utc(&value["updatedAt"]).ok());
        let (last, baseline, saved_publishers, mut term_at, mut pending) =
            progress.unwrap_or((0, default_baseline, json!([]), None, Vec::new()));
        let now = Utc::now();
        let cutoff = now - Duration::hours(24);
        let mut publishers: Vec<(String, DateTime<Utc>)> = saved_publishers
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| Some((item["name"].as_str()?.to_owned(), utc(&item["at"]).ok()?)))
            .filter(|(_, at)| *at > cutoff)
            .collect();
        if term_at.is_some_and(|at| at <= cutoff) {
            term_at = None;
        }
        // Pending candidates can age out independently while admission is waiting.
        pending = sqlx::query_scalar("SELECT id FROM feed_reports WHERE id=ANY($1) AND discovered_at > $2 AND public_reuse AND synthesis_allowed ORDER BY discovered_at,id")
            .bind(&pending).bind(cutoff).fetch_all(&mut *tx).await?;
        let rows = sqlx::query(
            "SELECT r.sequence, f.* FROM news_cluster_reports r JOIN feed_reports f ON f.id=r.report_id
             JOIN news_drafts d ON d.cluster_id=r.cluster_id
             WHERE d.article_id=$1 AND r.sequence > $2 AND f.public_reuse AND f.synthesis_allowed
               AND f.discovered_at > now() - interval '24 hours'
             ORDER BY r.sequence LIMIT 100")
            .bind(&article_id).bind(last).fetch_all(&mut *tx).await?;
        if rows.is_empty() {
            continue;
        }
        let mut reports = Vec::with_capacity(rows.len());
        let mut cursor = last;
        for row in rows {
            let sequence: i64 = row.try_get("sequence")?;
            reports.push((
                sequence,
                StoryReport {
                    id: row.try_get("id")?,
                    publisher: row.try_get("publisher")?,
                    source_id: row.try_get("source_id")?,
                    url: row.try_get("url")?,
                    headline: row.try_get("headline")?,
                    summary: row.try_get("summary")?,
                    published: row.try_get("source_published_at")?,
                    discovered: row.try_get("discovered_at")?,
                },
            ));
        }
        let existing: Vec<Value> = previous
            .as_ref()
            .and_then(|v| v["updates"].as_array())
            .cloned()
            .unwrap_or_default();
        if existing.len() >= 300 {
            // Preserve unconsumed work without repeatedly scheduling a full event.
            eprintln!(
                "Live event {article_id} reached its 300-update limit; later reports remain unprocessed."
            );
            sqlx::query("INSERT INTO news_live_progress (article_id,last_sequence,saturated) VALUES ($1,$2,true)
                ON CONFLICT (article_id) DO UPDATE SET saturated=true")
                .bind(&article_id).bind(last).execute(&mut *tx).await?;
            tx.commit().await?;
            continue;
        }
        let old: Vec<String> = existing
            .iter()
            .filter_map(|v| v["id"].as_str().map(str::to_owned))
            .collect();
        let mut seen_ids = old.clone();
        seen_ids.extend(pending.iter().cloned());
        let old_headlines: Vec<String> =
            sqlx::query_scalar("SELECT headline FROM feed_reports WHERE id=ANY($1)")
                .bind(&seen_ids)
                .fetch_all(&mut *tx)
                .await?;
        let mut seen: Vec<_> = old_headlines.iter().map(|h| title_tokens(h)).collect();
        for (sequence, report) in &reports {
            let prior_cursor = cursor;
            cursor = *sequence;
            if previous.is_none() {
                // The two most recent distinct publishers and most recent live term are
                // sufficient to evaluate the rolling 24-hour admission requirement.
                if let Some((_, at)) = publishers
                    .iter_mut()
                    .find(|(name, _)| name == &report.publisher)
                {
                    *at = (*at).max(report.discovered);
                } else {
                    publishers.push((report.publisher.clone(), report.discovered));
                }
                publishers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                publishers.truncate(2);
                if has_live_term(&report.headline) {
                    term_at =
                        Some(term_at.map_or(report.discovered, |at| at.max(report.discovered)));
                }
            }
            let tokens = title_tokens(&report.headline);
            if baseline.is_none_or(|time| report.discovered > time)
                && !seen_ids.contains(&report.id)
                && !seen.iter().any(|old| near_duplicate(old, &tokens))
            {
                if existing.len() + pending.len() >= 300 {
                    // Before admission, retain recent candidates when the bounded queue fills.
                    // Published entries cannot be removed, so full events stop below.
                    if previous.is_some() {
                        cursor = prior_cursor;
                        break;
                    }
                    let oldest: Option<(String, DateTime<Utc>)> = sqlx::query_as("SELECT id,discovered_at FROM feed_reports WHERE id=ANY($1) ORDER BY discovered_at,id LIMIT 1")
                        .bind(&pending).fetch_optional(&mut *tx).await?;
                    let Some((oldest_id, oldest_at)) = oldest else {
                        continue;
                    };
                    if oldest_at >= report.discovered {
                        continue;
                    }
                    pending.retain(|id| id != &oldest_id);
                    eprintln!("Live candidate limit reached; oldest pending report was dropped.");
                }
                seen.push(tokens);
                seen_ids.push(report.id.clone());
                pending.push(report.id.clone());
            }
        }
        let eligible = previous.is_some() || (publishers.len() >= 2 && term_at.is_some());
        let mut saturated = false;
        if eligible && !pending.is_empty() {
            // Bounded by the 300-entry live event limit, including candidates retained
            // from earlier pages before the event had enough corroboration.
            let rows = sqlx::query(
                "SELECT * FROM feed_reports WHERE id=ANY($1) ORDER BY array_position($1,id)",
            )
            .bind(&pending)
            .fetch_all(&mut *tx)
            .await?;
            let mut updates = existing;
            let current = timestamp(now);
            let first_time = previous
                .as_ref()
                .and_then(|v| v["publishedAt"].as_str())
                .unwrap_or(&current);
            let revision = previous
                .as_ref()
                .and_then(|v| v["revision"].as_i64())
                .unwrap_or(0)
                + 1;
            let mut newest = None;
            for row in rows {
                let item = StoryReport {
                    id: row.try_get("id")?,
                    publisher: row.try_get("publisher")?,
                    source_id: row.try_get("source_id")?,
                    url: row.try_get("url")?,
                    headline: row.try_get("headline")?,
                    summary: row.try_get("summary")?,
                    published: row.try_get("source_published_at")?,
                    discovered: row.try_get("discovered_at")?,
                };
                updates.push(json!({"id":item.id,"publishedAt":current,
                    "text":format!("{} reports: {}",item.publisher,item.headline),"sources":[item.public_source()]}));
                newest = Some(item);
            }
            let newest = newest.context("Pending report disappeared")?;
            saturated = updates.len() >= 300;
            if saturated {
                eprintln!(
                    "Live event {article_id} reached its 300-update limit; later reports remain unprocessed."
                );
            }
            let event = contract.normalize("LiveInput", json!({
                "id":id,"revision":revision,"headline":article["headline"],
                "summary":format!("Latest report from {}: {}",newest.publisher,newest.headline),
                "status":"active","publishedAt":first_time,"updatedAt":current,
                "updates":updates,"relatedArticleIds":[article_id]
            })).map_err(as_error)?;
            publication::live(&mut tx, &id, &event)
                .await
                .map_err(as_error)?;
            pending.clear();
            changed += 1;
        }
        let publishers = json!(
            publishers
                .iter()
                .map(|(name, at)| json!({"name":name,"at":timestamp(*at)}))
                .collect::<Vec<_>>()
        );
        sqlx::query("INSERT INTO news_live_progress (article_id,last_sequence,baseline,publishers,live_term_at,pending_ids,saturated)
            VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (article_id) DO UPDATE SET
            last_sequence=EXCLUDED.last_sequence, baseline=EXCLUDED.baseline,
            publishers=EXCLUDED.publishers,live_term_at=EXCLUDED.live_term_at,pending_ids=EXCLUDED.pending_ids,saturated=EXCLUDED.saturated")
            .bind(&article_id).bind(cursor).bind(baseline).bind(publishers).bind(term_at).bind(pending).bind(saturated)
            .execute(&mut *tx).await?;
        tx.commit().await?;
    }
    Ok(changed)
}

async fn status(pool: &PgPool) -> Result<Value> {
    let mut row: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'reports', (SELECT count(*) FROM feed_reports),
            'clusters', (SELECT count(*) FROM news_clusters),
            'drafts', (SELECT count(*) FROM news_drafts),
            'synthesisSources', (SELECT count(DISTINCT source_id) FROM feed_reports WHERE synthesis_allowed),
            'publicReuseSources', (SELECT count(DISTINCT source_id) FROM feed_reports WHERE public_reuse),
            'pendingReview', COALESCE((SELECT jsonb_agg(article_id ORDER BY article_id)
                FROM (SELECT article_id FROM news_drafts WHERE requires_review AND approved_at IS NULL
                      ORDER BY evidence_at DESC LIMIT 50) pending), '[]'::jsonb),
            'published', (SELECT count(*) FROM news_drafts d JOIN articles a ON d.article_id=a.id WHERE a.withdrawal IS NULL),
            'feeds', COALESCE((SELECT jsonb_agg(to_jsonb(h) ORDER BY source_id) FROM feed_health h), '[]'::jsonb),
            'coverage', COALESCE((SELECT jsonb_object_agg(section, reports) FROM (
                SELECT section,count(*) AS reports FROM feed_reports GROUP BY section
            ) s), '{}'::jsonb)
        )",
    ).fetch_one(pool).await?;
    let active_sources: HashSet<_> = feeds::source_policies(&registry()?)?.into_keys().collect();
    filter_feed_health(&mut row, &active_sources);
    Ok(row)
}

fn filter_feed_health(status: &mut Value, active_sources: &HashSet<String>) {
    if let Some(feeds) = status.get_mut("feeds").and_then(Value::as_array_mut) {
        feeds.retain(|feed| {
            feed.get("source_id")
                .and_then(Value::as_str)
                .is_some_and(|source_id| active_sources.contains(source_id))
        });
    }
}

async fn process(
    pool: &PgPool,
    client: &Client,
    source_client: &Client,
    publish: bool,
) -> Result<Value> {
    let source_policies = feeds::source_policies(&registry()?)?;
    sync_source_policies(pool, &source_policies).await?;
    let contract = Contract::new(true)?;
    let clustered = cluster(pool).await?;
    let (drafts, held) = draft_news(pool, client, source_client, &contract).await?;
    if !publish {
        return Ok(
            json!({"mode":"shadow","reportsClustered":clustered,"draftsCreated":drafts,"heldDrafts":held}),
        );
    }
    let published = commit_drafts(pool).await?;
    let live = live_news(pool, &contract).await?;
    let briefing = catch_up(pool).await?;
    let edition = edition_from_news(pool).await?;
    Ok(
        json!({"mode":"publish","reportsClustered":clustered,"draftsCreated":drafts,"heldDrafts":held,
        "articlesPublished":published,"liveUpdated":live,"catchUpChanged":briefing,"edition":edition}),
    )
}

pub async fn run(pool: &PgPool, args: &[String]) -> Result<()> {
    let client = feed_client()?;
    let synthesis_client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(StdDuration::from_secs(5))
        .timeout(StdDuration::from_secs(25))
        .build()?;
    match args[0].as_str() {
        "ingest" => println!("{}", ingest(pool, &client).await?),
        "draft-news" => println!(
            "{}",
            process(pool, &synthesis_client, &client, false).await?
        ),
        "publish-news" => println!("{}", process(pool, &synthesis_client, &client, true).await?),
        "news-status" => println!("{}", status(pool).await?),
        "news-draft" => {
            let id = args.get(1).context("news-draft <id>")?;
            let draft: Value = sqlx::query_scalar(
                "SELECT jsonb_build_object('draft', content, 'evidence', evidence,
                    'requiresReview', requires_review, 'approvedAt', approved_at)
                 FROM news_drafts WHERE article_id = $1",
            )
            .bind(id)
            .fetch_optional(pool)
            .await?
            .context("Unknown news draft")?;
            println!("{}", serde_json::to_string_pretty(&draft)?);
        }
        "approve-draft" => {
            let id = args.get(1).context("approve-draft <id>")?;
            let time: DateTime<Utc> = sqlx::query_scalar(
                "UPDATE news_drafts SET approved_at = COALESCE(approved_at, now())
                 WHERE article_id = $1 AND requires_review RETURNING approved_at",
            )
            .bind(id)
            .fetch_optional(pool)
            .await?
            .context("No review-required draft matches this ID")?;
            println!("{}", json!({"id":id,"approvedAt":timestamp(time)}));
        }
        "news-worker" => {
            let mode = env::var("RED_LETTER_NEWS_MODE").unwrap_or_else(|_| "shadow".into());
            if !matches!(mode.as_str(), "shadow" | "publish") {
                bail!("RED_LETTER_NEWS_MODE must be shadow or publish");
            }
            let publish = mode == "publish";
            let mut last_ingest_tick = None;
            let mut last_cluster_tick = None;
            loop {
                let tick = Utc::now().timestamp().div_euclid(1200);
                let mut ready = last_ingest_tick == Some(tick);
                if !ready {
                    match ingest(pool, &client).await {
                        Ok(value) => {
                            println!("{value}");
                            last_ingest_tick = Some(tick);
                            ready = true;
                        }
                        Err(_) => {
                            eprintln!("Ingestion cycle failed; existing reports remain available.")
                        }
                    }
                }
                if ready && last_cluster_tick != Some(tick) {
                    match process(pool, &synthesis_client, &client, publish).await {
                        Ok(value) => {
                            println!("{value}");
                            last_cluster_tick = Some(tick);
                        }
                        Err(_) => eprintln!("News cycle failed; retained state will be retried."),
                    }
                }
                let now = Utc::now().timestamp();
                tokio::time::sleep(StdDuration::from_secs((300 - now.rem_euclid(300)) as u64))
                    .await;
            }
        }
        _ => bail!("Unknown news operation"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_hides_health_for_removed_sources() {
        let mut status = json!({
            "feeds": [
                {"source_id": "current", "state": "ok"},
                {"source_id": "removed", "state": "error"}
            ]
        });
        let active = HashSet::from(["current".to_string()]);
        filter_feed_health(&mut status, &active);
        assert_eq!(status["feeds"].as_array().unwrap().len(), 1);
        assert_eq!(status["feeds"][0]["source_id"], "current");
    }

    #[test]
    fn live_updates_allow_substantive_new_details() {
        let original =
            title_tokens("Officials issue evacuation warning for severe coastal flooding");
        let minor = title_tokens(
            "Officials issue mandatory evacuation warning for severe coastal flooding",
        );
        let update = title_tokens(
            "Officials issue evacuation warning for severe coastal flooding as shelters open",
        );
        assert!(same_story(&original, &update));
        assert!(near_duplicate(&original, &minor));
        assert!(!near_duplicate(&original, &update));
        assert!(near_duplicate(&original, &original));
    }

    #[test]
    fn headlines_match_conservatively() {
        let first = title_tokens("European markets rally after central bank decision");
        let paraphrase = title_tokens("Central bank decision lifts European markets");
        assert!(same_story(&first, &paraphrase));
        assert!(!same_story(
            &first,
            &title_tokens("European election turnout rises in coastal towns")
        ));
        let earlier =
            title_tokens("Officials confirm 3 dead after severe flooding in coastal villages");
        let later =
            title_tokens("Officials confirm 9 dead after severe flooding in coastal villages");
        assert!(!same_story(&earlier, &later));
    }
}
