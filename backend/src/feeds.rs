use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Utc};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use reqwest::Client;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use url::{Host, Url};

const MAX_SOURCES: usize = 200;
const MAX_ITEMS: usize = 100;
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_PARALLEL: usize = 6;

#[derive(Debug)]
pub struct Report {
    pub publisher: String,
    pub url: String,
    pub headline: String,
    pub summary: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub section: String,
    pub source_id: String,
    pub public_reuse: bool,
    pub synthesis_allowed: bool,
}

pub struct FeedResult {
    pub source_id: String,
    pub error_code: Option<&'static str>,
    pub result: Result<Vec<Report>>,
}

struct Source {
    id: String,
    publisher: String,
    url: Url,
    section: String,
    default_offset: Option<String>,
    headline_terms: Vec<String>,
    public_reuse: bool,
    synthesis_allowed: bool,
}

#[derive(Clone, Copy)]
pub struct SourcePolicy {
    pub public_reuse: bool,
    pub synthesis_allowed: bool,
}

pub fn source_policies(registry: &str) -> Result<HashMap<String, SourcePolicy>> {
    Ok(parse_sources(registry)?
        .into_iter()
        .map(|source| {
            (
                source.id,
                SourcePolicy {
                    public_reuse: source.public_reuse,
                    synthesis_allowed: source.synthesis_allowed,
                },
            )
        })
        .collect())
}

fn parse_sources(registry: &str) -> Result<Vec<Source>> {
    let document: Value = serde_json::from_str(registry).context("Parse feed registry JSON")?;
    let sources = document
        .as_array()
        .context("Feed registry must be an array")?;
    ensure!(
        !sources.is_empty() && sources.len() <= MAX_SOURCES,
        "Feed registry size is outside the pilot limits"
    );
    let mut seen = HashSet::new();
    sources
        .iter()
        .map(|entry| {
            let field = |key: &str| {
                entry[key]
                    .as_str()
                    .filter(|value| !value.trim().is_empty())
                    .with_context(|| format!("Feed registry entry requires {key}"))
            };
            let id = field("id")?;
            ensure!(
                crate::reader::valid_id(id) && seen.insert(id),
                "Feed registry requires unique source IDs"
            );
            let url = Url::parse(field("url")?).context("Invalid feed URL")?;
            ensure!(
                is_http_domain(&url) && url.scheme() == "https" && url.port().is_none(),
                "Feed URL must be HTTPS on a public DNS name"
            );
            let section = field("section")?;
            ensure!(
                crate::SECTIONS[1..].contains(&section),
                "Unknown feed section {section}"
            );
            let publisher = field("publisher")?.trim();
            ensure!(
                publisher.chars().count() <= 120,
                "Feed publisher exceeds the length limit"
            );
            let public_reuse = entry
                .get("public_reuse")
                .map(|value| {
                    value
                        .as_bool()
                        .context("Feed public_reuse must be a boolean")
                })
                .transpose()?
                .unwrap_or(false);
            let synthesis_allowed = entry
                .get("synthesis_allowed")
                .map(|value| {
                    value
                        .as_bool()
                        .context("Feed synthesis_allowed must be a boolean")
                })
                .transpose()?
                .unwrap_or(false);
            Ok(Source {
                id: id.into(),
                publisher: publisher.into(),
                url,
                section: section.into(),
                default_offset: optional_offset(entry)?,
                headline_terms: headline_terms(entry)?,
                public_reuse,
                synthesis_allowed,
            })
        })
        .collect()
}

fn optional_offset(entry: &Value) -> Result<Option<String>> {
    let Some(value) = entry.get("default_offset") else {
        return Ok(None);
    };
    let offset = value
        .as_str()
        .context("Feed default_offset must be a string")?;
    DateTime::parse_from_rfc2822(&format!("Mon, 1 Jun 2026 00:00:00 {offset}"))
        .context("Feed default_offset must be a valid RFC 2822 offset")?;
    Ok(Some(offset.to_owned()))
}

fn headline_terms(entry: &Value) -> Result<Vec<String>> {
    let Some(value) = entry.get("headline_terms") else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .context("Feed headline_terms must be an array")?
        .iter()
        .map(|term| {
            let term = term
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .context("Feed headline term must be nonempty text")?;
            Ok(term.trim().to_lowercase())
        })
        .collect()
}

