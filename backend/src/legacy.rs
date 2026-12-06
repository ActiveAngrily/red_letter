//! Imports article exports supplied by an operator. The original IDs remain the public IDs.

use crate::{contract::Contract, publication, reader::valid_id, timestamp};
use anyhow::{Context, Result, ensure};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{collections::HashSet, fs::File, io::Read};
use url::{Host, Url};

const MAX_EXPORT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DOCUMENTS: usize = 5_000;

pub async fn run(pool: &PgPool, path: &str) -> Result<()> {
    let file = File::open(path).context("Open the legacy article export")?;
    let mut text = String::new();
    file.take(MAX_EXPORT_BYTES + 1)
        .read_to_string(&mut text)
        .context("Read the UTF-8 legacy article export")?;
    ensure!(
        text.len() as u64 <= MAX_EXPORT_BYTES,
        "Legacy export exceeds 32 MiB"
    );

    let export: Value = serde_json::from_str(&text).context("Parse the legacy article export")?;
    let documents = export
        .as_array()
        .or_else(|| export["documents"].as_array())
        .context("Expected an array or an object containing a documents array")?;
    ensure!(
        documents.len() <= MAX_DOCUMENTS,
        "Legacy export exceeds 5,000 documents"
    );

    let contract = Contract::new(true)?;
    let now = Utc::now();
    let (mut imported, mut unchanged, mut invalid, mut conflicts) = (0, 0, 0, 0);
    for document in documents {
        let Some(candidate) = article_from(document, now)
            .and_then(|candidate| contract.normalize("Article", candidate).ok())
        else {
            invalid += 1;
            continue;
        };
        let id = candidate["id"]
            .as_str()
            .context("Normalized article ID is missing")?;
        let mut transaction = publication::locked(pool)
            .await
            .map_err(|error| anyhow::anyhow!("Open article import transaction: {}", error.0))?;
        match publication::article(&mut transaction, id, &candidate).await {
            Ok(replayed) => {
                transaction
                    .commit()
                    .await
                    .context("Commit legacy article")?;
                if replayed {
                    unchanged += 1;
                } else {
                    imported += 1;
                }
            }
            Err(error) if error.0 == StatusCode::CONFLICT => {
                transaction
                    .rollback()
                    .await
                    .context("Roll back a conflicting article")?;
                conflicts += 1;
            }
            Err(error) => anyhow::bail!("Legacy article storage failed: {}", error.0),
        }
    }
    println!(
        "{}",
        json!({
            "documents": documents.len(),
            "imported": imported,
            "unchanged": unchanged,
            "skippedInvalid": invalid,
            "skippedConflicts": conflicts
        })
    );
    Ok(())
}

fn field<'a>(document: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        document[key]
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    })
}

fn date(document: &Value, keys: &[&str]) -> Option<DateTime<Utc>> {
    keys.iter()
        .find_map(|key| document[key].as_str()?.trim().parse().ok())
}

fn section(category: &str) -> Option<&'static str> {
    let category = category.to_ascii_lowercase();
    for (section, keywords) in [
        ("india", &["india"][..]),
        ("politics", &["politics", "policy"][..]),
        ("sports", &["sport", "cricket"][..]),
        ("tech", &["tech", "science"][..]),
        ("business", &["business", "economy", "finance"][..]),
        ("culture", &["culture", "arts", "entertainment"][..]),
        ("world", &["world", "international"][..]),
    ] {
        if keywords.iter().any(|word| category.contains(word)) {
            return Some(section);
        }
    }
    match category.as_str() {
        "news" | "breaking" | "opinion" => Some("world"),
        _ => None,
    }
}

fn source(entry: &Value, sequence: usize) -> Option<Value> {
    let link = entry
        .as_str()
        .or_else(|| field(entry, &["url", "link"]))?
        .trim();
    let mut parsed = Url::parse(link).ok()?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    let Host::Domain(host) = parsed.host()? else {
        return None;
    };
    if !host.contains('.') {
        return None;
    }
    let publisher = field(entry, &["publisher", "sourceName"])
        .unwrap_or_else(|| host.strip_prefix("www.").unwrap_or(host))
        .to_owned();
    parsed.set_fragment(None);
    if parsed.as_str().len() > 2083 {
        return None;
    }
    Some(json!({
        "id": format!("legacy-source-{sequence}"),
        "publisher": publisher,
        "url": parsed.as_str(),
        "title": field(entry, &["title", "headline"]),
        "publishedAt": date(entry, &["publishedAt", "published_at"]).map(timestamp)
    }))
}

