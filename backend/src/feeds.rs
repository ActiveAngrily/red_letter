use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Utc};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use reqwest::Client;
use scraper::{Html, Selector};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use url::{Host, Url};

const MAX_SOURCES: usize = 500;
const MAX_ITEMS: usize = 100;
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_XML_ATTRIBUTES: usize = 64;
const MAX_PARALLEL: usize = 6;

#[derive(Debug)]
pub struct RelatedLink {
    pub publisher: String,
    pub headline: String,
    pub url: String,
}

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
    pub feed_url: String,
    pub original_url: String,
    pub language: Option<String>,
    pub embedding_allowed: bool,
    pub independence_group: Option<String>,
    pub syndication_group: Option<String>,
    pub related_links: Vec<RelatedLink>,
}

pub struct FeedResult {
    pub source_id: String,
    pub error_code: Option<&'static str>,
    pub result: Result<Vec<Report>>,
}

#[derive(Clone)]
pub(crate) struct Source {
    pub(crate) id: String,
    publisher: String,
    pub(crate) url: Url,
    section: String,
    default_offset: Option<String>,
    headline_terms: Vec<String>,
    public_reuse: bool,
    synthesis_allowed: bool,
    pub(crate) poll_minutes: i64,
    pub(crate) min_poll_minutes: i64,
    embedding_allowed: bool,
    language: Option<String>,
    independence_group: Option<String>,
    syndication_group: Option<String>,
}

#[derive(Clone)]
pub struct DiscoveryPolicy {
    pub publisher: String,
    pub feed_url: String,
    pub public_reuse: bool,
    pub synthesis_allowed: bool,
    pub embedding_allowed: bool,
    pub independence_group: Option<String>,
    pub syndication_group: Option<String>,
}