fn is_http_domain(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.host(), Some(Host::Domain(name)) if name.contains('.')
            && ![".local", ".localhost", ".internal", ".test"].iter().any(|suffix| name.trim_end_matches('.').ends_with(suffix)))
}

pub async fn fetch_all(client: &Client, registry: &str) -> Result<Vec<FeedResult>> {
    let mut sources = parse_sources(registry)?.into_iter();
    let mut results = Vec::new();
    let mut tasks = tokio::task::JoinSet::new();
    loop {
        while tasks.len() < MAX_PARALLEL {
            let Some(source) = sources.next() else { break };
            let client = client.clone();
            tasks.spawn(async move {
                let result = fetch_source(&client, &source).await;
                let error_code = result.as_ref().err().map(classify_feed_error);
                FeedResult {
                    source_id: source.id,
                    error_code,
                    result,
                }
            });
        }
        let Some(joined) = tasks.join_next().await else {
            break;
        };
        results.push(joined.context("Feed task failed")?);
    }
    results.sort_by(|left, right| left.source_id.cmp(&right.source_id));
    Ok(results)
}

fn classify_feed_error(error: &anyhow::Error) -> &'static str {
    for cause in error.chain() {
        if let Some(request) = cause.downcast_ref::<reqwest::Error>() {
            if request.is_timeout() {
                return "timeout";
            }
            if let Some(status) = request.status() {
                return if status.is_server_error() {
                    "http_5xx"
                } else if status.is_client_error() {
                    "http_4xx"
                } else {
                    "http_error"
                };
            }
            if request.is_redirect() {
                return "redirect";
            }
            return "request_error";
        }
        let message = cause.to_string().to_ascii_lowercase();
        if message.contains("redirect") {
            return "redirect";
        }
        if message.contains("size limit") {
            return "oversized";
        }
        if message.contains("parse rss or atom xml") || message.contains("nonstandard entity") {
            return "invalid_xml";
        }
        if message.contains("feed must") || message.contains("feed contains") {
            return "invalid_feed";
        }
    }
    "source_error"
}

async fn fetch_source(client: &Client, source: &Source) -> Result<Vec<Report>> {
    let mut response = client
        .get(source.url.clone())
        .header(
            reqwest::header::ACCEPT,
            "application/rss+xml, application/atom+xml, application/xml, text/xml",
        )
        .timeout(Duration::from_secs(15))
        .send()
        .await?
        .error_for_status()?;
    ensure!(
        response.status().is_success() && response.url() == &source.url,
        "Feed endpoint redirected; update the source registry"
    );
    ensure!(
        response
            .content_length()
            .is_none_or(|size| size <= MAX_BYTES as u64),
        "Feed response exceeds the size limit"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            chunk.len() <= MAX_BYTES - bytes.len(),
            "Feed response exceeds the size limit"
        );
        bytes.extend_from_slice(&chunk);
    }
    parse_feed(&bytes, source)
}

#[derive(Default)]
struct Entry {
    title: String,
    link: String,
    description: String,
    published: String,
    updated: String,
}

#[derive(Clone, Copy)]
enum Field {
    Title,
    Link,
    Description,
    Published,
    Updated,
}

impl Entry {
    fn field(&mut self, field: Field) -> &mut String {
        match field {
            Field::Title => &mut self.title,
            Field::Link => &mut self.link,
            Field::Description => &mut self.description,
            Field::Published => &mut self.published,
            Field::Updated => &mut self.updated,
        }
    }

    fn report(self, source: &Source) -> Option<Report> {
        let headline = clean_text(&self.title, 300);
        if !source.headline_terms.is_empty() {
            let lowercase = headline.to_lowercase();
            if !source
                .headline_terms
                .iter()
                .any(|term| lowercase.contains(term))
            {
                return None;
            }
        }
        let summary = clean_description(&self.description);
        let link = source.url.join(self.link.trim()).ok()?;
        if headline.is_empty()
            || self.link.trim().is_empty()
            || !is_http_domain(&link)
            || link == source.url
        {
            return None;
        }
        let url = canonicalize(link);
        if url.len() > 2083 {
            return None;
        }
        let published_at = parse_date(&self.published, source.default_offset.as_deref())
            .or_else(|| parse_date(&self.updated, source.default_offset.as_deref()));
        Some(Report {
            publisher: source.publisher.clone(),
            url,
            headline,
            summary: (!summary.is_empty()).then_some(summary),
            published_at,
            section: source.section.clone(),
            source_id: source.id.clone(),
            public_reuse: source.public_reuse,
            synthesis_allowed: source.synthesis_allowed,
        })
    }
}