fn safe_markdown(body: &str) -> String {
    let mut escaped = String::with_capacity(body.len());
    for character in body.chars() {
        if character.is_control() && character != '\n' && character != '\t' {
            if character == '\r' {
                continue;
            }
            escaped.push(' ');
        } else {
            // Keep prose and basic headings/lists. External resources belong in the sources list.
            if matches!(character, '\\' | '<' | '>' | '[' | ']' | '&') {
                escaped.push('\\');
            }
            escaped.push(character);
        }
    }
    escaped
}

fn article_from(document: &Value, now: DateTime<Utc>) -> Option<Value> {
    let id = field(document, &["$id", "id"]).filter(|id| valid_id(id))?;
    let headline = field(document, &["title", "headline"])?;
    let body = field(document, &["markdownContent", "bodyMarkdown"])?;
    let category = field(document, &["category", "section"])?;
    let slug = section(category)?;
    let published = date(document, &["publishedAt", "$createdAt", "createdAt"])?;
    if published > now {
        return None;
    }
    let updated = date(document, &["$updatedAt", "updatedAt"])
        .filter(|time| *time >= published && *time <= now)
        .unwrap_or(published);
    let opinion = field(document, &["author", "authorAlias"])
        .is_some_and(|author| author.to_ascii_lowercase().starts_with("opinion:"))
        || category.eq_ignore_ascii_case("opinion")
        || document["kind"] == "opinion";

    let mut seen = HashSet::new();
    let sources: Vec<_> = document["sources"]
        .as_array()?
        .iter()
        .filter_map(|entry| {
            source(entry, seen.len() + 1).filter(|mapped| {
                mapped["url"]
                    .as_str()
                    .is_some_and(|url| seen.insert(url.to_owned()))
            })
        })
        .take(50)
        .collect();
    if sources.is_empty() {
        return None;
    }

    Some(json!({
        "id": id,
        "headline": headline,
        "kind": if opinion { "opinion" } else { "news" },
        "publishedAt": timestamp(published),
        "updatedAt": timestamp(updated),
        "revision": 1,
        "sectionSlugs": [slug],
        "summary": field(document, &["summary"]),
        "bodyMarkdown": safe_markdown(body),
        "sources": sources,
        "publicationByline": "Red Letter AI · Legacy archive"
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> Value {
        json!({
            "$id": "archive-123",
            "$createdAt": "2026-01-02T10:30:00+05:30",
            "title": "January feature",
            "summary": "Article from the archive",
            "markdownContent": "## Feature\n\n![tracking](https://evil.example/pixel) <script>alert()</script>",
            "category": "Culture & Arts",
            "author": "OPINION: Synthetic alias",
            "sources": [
                "javascript:alert(1)",
                "https://www.example.com/story#foo",
                {"url":"https://www.example.com/story","publisher":"Duplicate"},
                {"url":"https://other.example/article","publisher":"Other News","title":"Source title"}
            ]
        })
    }

    #[test]
    fn preserves_ids_dates_and_attribution() {
        let candidate = article_from(&document(), Utc::now()).unwrap();
        let article = Contract::new(true)
            .unwrap()
            .normalize("Article", candidate)
            .unwrap();
        assert_eq!(article["id"], "archive-123");
        assert_eq!(article["publishedAt"], "2026-01-02T05:00:00Z");
        assert_eq!(article["kind"], "opinion");
        assert_eq!(article["sectionSlugs"], json!(["culture"]));
        assert_eq!(article["sources"][0]["publisher"], "example.com");
        assert_eq!(article["sources"][1]["publisher"], "Other News");
        assert_eq!(article["sources"].as_array().unwrap().len(), 2);
        assert_eq!(
            article["publicationByline"],
            "Red Letter AI · Legacy archive"
        );
        let markdown = article["bodyMarkdown"].as_str().unwrap();
        assert!(markdown.contains(r"!\[tracking\]"));
        assert!(markdown.contains(r"\<script\>"));
    }

    #[test]
    fn skips_documents_missing_evidence_or_original_dates() {
        let mut invalid = document();
        invalid["sources"] = json!(["data:text/plain,fake"]);
        assert!(article_from(&invalid, Utc::now()).is_none());
        let mut invalid = document();
        invalid["$createdAt"] = json!("unknown");
        assert!(article_from(&invalid, Utc::now()).is_none());
    }
}