pub fn discovery_policies(registry: &str) -> Result<HashMap<String, DiscoveryPolicy>> {
    Ok(parse_sources(registry)?
        .into_iter()
        .map(|s| {
            (
                s.id,
                DiscoveryPolicy {
                    publisher: s.publisher,
                    feed_url: s.url.to_string(),
                    public_reuse: s.public_reuse,
                    synthesis_allowed: s.synthesis_allowed,
                    embedding_allowed: s.embedding_allowed,
                    independence_group: s.independence_group,
                    syndication_group: s.syndication_group,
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
        sources.len() <= MAX_SOURCES,
        "Feed registry size is outside the permitted limits"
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
            let embedding_allowed = entry
                .get("embedding_allowed")
                .map(|v| {
                    v.as_bool()
                        .context("Feed embedding_allowed must be a boolean")
                })
                .transpose()?
                .unwrap_or(true);
            let poll_minutes = entry.get("poll_minutes").map_or(Ok(20), |v| {
                v.as_i64()
                    .filter(|n| (5..=1440).contains(n))
                    .context("Feed poll_minutes must be an integer between 5 and 1440")
            })?;
            // An explicit minimum permits faster polling when a publisher allows it.
            let min_poll_minutes = entry
                .get("min_poll_minutes")
                .map_or(Ok(poll_minutes), |v| {
                    v.as_i64()
                        .filter(|n| (5..=poll_minutes).contains(n))
                        .context("Feed min_poll_minutes must be between 5 and poll_minutes")
                })?;
            let optional_text = |key: &str| -> Result<Option<String>> {
                entry
                    .get(key)
                    .map(|v| {
                        v.as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty() && s.chars().count() <= 120)
                            .map(str::to_owned)
                            .with_context(|| format!("Feed {key} must be short nonempty text"))
                    })
                    .transpose()
            };
            Ok(Source {
                id: id.into(),
                publisher: publisher.into(),
                url,
                section: section.into(),
                default_offset: optional_offset(entry)?,
                headline_terms: headline_terms(entry)?,
                public_reuse,
                synthesis_allowed,
                poll_minutes,
                min_poll_minutes,
                embedding_allowed,
                language: optional_text("language")?,
                independence_group: optional_text("independence_group")?,
                syndication_group: optional_text("syndication_group")?,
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

#[derive(Clone, Default)]
pub struct PollState {
    pub feed_url: Option<String>,
    pub next_poll_at: Option<DateTime<Utc>>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub struct PollResult {
    pub source_id: String,
    pub feed_url: String,
    pub poll_minutes: i64,
    pub min_poll_minutes: i64,
    pub attempted_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub retry_after_seconds: Option<i64>,
    pub error_code: Option<&'static str>,
    /// `None` is a successful 304 response, `Some` is a parsed feed.
    pub result: Result<Option<Vec<Report>>>,
}

pub(crate) fn scheduled_sources(registry: &str) -> Result<Vec<Source>> {
    parse_sources(registry)
}

/// Registrations sharing an endpoint use one response, while each registration
/// retains its own parsing rules, rights and desk membership.
pub(crate) async fn fetch_endpoint(
    pool: &sqlx::PgPool,
    client: &Client,
    sources: Vec<Source>,
    states: &HashMap<String, PollState>,
) -> Result<Vec<PollResult>> {
    let first = sources.first().context("Empty feed endpoint group")?;
    ensure!(
        sources.iter().all(|s| s.url == first.url),
        "Mixed feed endpoints"
    );
    let mut state = states
        .get(&first.id)
        .filter(|s| s.feed_url.as_deref() == Some(first.url.as_str()))
        .cloned()
        .unwrap_or_default();
    // A 304 is useful only when every registration has the same cached response.
    if !sources.iter().all(|source| {
        states.get(&source.id).is_some_and(|other| {
            other.feed_url.as_deref() == Some(first.url.as_str())
                && other.etag == state.etag
                && other.last_modified == state.last_modified
        })
    }) {
        state = PollState::default();
    }
    let attempted_at = Utc::now();
    let (body, etag, last_modified, retry_after_seconds) =
        fetch_conditional(pool, client, first, &state).await;
    let endpoint_error = body.as_ref().err().map(classify_feed_error);
    // XML parsing is bounded by MAX_BYTES, MAX_ITEMS and MAX_XML_ATTRIBUTES and
    // runs off the async executor.
    tokio::task::spawn_blocking(move || {
        sources
            .into_iter()
            .map(|source| {
                let result = match &body {
                    Ok(Some(bytes)) => parse_feed(bytes, &source).map(Some),
                    Ok(None) => Ok(None),
                    Err(_) => Err(anyhow::anyhow!("Feed endpoint request failed")),
                };
                let error_code = endpoint_error.or_else(|| result.as_ref().err().map(classify_feed_error));
                PollResult {
                    source_id: source.id,
                    feed_url: source.url.to_string(),
                    poll_minutes: source.poll_minutes,
                    min_poll_minutes: source.min_poll_minutes,
                    attempted_at,
                    completed_at: Utc::now(),
                    etag: etag.clone(),
                    last_modified: last_modified.clone(),
                    retry_after_seconds,
                    error_code,
                    result,
                }
            })
            .collect()
    })
    .await
    .context("Feed parsing task failed")
}

async fn public_feed_client(source: &Source) -> Result<Client> {
    let host = source.url.host_str().context("Feed host missing")?;
    let addresses: Vec<_> =
        tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, 443)))
            .await
            .context("Feed DNS timeout")??
            .collect();
    ensure!(
        !addresses.is_empty()
            && addresses
                .iter()
                .all(|a| crate::retrieval::public_ip(a.ip())),
        "Feed DNS resolved to a non-public address"
    );
    Ok(Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Red Letter RSS reader (+https://redletter.page)")
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(15))
        .resolve_to_addrs(host, &addresses)
        .build()?)
}

// Reserve immediately before the request. Waiting callers retry the database
// check so a later Retry-After response also applies to them.
async fn reserve_feed_host(pool: &sqlx::PgPool, host: &str) -> Result<Option<i64>> {
    for _ in 0..16 {
        let reserved: Option<String> = sqlx::query_scalar(
            "INSERT INTO retrieval_host_limits(host,next_request_at)
             VALUES($1,clock_timestamp()+interval '2 seconds')
             ON CONFLICT(host) DO UPDATE SET next_request_at=clock_timestamp()+interval '2 seconds'
             WHERE retrieval_host_limits.next_request_at<=clock_timestamp() RETURNING host",
        )
        .bind(host)
        .fetch_optional(pool)
        .await?;
        if reserved.is_some() {
            return Ok(None);
        }
        let wait: f64 = sqlx::query_scalar(
            "SELECT greatest(0,extract(epoch FROM next_request_at-clock_timestamp()))::float8
             FROM retrieval_host_limits WHERE host=$1",
        )
        .bind(host)
        .fetch_one(pool)
        .await?;
        if wait > 30.0 {
            return Ok(Some(wait.ceil() as i64));
        }
        tokio::time::sleep(Duration::from_secs_f64((wait + 0.05).max(0.05))).await;
    }
    Ok(Some(30))
}

async fn fetch_conditional(
    pool: &sqlx::PgPool,
    _client: &Client,
    source: &Source,
    state: &PollState,
) -> (
    Result<Option<Vec<u8>>>,
    Option<String>,
    Option<String>,
    Option<i64>,
) {
    let client = match public_feed_client(source).await {
        Ok(client) => client,
        Err(error) => return (Err(error), None, None, None),
    };
    let host = source.url.host_str().expect("validated feed host");
    match reserve_feed_host(pool, host).await {
        Ok(None) => {}
        Ok(Some(wait)) => {
            return (
                Err(anyhow::anyhow!("Feed host budget deferred")),
                None,
                None,
                Some(wait),
            );
        }
        Err(error) => return (Err(error), None, None, None),
    }
    let mut request = client
        .get(source.url.clone())
        .header(
            reqwest::header::ACCEPT,
            "application/rss+xml, application/atom+xml, application/xml, text/xml",
        )
        .timeout(Duration::from_secs(15));
    if let Some(etag) = &state.etag {
        request = request.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    if let Some(modified) = &state.last_modified {
        request = request.header(reqwest::header::IF_MODIFIED_SINCE, modified);
    }
    let mut response = match request.send().await {
        Ok(response) => response,
        Err(error) => return (Err(error.into()), None, None, None),
    };
    if response.url() != &source.url
        || response.status().is_redirection()
            && response.status() != reqwest::StatusCode::NOT_MODIFIED
    {
        return (
            Err(anyhow::anyhow!(
                "Feed endpoint redirected; update the source registry"
            )),
            None,
            None,
            None,
        );
    }
    let header = |name| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .filter(|v| v.len() <= 1024)
            .map(str::to_owned)
    };
    let etag = header(reqwest::header::ETAG);
    let modified = header(reqwest::header::LAST_MODIFIED);
    let retry_after = if matches!(response.status().as_u16(), 429 | 503) {
        header(reqwest::header::RETRY_AFTER)
            .and_then(|value| retry_after_seconds(&value, Utc::now()))
            .or(Some(120))
    } else {
        None
    };
    if let Some(seconds) = retry_after {
        // A server's backoff applies to every registration and retrieval on this host.
        if let Err(error) = sqlx::query(
            "UPDATE retrieval_host_limits SET next_request_at=GREATEST(next_request_at,clock_timestamp()+$2 * interval '1 second') WHERE host=$1"
        ).bind(host).bind(seconds as f64).execute(pool).await {
            return (Err(error.into()),None,None,Some(seconds));
        }
    }
    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        return (
            Ok(None),
            etag.or_else(|| state.etag.clone()),
            modified.or_else(|| state.last_modified.clone()),
            None,
        );
    }
    let result = async {
        response.error_for_status_ref()?;
        ensure!(
            response
                .content_length()
                .is_none_or(|n| n <= MAX_BYTES as u64),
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
        Ok(Some(bytes))
    }
    .await;
    (result, etag, modified, retry_after)
}

fn retry_after_seconds(value: &str, now: DateTime<Utc>) -> Option<i64> {
    let seconds = value
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0)
        .or_else(|| {
            DateTime::parse_from_rfc2822(value.trim())
                .ok()
                .map(|date| (date.with_timezone(&Utc) - now).num_seconds().max(0))
        })?;
    // Bound malformed or unreasonable server values to one month.
    Some(seconds.min(30 * 24 * 60 * 60))
}

fn classify_feed_error(error: &anyhow::Error) -> &'static str {
    for cause in error.chain() {
        if let Some(request) = cause.downcast_ref::<reqwest::Error>() {
            if request.is_timeout() {
                return "timeout";
            }
            if let Some(status) = request.status() {
                return if status.as_u16() == 429 {
                    "http_429"
                } else if status.is_server_error() {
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
        if message.contains("feed host budget deferred") {
            return "host_backoff";
        }
        if message.contains("feed dns timeout") {
            return "dns_timeout";
        }
        if message.contains("feed dns resolved to a non-public address") {
            return "unsafe_address";
        }
        if message.contains("redirect") {
            return "redirect";
        }
        if message.contains("size limit") {
            return "oversized";
        }
        if message.contains("parse rss or atom xml") || message.contains("nonstandard entity") {
            return "invalid_xml";
        }
        if message.contains("feed must") || message.contains("feed contains")
            || message.contains("not an rss or atom feed") || message.contains("not a complete feed") {
            return "invalid_feed";
        }
    }
    "source_error"
}

async fn fetch_source(_client: &Client, source: &Source) -> Result<Vec<Report>> {
    let client = public_feed_client(source).await?;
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
    outlet: String,
    title: String,
    link: String,
    description: String,
    published: String,
    updated: String,
}

#[derive(Clone, Copy)]
enum Field {
    Outlet,
    Title,
    Link,
    Description,
    Published,
    Updated,
}

impl Entry {
    fn field(&mut self, field: Field) -> &mut String {
        match field {
            Field::Outlet => &mut self.outlet,
            Field::Title => &mut self.title,
            Field::Link => &mut self.link,
            Field::Description => &mut self.description,
            Field::Published => &mut self.published,
            Field::Updated => &mut self.updated,
        }
    }

    fn report(self, source: &Source) -> Option<Report> {
        let google = source.url.host_str() == Some("news.google.com");
        let bing = source.url.host_str() == Some("www.bing.com");
        let publisher = if google || bing {
            let outlet = clean_text(&self.outlet, 120);
            if outlet.is_empty() {
                return None;
            }
            outlet
        } else {
            source.publisher.clone()
        };
        let headline = clean_headline(&self.title, &publisher);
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
        // Google descriptions concatenate unrelated links, including the headline itself.
        let summary = if google {
            String::new()
        } else {
            clean_description(&self.description)
        };
        let mut link = source.url.join(self.link.trim()).ok()?;
        if bing && link.host_str() == Some("www.bing.com") && link.path() == "/news/apiclick.aspx" {
            let target = link.query_pairs().find(|(k, _)| k == "url")?.1;
            link = Url::parse(&target).ok()?;
            if !is_http_domain(&link) || link.scheme() != "https" {
                return None;
            }
        }
        if headline.is_empty()
            || self.link.trim().is_empty()
            || !is_http_domain(&link)
            || link == source.url
        {
            return None;
        }
        let original_url = link.to_string();
        let url = canonicalize(link);
        if url.len() > 2083 {
            return None;
        }
        let published_at = parse_date(&self.published, source.default_offset.as_deref())
            .or_else(|| parse_date(&self.updated, source.default_offset.as_deref()));
        Some(Report {
            publisher,
            url,
            headline,
            summary: (!summary.is_empty()).then_some(summary),
            published_at,
            section: source.section.clone(),
            source_id: source.id.clone(),
            public_reuse: source.public_reuse,
            synthesis_allowed: source.synthesis_allowed,
            feed_url: source.url.to_string(),
            original_url,
            language: source.language.clone(),
            embedding_allowed: source.embedding_allowed,
            independence_group: source.independence_group.clone(),
            syndication_group: source.syndication_group.clone(),
            related_links: if google {
                google_related_links(&self.description)
            } else {
                Vec::new()
            },
        })
    }
}

/// Google News includes other publishers' article links in the RSS description.
/// Retain these as discovery observations. They carry no article-body permission.
fn google_related_links(description: &str) -> Vec<RelatedLink> {
    let doc = Html::parse_fragment(description);
    let item = Selector::parse("li").expect("constant selector");
    let link = Selector::parse("a[href]").expect("constant selector");
    let publisher = Selector::parse("font").expect("constant selector");
    let mut seen = HashSet::new();
    doc.select(&item)
        .take(12)
        .flat_map(|entry| {
            let anchor = entry.select(&link).next()?;
            let outlet = entry.select(&publisher).next()?;
            let raw_url = anchor.value().attr("href")?;
            let url = Url::parse(raw_url).ok()?;
            if url.scheme() != "https"
                || url.host_str() != Some("news.google.com")
                || !url.path().starts_with("/rss/articles/")
                || !url.username().is_empty()
                || url.password().is_some()
                || url.port().is_some()
                || url.as_str().len() > 2083
            {
                return None;
            }
            let publisher = clean_text(&outlet.text().collect::<Vec<_>>().join(" "), 120);
            let headline = clean_headline(&anchor.text().collect::<Vec<_>>().join(" "), &publisher);
            let url = canonicalize(url);
            if publisher.is_empty() || headline.is_empty() || !seen.insert(url.clone()) {
                return None;
            }
            Some(RelatedLink {
                publisher,
                headline,
                url,
            })
        })
        .take(8)
        .collect()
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

fn clean_headline(raw: &str, publisher: &str) -> String {
    let mut title = clean_text(raw, 300);
    for separator in [" | ", " - ", " – ", " — "] {
        if let Some((prefix, suffix)) = title.rsplit_once(separator) {
            if suffix.to_lowercase() == publisher.to_lowercase() {
                let length = prefix.len();
                title.truncate(length);
                break;
            }
        }
    }
    title.trim().to_owned()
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
    let mut plain = clean_text(&plain, 550);
    for suffix in [
        " Read more",
        " Read more.",
        " Continue reading",
        " Continue reading.",
    ] {
        if plain.to_lowercase().ends_with(&suffix.to_lowercase()) {
            let length = plain
                .char_indices()
                .rev()
                .nth(suffix.chars().count() - 1)
                .map_or(plain.len(), |(i, _)| i);
            plain.truncate(length);
            break;
        }
    }
    plain.trim().to_owned()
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
            b"href" => {
                link = Some(
                    attribute
                        .normalized_value(XmlVersion::Implicit1_0)?
                        .into_owned(),
                )
            }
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

fn check_xml_attributes(tag: &BytesStart<'_>) -> Result<()> {
    for (index, attribute) in tag.attributes().enumerate() {
        ensure!(
            index < MAX_XML_ATTRIBUTES,
            "Feed XML exceeds the attribute limit"
        );
        attribute?;
    }
    Ok(())
}

fn parse_feed(xml: &[u8], source: &Source) -> Result<Vec<Report>> {
    use std::io::Read;

    // Some publishers send gzip even on an identity request. Bound both
    // representations and validate the gzip checksum before parsing any items.
    ensure!(xml.len() <= MAX_BYTES, "Feed XML exceeds the size limit");
    let mut decoded = Vec::new();
    let xml = if xml.starts_with(&[0x1f, 0x8b]) {
        flate2::read::MultiGzDecoder::new(xml)
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut decoded)
            .context("Parse RSS or Atom XML: invalid gzip stream")?;
        decoded.as_slice()
    } else {
        xml
    };
    let start = xml.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(xml.len());
    let first = &xml[start..];
    ensure!(!first.is_empty(), "Feed contains no response body");
    for tag in [b"<!doctype html".as_slice(), b"<html", b"<script"] {
        ensure!(
            !first.get(..tag.len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case(tag)),
            "Feed contains an HTML landing page"
        );
    }
    ensure!(xml.len() <= MAX_BYTES, "Feed XML exceeds the size limit");
    let mut reader = Reader::from_reader(xml);
    let mut depth = 0_usize;
    let mut root = None;
    let mut entry = None::<(usize, Entry)>;
    let mut field = None::<(usize, Field)>;
    let mut reports = Vec::new();
    let mut seen = HashSet::new();
    let mut language = source.language.clone();
    let mut language_depth = None;
    loop {
        let event = reader.read_event().context("Parse RSS or Atom XML")?;
        match event {
            Event::DocType(_) => bail!("Feed XML must not declare entities"),
            Event::Start(tag) => {
                check_xml_attributes(&tag)?;
                depth += 1;
                ensure!(depth <= 48, "Feed XML exceeds the nesting limit");
                if depth == 1 {
                    ensure!(root.is_none(), "Feed XML has multiple root elements");
                    root = Some(match tag.local_name().as_ref() {
                        b"rss" => 3,
                        b"RDF" | b"feed" => 2,
                        _ => bail!("Response is not an RSS or Atom feed"),
                    });
                    if language.is_none() {
                        for attribute in tag.attributes() {
                            let attribute = attribute?;
                            if attribute.key.as_ref() == b"xml:lang" {
                                language = Some(
                                    attribute
                                        .normalized_value(XmlVersion::Implicit1_0)?
                                        .chars()
                                        .take(35)
                                        .collect(),
                                );
                            }
                        }
                    }
                }
                let name = tag.local_name();
                if entry.is_none()
                    && name.as_ref() == b"language"
                    && depth <= 3
                    && language.is_none()
                {
                    language_depth = Some(depth);
                }
                if root == Some(depth) && matches!(name.as_ref(), b"item" | b"entry") {
                    entry = Some((depth, Entry::default()));
                } else if let Some((entry_depth, current)) = entry.as_mut() {
                    if depth == *entry_depth + 1 {
                        let target = match name.as_ref() {
                            b"title" => Some(Field::Title),
                            b"source" | b"Source" => Some(Field::Outlet),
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
            Event::Empty(tag) => {
                check_xml_attributes(&tag)?;
                if tag.local_name().as_ref() == b"link" {
                    if let Some((entry_depth, current)) = entry.as_mut() {
                        if depth == *entry_depth && current.link.is_empty() {
                            if let Some(link) = link_from_attributes(&tag)? {
                                current.link = link;
                            }
                        }
                    }
                }
            }
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {
                if language_depth == Some(depth) {
                    let value = match &event {
                        Event::Text(text) => text.decode()?.into_owned(),
                        Event::CData(text) => text.decode()?.into_owned(),
                        Event::GeneralRef(reference) => reference_text(reference)?,
                        _ => unreachable!(),
                    };
                    let value = value.trim();
                    if !value.is_empty() && value.len() <= 35 {
                        language = Some(value.to_owned());
                    }
                }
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
                if language_depth == Some(depth) {
                    language_depth = None;
                }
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
    for report in &mut reports {
        if report.language.is_none() {
            report.language = language.clone();
        }
    }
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
            poll_minutes: 20,
            min_poll_minutes: 20,
            embedding_allowed: true,
            language: None,
            independence_group: None,
            syndication_group: None,
        }
    }

    #[test]
    fn aggregates_keep_the_original_outlet_and_only_public_links() {
        let mut feed = source();
        feed.url = Url::parse("https://news.google.com/rss").unwrap();
        let google = br#"<rss><channel><item><title>New rail link - The Herald</title>
          <source url="https://herald.example.org">The Herald</source>
          <link>https://news.google.com/rss/articles/ABC</link><description>Related headlines</description>
          </item></channel></rss>"#;
        let items = parse_feed(google, &feed).unwrap();
        assert_eq!(items[0].publisher, "The Herald");
        assert_eq!(items[0].headline, "New rail link");
        assert!(items[0].summary.is_none());
        feed.url = Url::parse("https://www.bing.com/news/search").unwrap();
        let bing = br#"<rss xmlns:News="urn:news"><channel><item><title>New rail link</title>
          <News:Source>The Herald</News:Source>
          <link>https://www.bing.com/news/apiclick.aspx?url=https%3A%2F%2Fherald.example.org%2Frail</link>
          </item></channel></rss>"#;
        let items = parse_feed(bing, &feed).unwrap();
        assert_eq!(items[0].url, "https://herald.example.org/rail");
        assert_eq!(items[0].publisher, "The Herald");
    }

    #[test]
    fn google_related_articles_are_discovery_links_and_not_summary_text() {
        let mut feed = source();
        feed.url = Url::parse("https://news.google.com/rss").unwrap();
        let xml = br#"<rss><channel><item><title>City opens rail line - The Herald</title>
          <source>The Herald</source><link>https://news.google.com/rss/articles/first</link>
          <description><![CDATA[<ol>
          <li><a href="https://news.google.com/rss/articles/first">City opens rail line</a> <font>The Herald</font></li>
          <li><a href="https://news.google.com/rss/articles/second">Trains begin serving city</a> <font>The Daily</font></li>
          <li><a href="http://127.0.0.1/private">Unsafe link</a> <font>Invalid</font></li></ol>]]></description>
          </item></channel></rss>"#;
        let items = parse_feed(xml, &feed).unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].summary.is_none());
        assert_eq!(items[0].related_links.len(), 2);
        assert_eq!(items[0].related_links[1].publisher, "The Daily");
        assert_eq!(
            items[0].related_links[1].url,
            "https://news.google.com/rss/articles/second"
        );
    }

    #[test]
    fn reads_discovery_controls_and_feed_language() {
        let registry = r#"[{"id":"test","publisher":"Test Press","url":"https://example.org/feed.xml",
            "section":"world","poll_minutes":10,"embedding_allowed":false,"independence_group":"desk"}]"#;
        let source = parse_sources(registry).unwrap().remove(0);
        assert_eq!(source.poll_minutes, 10);
        assert!(!source.embedding_allowed);
        let items = parse_feed(br#"<rss><channel><language>en-IN</language><item>
            <title>Flood response | Test Press</title><link>https://example.org/story?utm_source=rss</link>
            <description>Local response Read more</description></item></channel></rss>"#, &source).unwrap();
        assert_eq!(items[0].headline, "Flood response");
        assert_eq!(items[0].summary.as_deref(), Some("Local response"));
        assert_eq!(items[0].language.as_deref(), Some("en-IN"));
        assert_eq!(items[0].url, "https://example.org/story");
        assert_eq!(
            items[0].original_url,
            "https://example.org/story?utm_source=rss"
        );
        assert!(!items[0].embedding_allowed);
    }

    #[test]
    fn validates_rate_floor_and_retry_after() {
        let registry = serde_json::json!([{"id":"test","publisher":"Test Press",
            "url":"https://example.org/feed.xml","section":"world","poll_minutes":60,"min_poll_minutes":30}]);
        let source = parse_sources(&registry.to_string()).unwrap().remove(0);
        assert_eq!(source.min_poll_minutes, 30);
        let mut invalid = registry.clone();
        invalid[0]["min_poll_minutes"] = 61.into();
        assert!(parse_sources(&invalid.to_string()).is_err());
        let now = DateTime::parse_from_rfc3339("2015-10-21T07:27:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(retry_after_seconds("120", now), Some(120));
        assert_eq!(
            retry_after_seconds("Wed, 21 Oct 2015 07:28:00 GMT", now),
            Some(60)
        );
        assert_eq!(retry_after_seconds("invalid", now), None);
        assert_eq!(retry_after_seconds("-1", now), None);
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
    fn rejects_excessive_or_duplicate_attributes_on_any_element() {
        let attributes = (0..=MAX_XML_ATTRIBUTES)
            .map(|index| format!(" a{index}=\"x\""))
            .collect::<String>();
        for xml in [
            format!("<rss><channel><unknown{attributes}/></channel></rss>"),
            "<rss><channel><unknown a=\"1\" a=\"2\"/></channel></rss>".to_owned(),
        ] {
            assert!(parse_feed(xml.as_bytes(), &source()).is_err());
        }
    }

    #[test]
    fn compressed_feeds_keep_xml_limits_and_validate_the_entire_stream() {
        use std::io::Write;
        fn compressed(bytes: &[u8]) -> Vec<u8> {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        let xml = b"<rss><channel><item><title>New research published today</title><link>https://example.org/story</link></item></channel></rss>";
        let mut bytes = compressed(xml);
        assert_eq!(parse_feed(&bytes, &source()).unwrap().len(), 1);
        bytes.pop();
        assert!(parse_feed(&bytes, &source()).is_err());
        let mut bomb = compressed(xml);
        bomb.extend(compressed(&vec![b' '; MAX_BYTES]));
        let error = parse_feed(&bomb, &source()).unwrap_err();
        assert_eq!(classify_feed_error(&error), "oversized");
        for bad in [b"".as_slice(), b"  <script>test</script>", b"<html><body/></html>"] {
            assert_eq!(classify_feed_error(&parse_feed(bad, &source()).unwrap_err()), "invalid_feed");
        }
        assert!(parse_feed(b"<!DOCTYPE HTML><html><body>Landing page</body></html>", &source()).is_err());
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
        assert_eq!(classify_feed_error(&anyhow::anyhow!("Feed host budget deferred")), "host_backoff");
        assert_eq!(classify_feed_error(&anyhow::anyhow!("Feed DNS timeout")), "dns_timeout");
        assert_eq!(classify_feed_error(&anyhow::anyhow!("Feed DNS resolved to a non-public address")), "unsafe_address");
    }

    #[test]
    fn checked_in_feed_registry_obeys_parser_constraints() {
        parse_sources(include_str!("../config/feeds/staging.json"))
            .expect("staging registry parses");
        let sources = parse_sources(include_str!("../config/feeds/default.json"))
            .expect("feed registry parses");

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
        let policies = discovery_policies(registry).unwrap();
        let reader = policies.get("reader").unwrap();
        assert!(!reader.public_reuse && !reader.synthesis_allowed);
        let licensed = policies.get("licensed").unwrap();
        assert!(!licensed.public_reuse && licensed.synthesis_allowed);
    }
}