fn canonicalize(mut url: Url) -> String {
    url.set_fragment(None);
    let kept: Vec<_> = url
        .query_pairs()
        .filter(|(key, _)| {
            let key = key.to_ascii_lowercase();
            !key.starts_with("utm_")
                && !["fbclid", "gclid", "mc_cid", "mc_eid"].contains(&key.as_str())
        })
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    if url.query_pairs().count() != kept.len() {
        url.set_query(None);
        if !kept.is_empty() {
            url.query_pairs_mut().extend_pairs(kept);
        }
    }
    url.into()
}

fn clean_text(raw: &str, limit: usize) -> String {
    let cleaned = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    // A feed description containing markup is withheld rather than interpreted as HTML.
    if cleaned.contains('<') || cleaned.contains('>') {
        return String::new();
    }
    cleaned
        .chars()
        .take(limit)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn clean_description(raw: &str) -> String {
    // Keep only text from simple feed excerpts. Never render their markup.
    let lowercase = raw.to_ascii_lowercase();
    if ["<script", "<style", "<iframe", "<object"]
        .iter()
        .any(|tag| lowercase.contains(tag))
    {
        return String::new();
    }
    let mut plain = String::new();
    let mut inside_tag = false;
    for character in raw.chars() {
        match character {
            '<' => {
                inside_tag = true;
                plain.push(' ');
            }
            '>' => {
                inside_tag = false;
            }
            _ if !inside_tag => plain.push(character),
            _ => {}
        }
    }
    let plain = quick_xml::escape::unescape_with(&plain, |name| match name {
        "nbsp" => Some(" "),
        "rsquo" => Some("’"),
        "ldquo" => Some("“"),
        "rdquo" => Some("”"),
        "amp" => Some("&"),
        "lt" => Some("<"),
        "gt" => Some(">"),
        "apos" => Some("'"),
        "quot" => Some("\""),
        _ => None,
    })
    .unwrap_or(std::borrow::Cow::Borrowed(&plain));
    clean_text(&plain, 550)
}

fn parse_date(value: &str, default_offset: Option<&str>) -> Option<DateTime<Utc>> {
    let value = value.trim();
    let standardized = if let Some(time) = value.strip_suffix(" CET") {
        format!("{time} +0100")
    } else if let Some(time) = value.strip_suffix(" CEST") {
        format!("{time} +0200")
    } else if value.ends_with(|character: char| character.is_ascii_digit())
        && !value
            .rsplit_once(' ')
            .is_some_and(|(_, suffix)| suffix.starts_with(['+', '-']))
    {
        default_offset.map_or_else(|| value.to_owned(), |zone| format!("{value} {zone}"))
    } else {
        value.to_owned()
    };
    DateTime::parse_from_rfc3339(value)
        .or_else(|_| DateTime::parse_from_rfc2822(&standardized))
        .ok()
        .map(|date| date.with_timezone(&Utc))
}

fn link_from_attributes(tag: &BytesStart<'_>) -> Result<Option<String>> {
    let mut link = None;
    let mut is_alternate = true;
    for attribute in tag.attributes() {
        let attribute = attribute?;
        match attribute.key.as_ref() {
            b"href" => link = Some(attribute.unescape_value()?.into_owned()),
            b"rel" => is_alternate = attribute.value.as_ref() == b"alternate",
            _ => {}
        }
    }
    Ok(if is_alternate { link } else { None })
}

fn reference_text(event: &quick_xml::events::BytesRef<'_>) -> Result<String> {
    if let Some(character) = event.resolve_char_ref()? {
        return Ok(character.to_string());
    }
    let text = event.decode()?;
    Ok(match text.as_ref() {
        "amp" => "&",
        "apos" => "'",
        "quot" => "\"",
        "lt" => "<",
        "gt" => ">",
        _ => bail!("Feed XML contains a nonstandard entity"),
    }
    .into())
}

fn parse_feed(xml: &[u8], source: &Source) -> Result<Vec<Report>> {
    let mut reader = Reader::from_reader(xml);
    let mut depth = 0_usize;
    let mut root = None;
    let mut entry = None::<(usize, Entry)>;
    let mut field = None::<(usize, Field)>;
    let mut reports = Vec::new();
    let mut seen = HashSet::new();
    loop {
        let event = reader.read_event().context("Parse RSS or Atom XML")?;
        match event {
            Event::DocType(_) => bail!("Feed XML must not declare entities"),
            Event::Start(tag) => {
                depth += 1;
                ensure!(depth <= 48, "Feed XML exceeds the nesting limit");
                if depth == 1 {
                    ensure!(root.is_none(), "Feed XML has multiple root elements");
                    root = Some(match tag.local_name().as_ref() {
                        b"rss" => 3,
                        b"RDF" | b"feed" => 2,
                        _ => bail!("Response is not an RSS or Atom feed"),
                    });
                }
                let name = tag.local_name();
                if root == Some(depth) && matches!(name.as_ref(), b"item" | b"entry") {
                    entry = Some((depth, Entry::default()));
                } else if let Some((entry_depth, current)) = entry.as_mut() {
                    if depth == *entry_depth + 1 {
                        let target = match name.as_ref() {
                            b"title" => Some(Field::Title),
                            b"link" => {
                                if let Some(link) = link_from_attributes(&tag)? {
                                    current.link = link;
                                    None
                                } else if current.link.is_empty() {
                                    Some(Field::Link)
                                } else {
                                    None
                                }
                            }
                            b"description" | b"summary" if current.description.is_empty() => {
                                Some(Field::Description)
                            }
                            b"pubDate" | b"published" | b"date" if current.published.is_empty() => {
                                Some(Field::Published)
                            }
                            b"updated" => Some(Field::Updated),
                            _ => None,
                        };
                        field = target.map(|target| (depth, target));
                    }
                }
            }
            Event::Empty(tag) if tag.local_name().as_ref() == b"link" => {
                if let Some((entry_depth, current)) = entry.as_mut() {
                    if depth == *entry_depth && current.link.is_empty() {
                        if let Some(link) = link_from_attributes(&tag)? {
                            current.link = link;
                        }
                    }
                }
            }
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {
                if let (Some((_, current)), Some((_, target))) = (entry.as_mut(), field) {
                    let piece = match event {
                        Event::Text(text) => text.decode()?.into_owned(),
                        Event::CData(text) => text.decode()?.into_owned(),
                        Event::GeneralRef(reference) => reference_text(&reference)?,
                        _ => unreachable!(),
                    };
                    let output = current.field(target);
                    if output.len() + piece.len() <= 16_384 {
                        output.push_str(&piece);
                    }
                }
            }
            Event::End(_) => {
                if field.is_some_and(|(field_depth, _)| field_depth == depth) {
                    field = None;
                }
                if entry
                    .as_ref()
                    .is_some_and(|(entry_depth, _)| *entry_depth == depth)
                {
                    if let Some(report) = entry.take().unwrap().1.report(source) {
                        if seen.insert(report.url.clone()) && reports.len() < MAX_ITEMS {
                            reports.push(report);
                        }
                    }
                }
                depth = depth
                    .checked_sub(1)
                    .context("Malformed XML closing element")?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    ensure!(
        root.is_some() && depth == 0,
        "Response is not a complete feed"
    );
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> Source {
        Source {
            id: "test".into(),
            publisher: "Test Press".into(),
            url: Url::parse("https://example.org/feed.xml").unwrap(),
            section: "world".into(),
            default_offset: None,
            headline_terms: Vec::new(),
            public_reuse: false,
            synthesis_allowed: false,
        }
    }

    #[test]
    fn reads_metadata_and_deduplicates_tracking_variations() {
        let items = parse_feed(br#"<rss><channel><item><title>Floods &amp; recovery</title><description>Morning updates</description>
          <link>https://example.org/story?v=2&amp;utm_source=rss#details</link><pubDate>Sun, 06 Dec 2026 10:00:00 GMT</pubDate></item>
          <item><title>Duplicate</title><link>https://example.org/story?v=2</link></item></channel></rss>"#, &source()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].headline, "Floods & recovery");
        assert_eq!(items[0].url, "https://example.org/story?v=2");
        assert_eq!(items[0].summary.as_deref(), Some("Morning updates"));
        assert_eq!(
            items[0].published_at.unwrap().to_rfc3339(),
            "2026-12-06T10:00:00+00:00"
        );
    }

    #[test]
    fn reads_namespaced_atom_without_using_media_links_or_html() {
        let items = parse_feed(br#"<a:feed xmlns:a="http://www.w3.org/2005/Atom"><a:entry>
          <a:title>Subject &#x2d; notes</a:title><a:link rel="enclosure" href="https://example.org/video"/>
          <a:link rel="alternate" href="/story"/><a:summary type="html">&lt;strong&gt;Markup&lt;/strong&gt;</a:summary>
          <a:updated>2026-12-06T15:30:00+05:30</a:updated></a:entry></a:feed>"#, &source()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].headline, "Subject - notes");
        assert_eq!(items[0].url, "https://example.org/story");
        assert_eq!(items[0].summary.as_deref(), Some("Markup"));
        assert_eq!(
            items[0].published_at.unwrap().to_rfc3339(),
            "2026-12-06T10:00:00+00:00"
        );
    }

    #[test]
    fn recognizes_feed_timezones() {
        for (input, default) in [
            ("Sun, 06 Dec 2026 15:30:00", Some("+0530")),
            ("Sun, 06 Dec 2026 11:00:00 CET", None),
        ] {
            assert_eq!(
                parse_date(input, default).unwrap().to_rfc3339(),
                "2026-12-06T10:00:00+00:00"
            );
        }
    }

    #[test]
    fn rejects_html_dtd_and_incomplete_xml() {
        for invalid in [
            b"<html/>".as_slice(),
            b"<!DOCTYPE rss SYSTEM 'file:///etc/passwd'><rss/>",
            b"<rss><channel>",
        ] {
            assert!(parse_feed(invalid, &source()).is_err());
        }
    }

    #[test]
    fn classifies_feed_errors_without_exposing_error_text() {
        let invalid_xml = anyhow::anyhow!(
            "parse RSS or Atom XML: invalid document at https://secret.example/feed"
        );
        let redirect = anyhow::anyhow!("Feed endpoint redirected; update the source registry");
        let unrelated = anyhow::anyhow!("unexpected response from https://secret.example/feed");

        assert_eq!(classify_feed_error(&invalid_xml), "invalid_xml");
        assert_eq!(classify_feed_error(&redirect), "redirect");
        assert_eq!(classify_feed_error(&unrelated), "source_error");
    }

    #[test]
    fn checked_in_feed_registry_obeys_parser_constraints() {
        let sources = parse_sources(include_str!("../feeds.json")).expect("feed registry parses");

        assert!(sources.len() >= 50);
        assert!(sources.iter().all(|source| !source.public_reuse));
    }

    #[test]
    fn public_reuse_requires_an_explicit_boolean_opt_in() {
        let entry = r#"[{"id":"private","publisher":"Private Press","section":"world","url":"https://example.org/feed.xml"}]"#;
        let source = parse_sources(entry).unwrap().remove(0);
        assert!(!source.public_reuse);
        assert!(!source.synthesis_allowed);

        let entry = r#"[{"id":"cleared","publisher":"Cleared Press","section":"world","url":"https://example.org/feed.xml","public_reuse":true,"synthesis_allowed":true}]"#;
        let source = parse_sources(entry).unwrap().remove(0);
        assert!(source.public_reuse);
        assert!(source.synthesis_allowed);

        let entry = r#"[{"id":"invalid","publisher":"Press","section":"world","url":"https://example.org/feed.xml","public_reuse":"yes"}]"#;
        assert!(parse_sources(entry).is_err());
    }

    #[test]
    fn source_policy_snapshot_carries_both_gates() {
        let registry = r#"[
          {"id":"reader","publisher":"Reader Press","section":"world","url":"https://reader.example/feed.xml"},
          {"id":"licensed","publisher":"Licensed Press","section":"world","url":"https://licensed.example/feed.xml","public_reuse":false,"synthesis_allowed":true}
        ]"#;
        let policies = source_policies(registry).unwrap();
        let reader = policies.get("reader").unwrap();
        assert!(!reader.public_reuse && !reader.synthesis_allowed);
        let licensed = policies.get("licensed").unwrap();
        assert!(!licensed.public_reuse && licensed.synthesis_allowed);
    }
}
