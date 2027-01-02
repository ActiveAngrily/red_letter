//! Selected-source retrieval and private evidence storage.
use anyhow::{Context, Result, ensure};
use axum::{
    Router,
    body::Body,
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Utc};
use image::{ImageFormat, ImageReader, codecs::jpeg::JpegEncoder};
use reqwest::{Client, header::HeaderMap as RequestHeaders};
use scraper::{ElementRef, Html, Selector};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool, Row};
use std::{
    collections::{HashMap, HashSet},
    fmt,
    io::Cursor,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use url::{Host, Url};

const EXTRACT_VERSION: &str = "reader-dom-2";
const PREVIOUS_SCOPED_VERSION: &str = "reader-dom-3";
pub(crate) const SCOPED_VERSION: &str = "reader-dom-4";

fn publisher_body(host: Option<&str>) -> Option<&'static str> {
    match host {
        Some("www.hindustantimes.com") => Some(".articleDetail .taboola-readmore .listElements .artContent"),
        Some("www.livemint.com") => Some(".storyBox .taboola-readmore .storyContent"),
        _ => None,
    }
}

pub(crate) fn improved_publisher_extractor(url: &str, version: &str) -> bool {
    version != SCOPED_VERSION
        && Url::parse(url).ok().is_some_and(|url| publisher_body(url.host_str()).is_some())
}
const MAX_PAGE: usize = 4 * 1024 * 1024;
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const MAX_IMAGES: usize = 8;
const MAX_REDIRECTS: usize = 4;
const MAX_PIXELS: u64 = 20_000_000;
const USER_AGENT: &str = "RedLetter/1.0 (news source retrieval)";
static CONCURRENCY: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(6));
static ROBOTS: LazyLock<Mutex<HashMap<String, (Instant, Robots)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone)]
pub struct RetrievalError(pub &'static str);
impl fmt::Display for RetrievalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Source retrieval: {}", self.0)
    }
}
impl std::error::Error for RetrievalError {}
fn failure(code: &'static str) -> anyhow::Error {
    RetrievalError(code).into()
}

#[derive(Clone)]
struct Policy {
    id: String,
    article_hosts: Vec<String>,
    image_hosts: Vec<String>,
    brief: bool,
    brief_fallback: bool,
    body_retrieval: bool,
    body_model: bool,
    article_evidence: bool,
    image_storage: bool,
    image_publication: bool,
    image_storage_requires_item_grant: bool,
    image_requires_item_grant: bool,
    image_item_grant_hosts: Vec<String>,
    version: String,
    text_version: String,
    rate_seconds: u64,
    max_age_seconds: i64,
    api_template: Option<String>,
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn stable_id(prefix: &str, parts: &[&str]) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    format!("{prefix}_{:x}", digest.finalize())
}
fn registry() -> Result<Value> {
    crate::runtime_config::registry()
}

/// Read authoritative rights in the same transaction as the protected action.
/// Administration changes use the publication advisory lock.
pub(crate) async fn live_registry(db: &mut PgConnection) -> Result<Value> {
    let base = crate::runtime_config::base_registry()?;
    let overrides = crate::runtime_config::overrides(db).await?;
    crate::runtime_config::merge_registry(&base, &overrides, false)
}

/// Feed scheduling can be disabled without rescinding permission for work
/// already published. Rights changes on a disabled feed still take effect.
pub(crate) async fn rights_registry(db: &mut PgConnection) -> Result<Value> {
    let base = crate::runtime_config::base_registry()?;
    let overrides = crate::runtime_config::overrides(db).await?;
    crate::runtime_config::merge_registry(&base, &overrides, true)
}

pub async fn backfill_authorizations(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> Result<()> {
    let registry = rights_registry(&mut **tx).await?;
    for entry in registry.as_array().context("Expected a source list")? {
        let source = entry["id"].as_str().context("Missing source ID")?;
        let policy = policy_from(&registry, source)?;
        sqlx::query(
            "UPDATE source_snapshots SET text_authorization_version=$3
             WHERE source_id=$1 AND policy_version=$2 AND text_authorization_version IS NULL",
        )
        .bind(source)
        .bind(&policy.version)
        .bind(&policy.text_version)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn text_authorized(stored: Option<&str>, legacy: &str, policy: &Policy) -> bool {
    match stored {
        Some(version) => version == policy.text_version,
        None => legacy == policy.version,
    }
}

// Text decisions must remain independent of image grants and their validation.
fn text_policy_from(registry: &Value, source: &str) -> Result<Policy> {
    let entry = registry
        .as_array()
        .and_then(|items| items.iter().find(|e| e["id"] == source))
        .ok_or_else(|| failure("source_not_registered"))?;
    let mut text = serde_json::Map::new();
    for key in [
        "id",
        "article_hosts",
        "body_retrieval_allowed",
        "body_model_allowed",
        "article_evidence_allowed",
        "policy_version",
        "feed_brief_allowed",
        "feed_brief_fallback_allowed",
        "primary_source",
    ] {
        if let Some(value) = entry.get(key) {
            text.insert(key.into(), value.clone());
        }
    }
    policy_from(&json!([Value::Object(text)]), source)
}
pub(crate) fn validate_registry(registry: &Value) -> Result<()> {
    for entry in registry.as_array().context("Expected a source list")? {
        policy_from(registry, entry["id"].as_str().context("Missing source ID")?)?;
    }
    Ok(())
}
fn policy_from(registry: &Value, source_id: &str) -> Result<Policy> {
    let entry = registry
        .as_array()
        .and_then(|entries| entries.iter().find(|e| e["id"] == source_id))
        .ok_or_else(|| failure("source_not_registered"))?;
    let flag = |key: &str| -> Result<bool> {
        match entry.get(key) {
            None => Ok(false),
            Some(v) => v
                .as_bool()
                .with_context(|| format!("Invalid source policy {key}")),
        }
    };
    let hosts = |key: &str| -> Result<Vec<String>> {
        let Some(value) = entry.get(key) else {
            return Ok(Vec::new());
        };
        let array = value
            .as_array()
            .with_context(|| format!("Invalid source policy {key}"))?;
        ensure!(array.len() <= 32, "Too many source hosts");
        array
            .iter()
            .map(|v| {
                let host = v
                    .as_str()
                    .context("Source host must be a string")?
                    .to_ascii_lowercase();
                ensure!(valid_domain(&host), "Invalid source host");
                Ok(host)
            })
            .collect()
    };
    if let Some(overrides) = entry.get("image_item_overrides").filter(|v| !v.is_null()) {
        let items = overrides
            .as_object()
            .context("Invalid image item overrides")?;
        for (url, item) in items {
            ensure!(
                Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some()),
                "Invalid image item URL"
            );
            ensure!(item.is_object(), "Invalid image item policy");
            for key in ["storage_allowed", "publication_allowed"] {
                ensure!(
                    item.get(key).is_none_or(Value::is_boolean),
                    "Invalid image item policy {key}"
                );
            }
            ensure!(
                item.get("credit").is_none_or(|v| v
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 2000)),
                "Invalid image item credit"
            );
            ensure!(
                item.get("alt").is_none_or(|v| v
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 500)),
                "Invalid image item alt"
            );
        }
    }
    let rate = entry["request_interval_seconds"].as_u64().unwrap_or(2);
    let age = entry["snapshot_max_age_seconds"].as_i64().unwrap_or(1200);
    ensure!(
        (1..=30).contains(&rate) && (0..=86400).contains(&age),
        "Invalid retrieval limits"
    );
    // Include all policy fields in the fingerprint so permission changes create a new version.
    let mut policy_fields = json!({
        "body_retrieval_allowed":entry["body_retrieval_allowed"],
        "body_model_allowed":entry["body_model_allowed"],
        "article_evidence_allowed":entry["article_evidence_allowed"],
        "image_storage_allowed":entry["image_storage_allowed"],
        "image_publication_allowed":entry["image_publication_allowed"],
        "article_hosts":entry["article_hosts"], "image_hosts":entry["image_hosts"],
        "policy_version":entry["policy_version"], "content_api_url_template":entry["content_api_url_template"],
        "request_interval_seconds":rate, "snapshot_max_age_seconds":age,
        "image_item_overrides":entry["image_item_overrides"]
    });
    if let Some(value) = entry.get("image_publication_requires_item_grant") {
        policy_fields["image_publication_requires_item_grant"] = value.clone();
    }
    if let Some(value) = entry.get("image_storage_requires_item_grant") {
        policy_fields["image_storage_requires_item_grant"] = value.clone();
    }
    let image_item_grant_hosts = hosts("image_item_grant_hosts")?;
    let image_hosts = hosts("image_hosts")?;
    ensure!(
        image_item_grant_hosts
            .iter()
            .all(|host| image_hosts.contains(host)),
        "Per-item image hosts must also be listed in image_hosts"
    );
    if !image_item_grant_hosts.is_empty() {
        policy_fields["image_item_grant_hosts"] = json!(image_item_grant_hosts);
    }
    let brief = flag("feed_brief_allowed")?;
    let brief_fallback = flag("feed_brief_fallback_allowed")?;
    if brief_fallback {
        ensure!(
            !brief
                && !flag("primary_source")?
                && flag("body_retrieval_allowed")?
                && flag("body_model_allowed")?
                && flag("article_evidence_allowed")?,
            "Feed fallback requires a cleared non-primary publisher with full retrieval enabled"
        );
        policy_fields["feed_brief_fallback_allowed"] = json!(true);
    }
    if brief {
        ensure!(
            !flag("body_retrieval_allowed")? && !flag("primary_source")?,
            "Feed briefs must be corroborated and isolated from page retrieval"
        );
        if flag("image_storage_allowed")? || flag("image_publication_allowed")? {
            ensure!(
                flag("image_storage_requires_item_grant")?
                    && flag("image_publication_requires_item_grant")?
                    && entry["reference_images"].is_object(),
                "Feed brief photographs require explicit per-article and per-item grants"
            );
        }
        policy_fields["feed_brief_allowed"] = json!(true);
    }
    if let Some(references) = entry.get("reference_images") {
        let articles = references
            .as_object()
            .context("Invalid reference image mapping")?;
        for (article, urls) in articles {
            ensure!(
                Url::parse(article)?.scheme() == "https",
                "Invalid reference article URL"
            );
            let urls = urls.as_array().context("Invalid reference image list")?;
            ensure!(urls.len() <= MAX_IMAGES, "Too many reference images");
            for url in urls {
                let url = url.as_str().context("Invalid reference image URL")?;
                ensure!(
                    Url::parse(url)?.scheme() == "https",
                    "Invalid reference image URL"
                );
                let item = &entry["image_item_overrides"][url];
                // A missing or explicitly denied item revokes just this image.
                if item["storage_allowed"] == true && item["publication_allowed"] == true {
                    ensure!(
                        optional(item["alt"].as_str(), 500).is_some()
                            && optional(item["caption"].as_str(), 1000).is_some()
                            && optional(item["credit"].as_str(), 2000).is_some()
                            && optional(item["license"].as_str(), 2000).is_some(),
                        "Reference image lacks an explicit, contextual grant"
                    );
                }
            }
        }
        policy_fields["reference_images"] = references.clone();
    }
    Ok(Policy {
        brief,
        brief_fallback,
        id: source_id.to_owned(),
        article_hosts: hosts("article_hosts")?,
        image_hosts,
        body_retrieval: flag("body_retrieval_allowed")?,
        body_model: flag("body_model_allowed")?,
        article_evidence: flag("article_evidence_allowed")?,
        image_storage: flag("image_storage_allowed")?,
        image_publication: flag("image_publication_allowed")?,
        image_storage_requires_item_grant: flag("image_storage_requires_item_grant")?,
        image_requires_item_grant: flag("image_publication_requires_item_grant")?,
        image_item_grant_hosts,
        version: hash(policy_fields.to_string()),
        // A source's explicit rights revision and evidence scope govern text.
        // Polling, cache, extractor and image settings do not change this grant.
        text_version: format!(
            "text-v1:{}",
            hash(
                json!({
                    "policy_version":entry["policy_version"], "feed_brief_allowed":brief
                })
                .to_string()
            )
        ),
        rate_seconds: rate,
        max_age_seconds: age,
        api_template: entry["content_api_url_template"]
            .as_str()
            .map(str::to_owned),
    })
}
fn valid_domain(host: &str) -> bool {
    host.len() <= 253
        && host.contains('.')
        && !host.ends_with('.')
        && ![".local", ".localhost", ".internal", ".test", ".invalid"]
            .iter()
            .any(|s| host.ends_with(s))
        && host.split('.').all(|p| {
            !p.is_empty()
                && p.len() <= 63
                && !p.starts_with('-')
                && !p.ends_with('-')
                && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && host.parse::<IpAddr>().is_err()
}
fn validate_url(url: &Url, hosts: &[String]) -> Result<String> {
    let Some(Host::Domain(host)) = url.host() else {
        return Err(failure("unsafe_url"));
    };
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !valid_domain(host)
        || !hosts.iter().any(|allowed| allowed == host)
    {
        return Err(failure("unapproved_host"));
    }
    Ok(host.to_owned())
}
pub(crate) fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && b == 168)
                || (a == 192 && b == 0 && (c == 0 || c == 2))
                || (a == 192 && b == 88 && c == 99)
                || (a == 198 && (b == 18 || b == 19))
                || (a == 198 && b == 51 && c == 100)
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_ip(IpAddr::V4(v4));
            }
            let s = v6.segments();
            (s[0] & 0xe000) == 0x2000
                && s[0] != 0x2002
                && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 2 || s[1] == 0x10 || s[1] == 0xdb8))
        }
    }
}
async fn reserve_host(pool: &PgPool, host: &str, delay: u64) -> Result<()> {
    let delay = delay.clamp(1, 30) as f64;
    let at: Option<DateTime<Utc>> = sqlx::query_scalar(
        "INSERT INTO retrieval_host_limits(host,next_request_at)
         VALUES ($1,clock_timestamp()+$2 * interval '1 second')
         ON CONFLICT(host) DO UPDATE SET next_request_at =
             GREATEST(retrieval_host_limits.next_request_at,clock_timestamp()) + $2 * interval '1 second'
         WHERE retrieval_host_limits.next_request_at <= clock_timestamp() + interval '30 seconds'
         RETURNING next_request_at - $2 * interval '1 second'"
    ).bind(host).bind(delay).fetch_optional(pool).await?;
    let Some(at) = at else {
        return Err(failure("rate_limited"));
    };
    let wait = (at - Utc::now()).to_std().unwrap_or_default();
    tokio::time::sleep(wait).await;
    Ok(())
}

struct Fetched {
    url: Url,
    bytes: Vec<u8>,
    headers: RequestHeaders,
    status: reqwest::StatusCode,
}

#[derive(Clone, Default)]
struct Robots {
    rules: Vec<(bool, String)>,
    delay: u64,
}
fn robots_parse(text: &str) -> Robots {
    let mut groups: Vec<(Vec<String>, Vec<(bool, String)>, u64)> = Vec::new();
    let (mut agents, mut rules, mut delay) = (Vec::new(), Vec::new(), 0);
    let mut directives = false;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if name == "user-agent" {
            if directives {
                groups.push((
                    std::mem::take(&mut agents),
                    std::mem::take(&mut rules),
                    delay,
                ));
                delay = 0;
                directives = false;
            }
            agents.push(value.to_ascii_lowercase());
        } else if !agents.is_empty() {
            match name.as_str() {
                "allow" | "disallow" => {
                    directives = true;
                    if !value.is_empty() {
                        rules.push((name == "allow", value.to_owned()));
                    }
                }
                "crawl-delay" => {
                    directives = true;
                    if let Ok(seconds) = value.parse::<f64>() {
                        if seconds.is_finite() && seconds >= 0.0 {
                            delay = delay.max(seconds.ceil() as u64);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    if !agents.is_empty() {
        groups.push((agents, rules, delay));
    }
    let strength = |agent: &str| {
        if agent == "*" {
            1
        } else if "redletter".contains(agent) && !agent.is_empty() {
            agent.len() + 1
        } else {
            0
        }
    };
    let best = groups
        .iter()
        .flat_map(|(a, _, _)| a.iter().map(|s| strength(s)))
        .max()
        .unwrap_or(0);
    let mut result = Robots::default();
    if best > 0 {
        for (agents, rules, delay) in groups {
            if agents.iter().any(|a| strength(a) == best) {
                result.rules.extend(rules);
                result.delay = result.delay.max(delay);
            }
        }
    }
    result
}
fn robots_pattern(pattern: &str, path: &str) -> bool {
    let exact = pattern.ends_with('$');
    let pattern = pattern.strip_suffix('$').unwrap_or(pattern);
    let pieces: Vec<&str> = pattern.split('*').collect();
    let Some(first) = pieces.first() else {
        return false;
    };
    let Some(mut rest) = path.strip_prefix(first) else {
        return false;
    };
    for (i, piece) in pieces.iter().enumerate().skip(1) {
        if exact && i == pieces.len() - 1 {
            return rest.ends_with(piece);
        }
        let Some(offset) = rest.find(piece) else {
            return false;
        };
        rest = &rest[offset + piece.len()..];
    }
    !exact || rest.is_empty()
}
fn robots_allows(robots: &Robots, url: &Url) -> bool {
    let mut path = url.path().to_owned();
    if let Some(query) = url.query() {
        path.push('?');
        path.push_str(query);
    }
    robots
        .rules
        .iter()
        .filter(|(_, pattern)| robots_pattern(pattern, &path))
        .map(|(allow, pattern)| {
            (
                pattern.chars().filter(|c| !matches!(c, '*' | '$')).count(),
                *allow,
            )
        })
        .max()
        .is_none_or(|(_, allow)| allow)
}
fn canonical_robots_redirect(current: &Url, location: &str, hosts: &[String]) -> Result<Url> {
    let source = validate_url(current, hosts)?;
    let target = current
        .join(location)
        .map_err(|_| failure("invalid_redirect"))?;
    let destination = validate_url(&target, hosts)?;
    if current.path() != "/robots.txt"
        || current.query().is_some()
        || current.fragment().is_some()
        || source.starts_with("www.")
        || destination != format!("www.{source}")
        || target.path() != "/robots.txt"
        || target.query().is_some()
        || target.fragment().is_some()
    {
        return Err(failure("invalid_redirect"));
    }
    Ok(target)
}
async fn fetch_robots(
    pool: &PgPool,
    initial: &Url,
    hosts: &[String],
    delay: u64,
) -> Result<Fetched> {
    let mut url = initial.clone();
    for _ in 0..=MAX_REDIRECTS {
        let fetched = safe_get_single(pool, &url, hosts, delay, 256 * 1024).await?;
        if !fetched.status.is_redirection() {
            return Ok(fetched);
        }
        if !matches!(fetched.status.as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Err(failure("robots_unavailable"));
        }
        let location = fetched
            .headers
            .get(reqwest::header::LOCATION)
            .and_then(|h| h.to_str().ok())
            .ok_or_else(|| failure("invalid_redirect"))?;
        url = canonical_robots_redirect(&url, location, hosts)?;
    }
    Err(failure("redirect_limit"))
}
async fn check_robots(pool: &PgPool, url: &Url, hosts: &[String], delay: u64) -> Result<u64> {
    let host = validate_url(url, hosts)?;
    let cached = ROBOTS
        .lock()
        .unwrap()
        .get(&host)
        .filter(|(at, _)| at.elapsed() < Duration::from_secs(3600))
        .map(|(_, r)| r.clone());
    let robots = if let Some(robots) = cached {
        robots
    } else {
        let robots_url = Url::parse(&format!("https://{host}/robots.txt"))?;
        let fetched = fetch_robots(pool, &robots_url, hosts, delay).await?;
        let rules = match fetched.status.as_u16() {
            206 => return Err(failure("robots_unavailable")),
            200..=299 => robots_parse(&String::from_utf8_lossy(&fetched.bytes)),
            404 | 410 => Robots::default(),
            401 | 403 => return Err(failure("crawler_disallowed")),
            _ => return Err(failure("robots_unavailable")),
        };
        if rules.delay > 0 && rules.delay <= 30 {
            let mut visited = vec![host.clone()];
            if let Some(final_host) = fetched.url.host_str() {
                if final_host != host {
                    visited.push(final_host.to_owned());
                }
            }
            sqlx::query("UPDATE retrieval_host_limits SET next_request_at=GREATEST(next_request_at,clock_timestamp()+$2 * interval '1 second') WHERE host=ANY($1)")
                .bind(&visited).bind(rules.delay as f64).execute(pool).await?;
        }
        ROBOTS
            .lock()
            .unwrap()
            .insert(host, (Instant::now(), rules.clone()));
        rules
    };
    if !robots_allows(&robots, url) {
        return Err(failure("crawler_disallowed"));
    }
    if robots.delay > 30 {
        return Err(failure("rate_limited"));
    }
    Ok(delay.max(robots.delay))
}
// A redirect is checked against robots at the target as well as the requested URL.
// Follow redirects one hop at a time so a permitted path cannot redirect into a disallowed one.
async fn permitted_get(
    pool: &PgPool,
    initial: &Url,
    hosts: &[String],
    delay: u64,
    limit: usize,
) -> Result<Fetched> {
    let mut url = initial.clone();
    for _ in 0..=MAX_REDIRECTS {
        let host_delay = check_robots(pool, &url, hosts, delay).await?;
        // safe_get with one hop uses the same DNS and response limits as all other requests.
        let fetched = safe_get_single(pool, &url, hosts, host_delay, limit).await?;
        if !fetched.status.is_redirection() {
            return Ok(fetched);
        }
        let location = fetched
            .headers
            .get(reqwest::header::LOCATION)
            .and_then(|h| h.to_str().ok())
            .ok_or_else(|| failure("invalid_redirect"))?;
        url = url
            .join(location)
            .map_err(|_| failure("invalid_redirect"))?;
        url.set_fragment(None);
    }
    Err(failure("redirect_limit"))
}
async fn safe_get_single(
    pool: &PgPool,
    initial: &Url,
    hosts: &[String],
    delay: u64,
    limit: usize,
) -> Result<Fetched> {
    let mut url = initial.clone();
    url.set_fragment(None);
    let host = validate_url(&url, hosts)?;
    let addresses: Vec<SocketAddr> = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::net::lookup_host((host.as_str(), 443)),
    )
    .await
    .map_err(|_| failure("dns_timeout"))?
    .map_err(|_| failure("dns_failed"))?
    .collect();
    if addresses.is_empty() || addresses.iter().any(|a| !public_ip(a.ip())) {
        return Err(failure("unsafe_address"));
    }
    reserve_host(pool, &host, delay).await?;
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(18))
        .resolve_to_addrs(&host, &addresses)
        .build()?;
    let mut response = client.get(url.clone()).send().await.map_err(|e| {
        if e.is_timeout() {
            failure("timeout")
        } else {
            failure("request_failed")
        }
    })?;
    let status = response.status();
    if status.is_redirection() {
        return Ok(Fetched {
            url,
            bytes: Vec::new(),
            headers: response.headers().clone(),
            status,
        });
    }
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(failure("response_too_large"));
    }
    let headers = response.headers().clone();
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| failure("response_failed"))?
    {
        if chunk.len() > limit.saturating_sub(bytes.len()) {
            return Err(failure("response_too_large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Fetched {
        url,
        bytes,
        headers,
        status,
    })
}

#[derive(Clone)]
struct Block {
    kind: String,
    text: String,
}
#[derive(Clone)]
struct Picture {
    url: Url,
    caption: Option<String>,
    alt: Option<String>,
    credit: Option<String>,
    rights: Value,
    provenance: String,
    width: Option<i32>,
    height: Option<i32>,
}
struct Extracted {
    title: String,
    author: Option<String>,
    language: Option<String>,
    canonical: Option<Url>,
    published: Option<DateTime<Utc>>,
    modified: Option<DateTime<Utc>>,
    blocks: Vec<Block>,
    pictures: Vec<Picture>,
}
fn selector(s: &str) -> Selector {
    Selector::parse(s).expect("constant CSS selector")
}
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn optional(s: Option<&str>, max: usize) -> Option<String> {
    let value = clean(s?);
    if value.is_empty() || value.chars().count() > max {
        None
    } else {
        Some(value)
    }
}
fn attr<'a>(element: ElementRef<'a>, name: &str) -> Option<&'a str> {
    element.value().attr(name)
}
fn metadata(doc: &Html, keys: &[&str]) -> Option<String> {
    let sel = selector("meta");
    keys.iter().find_map(|key| {
        doc.select(&sel).find_map(|e| {
            if ["property", "name", "itemprop"]
                .iter()
                .any(|a| attr(e, a).is_some_and(|v| v.eq_ignore_ascii_case(key)))
            {
                optional(attr(e, "content"), 2048)
            } else {
                None
            }
        })
    })
}
fn parse_date(s: Option<&str>) -> Option<DateTime<Utc>> {
    let s = s?;
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            DateTime::parse_from_rfc2822(s)
                .map(|d| d.with_timezone(&Utc))
                .ok()
        })
        .or_else(|| {
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|d| d.and_utc())
        })
}
fn article_json(doc: &Html) -> Option<Value> {
    fn find(v: &Value) -> Option<Value> {
        match v {
            Value::Array(a) => a.iter().find_map(find),
            Value::Object(m) => {
                let article = m.get("@type").is_some_and(|t| {
                    let match_type = |s: &str| {
                        matches!(
                            s.to_ascii_lowercase().as_str(),
                            "article"
                                | "newsarticle"
                                | "reportagenewsarticle"
                                | "analysisnewsarticle"
                                | "opinionnewsarticle"
                                | "blogposting"
                        )
                    };
                    t.as_str().is_some_and(match_type)
                        || t.as_array()
                            .is_some_and(|a| a.iter().filter_map(Value::as_str).any(match_type))
                });
                if article {
                    Some(v.clone())
                } else {
                    m.values().find_map(find)
                }
            }
            _ => None,
        }
    }
    doc.select(&selector("script[type='application/ld+json']"))
        .find_map(|e| {
            let data = e.text().collect::<String>();
            serde_json::from_str::<Value>(&data)
                .ok()
                .and_then(|v| find(&v))
        })
}
fn value_name(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return optional(Some(s), 500);
    }
    if let Some(a) = v.as_array() {
        let names: Vec<_> = a.iter().filter_map(value_name).collect();
        return (!names.is_empty()).then(|| names.join(", "));
    }
    optional(v["name"].as_str(), 500)
}
fn excluded(e: ElementRef<'_>) -> bool {
    let tag = e.value().name();
    if matches!(
        tag,
        "script"
            | "style"
            | "noscript"
            | "template"
            | "nav"
            | "footer"
            | "header"
            | "aside"
            | "form"
            | "button"
            | "svg"
            | "iframe"
            | "figure"
            | "figcaption"
    ) {
        return true;
    }
    if attr(e, "hidden").is_some() || attr(e, "aria-hidden") == Some("true") {
        return true;
    }
    let class = format!(
        "{} {}",
        attr(e, "class").unwrap_or(""),
        attr(e, "id").unwrap_or("")
    )
    .to_ascii_lowercase();
    [
        "advertisement",
        "ad-container",
        "related-story",
        "related-content",
        "recommendation",
        "newsletter",
        "social-share",
        "share-buttons",
        "outbrain",
        "taboola",
        "cookie-banner",
        "subscription-prompt",
        "comments",
        "most-read",
    ]
    .iter()
    .any(|s| class.contains(s))
}
fn extract_blocks(root: ElementRef<'_>) -> Vec<Block> {
    fn flush(pending: &mut String, kind: Option<&'static str>, blocks: &mut Vec<Block>) {
        let text = clean(pending);
        pending.clear();
        if let Some(kind) = kind {
            if !text.is_empty() {
                blocks.push(Block {
                    kind: kind.into(),
                    text,
                });
            }
        }
    }
    fn visit(
        e: ElementRef<'_>,
        inherited: Option<&'static str>,
        pending: &mut String,
        blocks: &mut Vec<Block>,
        depth: usize,
    ) {
        if depth > 128 {
            blocks.push(Block {
                kind: "invalid".into(),
                text: "x".repeat(50_001),
            });
            return;
        }
        if excluded(e) {
            return;
        }
        let tag = e.value().name();
        if tag == "h1" {
            return;
        }
        if tag == "br" {
            flush(pending, inherited, blocks);
            return;
        }
        if tag == "tr" {
            flush(pending, inherited, blocks);
            let text = e
                .select(&selector("th,td"))
                .map(|cell| clean(&cell.text().collect::<Vec<_>>().join(" ")))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            if !text.is_empty() {
                blocks.push(Block {
                    kind: "table_row".into(),
                    text,
                });
            }
            return;
        }
        let kind = match tag {
            "p" => Some(inherited.unwrap_or("paragraph")),
            "li" => Some("list"),
            "blockquote" => Some("quote"),
            "pre" => Some("pre"),
            "h2" | "h3" | "h4" | "h5" | "h6" => Some("heading"),
            "div" | "section" | "article" | "main" if inherited.is_some() => inherited,
            "div" | "section" | "article" | "main"
                if inherited.is_none()
                    && e.children().any(|c| {
                        c.value()
                            .as_text()
                            .is_some_and(|t| !t.text.trim().is_empty())
                            || ElementRef::wrap(c).is_some_and(|el| {
                                matches!(
                                    el.value().name(),
                                    "span" | "a" | "em" | "strong" | "b" | "i"
                                )
                            })
                    }) =>
            {
                Some("paragraph")
            }
            _ => None,
        };
        let boundary = kind.is_some();
        let active = kind.or(inherited);
        if boundary {
            flush(pending, inherited, blocks);
        }
        for child in e.children() {
            if let Some(text) = child.value().as_text() {
                if active.is_some() {
                    pending.push_str(text.text.as_ref());
                }
            } else if let Some(element) = ElementRef::wrap(child) {
                visit(element, active, pending, blocks, depth + 1);
            }
        }
        if boundary {
            flush(pending, active, blocks);
        }
    }
    let mut blocks = Vec::new();
    let mut pending = String::new();
    visit(root, None, &mut pending, &mut blocks, 0);
    blocks
}

fn picture_url(base: &Url, value: &str) -> Option<Url> {
    let mut url = base.join(value.trim()).ok()?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}
fn best_image_attr(e: ElementRef<'_>) -> Option<String> {
    // Select a bounded responsive variant, preferring the largest width up to 1920.
    for key in ["data-srcset", "srcset"] {
        if let Some(set) = attr(e, key) {
            let options: Vec<_> = set
                .split(',')
                .filter_map(|part| {
                    let mut fields = part.split_whitespace();
                    let url = fields.next()?;
                    if url.starts_with("data:") {
                        return None;
                    }
                    let width = fields
                        .next()
                        .and_then(|v| v.strip_suffix('w'))
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(0);
                    Some((width, url))
                })
                .collect();
            if let Some((_, url)) = options
                .iter()
                .filter(|(w, _)| *w <= 1920)
                .max_by_key(|(w, _)| *w)
                .or_else(|| options.iter().min_by_key(|(w, _)| *w))
            {
                return Some((*url).to_owned());
            }
        }
    }
    ["data-src", "data-original", "src"].iter().find_map(|key| {
        attr(e, key)
            .filter(|s| !s.starts_with("data:"))
            .map(str::to_owned)
    })
}
// GOV.UK lead figures use a 300px src and advertise the same image at 960px
// in a later og:image tag. Match the complete filename and asset host before
// using the larger rendition. Other publishers and unrelated metadata are untouched.
fn gov_uk_rendition_name(url: &Url, size: &str) -> Option<String> {
    if url.scheme() != "https"
        || url.host_str() != Some("assets.publishing.service.gov.uk")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let parts: Vec<_> = url.path_segments()?.collect();
    if parts.len() != 3
        || parts[0] != "media"
        || parts[1].len() != 24
        || !parts[1].bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    parts[2]
        .strip_prefix(size)?
        .strip_prefix('_')
        .map(str::to_owned)
}
fn promote_gov_uk_renditions(doc: &Html, base: &Url, pictures: &mut Vec<Picture>) {
    if base.scheme() != "https" || base.host_str() != Some("www.gov.uk") {
        return;
    }
    let candidates: Vec<_> = doc
        .select(&selector("meta[property='og:image']"))
        .filter_map(|e| attr(e, "content"))
        .filter_map(|s| picture_url(base, s))
        .filter_map(|url| gov_uk_rendition_name(&url, "s960").map(|name| (name, url)))
        .collect();
    for picture in pictures.iter_mut() {
        let Some(name) = gov_uk_rendition_name(&picture.url, "s300") else {
            continue;
        };
        let mut matches = candidates
            .iter()
            .filter(|(candidate, _)| *candidate == name);
        if let Some((_, url)) = matches.next() {
            if matches.next().is_none() {
                picture.url = url.clone();
                picture.width = None;
                picture.height = None;
            }
        }
    }
}
fn structured_pictures(value: &Value, base: &Url, out: &mut Vec<Picture>) {
    if let Some(array) = value.as_array() {
        for v in array {
            structured_pictures(v, base, out);
        }
        return;
    }
    let url = value
        .as_str()
        .or_else(|| value["contentUrl"].as_str())
        .or_else(|| value["url"].as_str());
    let Some(url) = url.and_then(|u| picture_url(base, u)) else {
        return;
    };
    if out.iter().any(|p| p.url == url) || out.len() >= MAX_IMAGES {
        return;
    }
    out.push(Picture {
        url,
        caption: optional(value["caption"].as_str(), 2000),
        alt: optional(value["description"].as_str(), 500),
        credit: optional(value["creditText"].as_str(), 2000)
            .or_else(|| value_name(&value["creator"])),
        rights: json!({"license":value["license"],"acquireLicensePage":value["acquireLicensePage"],
            "copyrightNotice":value["copyrightNotice"]}),
        provenance: "structured".into(),
        width: value["width"]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .or_else(|| {
                value["width"]["value"]
                    .as_i64()
                    .and_then(|n| i32::try_from(n).ok())
            }),
        height: value["height"]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .or_else(|| {
                value["height"]["value"]
                    .as_i64()
                    .and_then(|n| i32::try_from(n).ok())
            }),
    });
}
fn dom_pictures(root: ElementRef<'_>, base: &Url, structured: &Value) -> Vec<Picture> {
    let mut out = Vec::new();
    for image in root.select(&selector("img")) {
        if out.len() >= MAX_IMAGES {
            break;
        }
        if image
            .ancestors()
            .filter_map(ElementRef::wrap)
            .take_while(|a| *a != root)
            .any(|e| excluded(e) && e.value().name() != "figure")
        {
            continue;
        }
        if attr(image, "width")
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|v| v < 100)
            || attr(image, "height")
                .and_then(|v| v.parse::<u32>().ok())
                .is_some_and(|v| v < 80)
        {
            continue;
        }
        let Some(url) = best_image_attr(image).and_then(|v| picture_url(base, &v)) else {
            continue;
        };
        if out.iter().any(|p: &Picture| p.url == url) {
            continue;
        }
        let figure = image
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|a| a.value().name() == "figure");
        // A caption belongs to a figure only when it contains exactly one image.
        let single_figure = figure.filter(|f| {
            f.select(&selector("img"))
                .filter(|i| {
                    i.ancestors()
                        .filter_map(ElementRef::wrap)
                        .find(|a| a.value().name() == "figure")
                        == Some(*f)
                })
                .count()
                == 1
        });
        let caption = single_figure
            .and_then(|f| {
                f.select(&selector("figcaption")).find(|c| {
                    c.ancestors()
                        .filter_map(ElementRef::wrap)
                        .find(|a| a.value().name() == "figure")
                        == Some(f)
                })
            })
            .and_then(|c| optional(Some(&c.text().collect::<Vec<_>>().join(" ")), 2000));
        let credit = single_figure
            .and_then(|f| {
                f.select(&selector(
                    "[itemprop=creditText],.credit,.photo-credit,.image-credit,.copyright",
                ))
                .find(|c| {
                    c.ancestors()
                        .filter_map(ElementRef::wrap)
                        .find(|a| a.value().name() == "figure")
                        == Some(f)
                })
            })
            .and_then(|c| optional(Some(&c.text().collect::<Vec<_>>().join(" ")), 2000));
        out.push(Picture {
            url,
            caption,
            alt: optional(attr(image, "alt"), 500),
            credit,
            rights: json!({}),
            provenance: if figure.is_some() {
                "figure"
            } else {
                "article_image"
            }
            .into(),
            width: attr(image, "width").and_then(|v| v.parse().ok()),
            height: attr(image, "height").and_then(|v| v.parse().ok()),
        });
    }
    let mut structured_out = Vec::new();
    structured_pictures(&structured["image"], base, &mut structured_out);
    for picture in structured_out {
        if let Some(existing) = out.iter_mut().find(|p| p.url == picture.url) {
            if existing.caption.is_none() {
                existing.caption = picture.caption;
            }
            if existing.alt.is_none() {
                existing.alt = picture.alt;
            }
            if existing.credit.is_none() {
                existing.credit = picture.credit;
            }
            existing.rights = picture.rights;
        } else if out.len() < MAX_IMAGES {
            out.push(picture);
        }
    }
    out
}

fn restricted_json(v: &Value) -> bool {
    v["isAccessibleForFree"] == false
        || v["isAccessibleForFree"] == "False"
        || v["isAccessibleForFree"] == "false"
        || v["accessibility"] == "restricted"
}
fn restriction_text(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "subscribe to continue reading",
        "subscribe to read the full",
        "sign in to read the full",
        "sign in to continue reading",
        "this article is for subscribers",
        "this article is only available to subscribers",
        "you have reached your free article limit",
        "to continue reading, please",
        "this content is for subscribers",
        "you need a subscription to read",
        "please enable javascript to view this article",
        "this article is no longer available",
        "this page is not available",
        "unlock this article",
        "read the full article",
        "read the full story",
        "this is a preview",
        "content has been truncated",
        "article has been truncated",
    ]
    .iter()
    .any(|s| text.contains(s))
}
fn quality(blocks: &[Block]) -> bool {
    let substantive: Vec<_> = blocks
        .iter()
        .filter(|b| b.kind != "heading" && b.text.chars().count() >= 35)
        .collect();
    let total: usize = substantive.iter().map(|b| b.text.chars().count()).sum();
    total >= 400
        && (substantive.len() >= 2 || total >= 700)
        && !blocks.iter().any(|b| restriction_text(&b.text))
        && !blocks.iter().any(|b| b.text.chars().count() > 50_000)
}
fn words(s: &str) -> HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2)
        .map(str::to_lowercase)
        .collect()
}
fn title_matches(report: &str, title: &str) -> bool {
    let a = words(report);
    let b = words(title);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let common = a.intersection(&b).count();
    common >= 2 && common as f64 / a.len() as f64 >= 0.65
}
pub(crate) fn bbc_rss_tracking(url: &Url) -> bool {
    matches!(url.host_str(), Some("www.bbc.co.uk" | "www.bbc.com"))
        && url.query_pairs().any(|(key, value)| {
            matches!(key.as_ref(), "at_medium" | "at_campaign") && value.eq_ignore_ascii_case("rss")
        })
}

fn same_article(a: &Url, b: &Url) -> bool {
    fn relevant_query(url: &Url) -> Vec<(String, String)> {
        let mut pairs: Vec<_> = url
            .query_pairs()
            .filter(|(k, value)| {
                let key = k.to_ascii_lowercase();
                !key.starts_with("utm_")
                    && !matches!(key.as_str(), "fbclid" | "gclid" | "mc_cid" | "mc_eid")
                    && !(bbc_rss_tracking(url) && matches!(key.as_str(), "at_medium" | "at_campaign")
                        && value.eq_ignore_ascii_case("rss"))
            })
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        pairs.sort();
        pairs
    }
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.path().trim_end_matches('/') == b.path().trim_end_matches('/')
        && relevant_query(a) == relevant_query(b)
}

fn canonical_meta(doc: &Html, base: &Url, structured: &Value) -> Option<Url> {
    let sel = selector("link[rel=canonical]");
    doc.select(&sel)
        .find_map(|e| attr(e, "href").and_then(|s| picture_url(base, s)))
        .or_else(|| metadata(doc, &["og:url"]).and_then(|s| picture_url(base, &s)))
        .or_else(|| {
            structured["mainEntityOfPage"]
                .as_str()
                .or_else(|| structured["mainEntityOfPage"]["@id"].as_str())
                .and_then(|s| picture_url(base, s))
        })
}
fn visible_text(root: ElementRef<'_>) -> String {
    root.descendants()
        .filter_map(|n| {
            let text = n.value().as_text()?;
            let hidden = n.ancestors().filter_map(ElementRef::wrap).any(|e| {
                matches!(
                    e.value().name(),
                    "script" | "style" | "noscript" | "template"
                ) || attr(e, "hidden").is_some()
                    || attr(e, "aria-hidden") == Some("true")
            });
            (!hidden).then_some(text.text.as_ref())
        })
        .collect::<Vec<_>>()
        .join(" ")
}
fn pib_release_id(base: &Url) -> Option<String> {
    if base.scheme() != "https"
        || !matches!(base.host_str(), Some("pib.gov.in" | "www.pib.gov.in"))
        || base.path() != "/PressReleaseIframePage.aspx"
        || base.port().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
        || base.fragment().is_some()
    {
        return None;
    }
    let mut id = None;
    let mut seen = HashSet::new();
    for (key, value) in base.query_pairs() {
        if !seen.insert(key.to_string()) {
            return None;
        }
        match key.as_ref() {
            "PRID" if !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()) => {
                id = Some(value.into_owned());
            }
            "reg" if !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()) => {}
            "lang" if value == "2" => {}
            _ => return None,
        }
    }
    id
}
fn extract_pib_release(
    doc: &Html,
    base: &Url,
    report_title: &str,
    title: String,
) -> Result<Extracted> {
    let id = pib_release_id(base).ok_or_else(|| failure("article_mismatch"))?;
    let matching_id = doc
        .select(&selector("input#hydpermid"))
        .filter_map(|e| attr(e, "value"))
        .collect::<Vec<_>>();
    if matching_id != [id.as_str()] {
        return Err(failure("article_mismatch"));
    }
    let roots = doc
        .select(&selector(".innner-page-main-about-us-content-right-part"))
        .collect::<Vec<_>>();
    if roots.len() != 1 {
        return Err(failure("incomplete"));
    }
    let root = roots[0];
    let heading = root
        .select(&selector("h1#Titleh2"))
        .next()
        .and_then(|e| optional(Some(&e.text().collect::<Vec<_>>().join(" ")), 2000))
        .ok_or_else(|| failure("missing_title"))?;
    if !title_matches(report_title, &heading) {
        return Err(failure("article_mismatch"));
    }
    // The release body is between the visible date and release identifier.
    // Sibling selection excludes sharing controls, the PDF duplicate and modals.
    let mut in_body = false;
    let mut ended = false;
    let mut blocks = Vec::new();
    for element in root.children().filter_map(ElementRef::wrap) {
        match attr(element, "id") {
            Some("PrDateTime") => {
                in_body = true;
                continue;
            }
            Some("ReleaseId") if in_body => {
                let release = clean(&element.text().collect::<Vec<_>>().join(" "));
                if !release
                    .split(|c: char| !c.is_ascii_digit())
                    .any(|n| n == id)
                {
                    return Err(failure("article_mismatch"));
                }
                ended = true;
                break;
            }
            _ => {}
        }
        if in_body && !excluded(element) {
            blocks.extend(extract_blocks(element));
        }
    }
    if !ended || !quality(&blocks) {
        return Err(failure("incomplete"));
    }
    let ministry = root
        .select(&selector("#MinistryName"))
        .next()
        .and_then(|e| optional(Some(&e.text().collect::<Vec<_>>().join(" ")), 500));
    let author = match ministry {
        Some(name) if !name.to_ascii_lowercase().starts_with("pib") => {
            Some(format!("{name}, Press Information Bureau"))
        }
        _ => Some("Press Information Bureau".into()),
    };
    Ok(Extracted {
        title,
        author,
        language: Some("en".into()),
        canonical: Some(base.clone()),
        published: None,
        modified: None,
        blocks,
        pictures: Vec::new(),
    })
}
fn extract_html(html: &str, base: &Url, report_title: &str) -> Result<Extracted> {
    let doc = Html::parse_document(html);
    let structured = article_json(&doc).unwrap_or(Value::Null);
    if doc
        .select(&selector(
            "[class*=paywall], [id*=paywall], [data-paywall], [class*=subscription-wall]",
        ))
        .next()
        .is_some()
    {
        return Err(failure("restricted"));
    }
    if restricted_json(&structured) {
        return Err(failure("restricted"));
    }
    let title = optional(structured["headline"].as_str(), 2000)
        .or_else(|| metadata(&doc, &["og:title", "twitter:title"]))
        .or_else(|| {
            doc.select(&selector("h1"))
                .find_map(|e| optional(Some(&e.text().collect::<Vec<_>>().join(" ")), 2000))
        })
        .ok_or_else(|| failure("missing_title"))?;
    if !title_matches(report_title, &title) {
        return Err(failure("article_mismatch"));
    }
    if restriction_text(&visible_text(doc.root_element())) {
        return Err(failure("restricted"));
    }
    if pib_release_id(base).is_some() {
        return extract_pib_release(&doc, base, report_title, title);
    }
    // These publishers wrap their public story body in a recommendation widget.
    // Select only the body inside the wrapper. Keep the widget and surrounding
    // author cards out of the evidence, including when the article is a preview.
    let mut chosen = None;
    if let Some(body) = publisher_body(base.host_str()) {
        let scope = selector(body);
        let mut roots = doc.select(&scope);
        if let Some(root) = roots.next() {
            let mut blocks = extract_blocks(root);
            // Hindustan Times sometimes splits one story around an ad. Only
            // join sibling fragments when the publisher supplies a word count.
            let rest: Vec<_> = roots.collect();
            if !rest.is_empty() {
                let expected = structured["wordCount"].as_u64().unwrap_or(0);
                if base.host_str() != Some("www.hindustantimes.com") || expected == 0
                    || rest.len() > 5 || rest.iter().any(|r| r.parent() != root.parent())
                {
                    return Err(failure("incomplete"));
                }
                for fragment in &rest {
                    let more = extract_blocks(*fragment);
                    if more.is_empty() || more.iter().any(|b| blocks.iter().any(|old| old.text == b.text)) {
                        return Err(failure("incomplete"));
                    }
                    blocks.extend(more);
                }
                let words: usize = blocks.iter().map(|b| b.text.split_whitespace().count()).sum();
                if words as f64 > expected as f64 * 1.25 {
                    return Err(failure("incomplete"));
                }
            }
            if !quality(&blocks)
                || root.ancestors().filter_map(ElementRef::wrap).any(|ancestor| {
                    attr(ancestor, "hidden").is_some() || attr(ancestor, "aria-hidden") == Some("true")
                        || matches!(ancestor.value().name(), "template" | "noscript" | "aside" | "nav" | "footer")
                })
            {
                return Err(failure("incomplete"));
            }
            chosen = Some((root, blocks));
        }
    }
    for selectors in [
        "article,[itemprop=articleBody],.article-body,.story-body,.entry-content,.article__body",
        "main,[role=main]",
    ] {
        if chosen.is_some() {
            break;
        }
        let best = doc
            .select(&selector(selectors))
            .filter(|e| !excluded(*e))
            .map(|e| {
                let blocks = extract_blocks(e);
                let score: usize = blocks.iter().map(|b| b.text.len()).sum();
                (e, blocks, score)
            })
            .filter(|(_, blocks, _)| quality(blocks))
            .max_by_key(|(_, _, score)| *score);
        if let Some((root, blocks, _)) = best {
            chosen = Some((root, blocks));
            break;
        }
    }
    let (root, blocks) = chosen.ok_or_else(|| failure("incomplete"))?;
    if let Some(canonical) = canonical_meta(&doc, base, &structured) {
        if !same_article(&canonical, base) {
            return Err(failure("article_mismatch"));
        }
    }
    if let Some(expected) = structured["wordCount"].as_u64() {
        let observed: usize = blocks
            .iter()
            .map(|b| b.text.split_whitespace().count())
            .sum();
        if expected > 0 && (observed as f64) < expected as f64 * 0.75 {
            return Err(failure("incomplete"));
        }
    }
    let mut pictures = dom_pictures(root, base, &structured);
    promote_gov_uk_renditions(&doc, base, &mut pictures);
    if pictures.len() < MAX_IMAGES {
        if let Some(url) =
            metadata(&doc, &["og:image", "twitter:image"]).and_then(|s| picture_url(base, &s))
        {
            if !pictures.iter().any(|p| p.url == url) {
                pictures.push(Picture {
                    url,
                    caption: None,
                    alt: metadata(&doc, &["og:image:alt", "twitter:image:alt"])
                        .and_then(|s| optional(Some(&s), 500)),
                    credit: None,
                    rights: json!({}),
                    provenance: "page_metadata".into(),
                    width: None,
                    height: None,
                });
            }
        }
    }
    Ok(Extracted {
        title,
        author: value_name(&structured["author"])
            .or_else(|| metadata(&doc, &["author", "article:author"])),
        language: optional(structured["inLanguage"].as_str(), 40).or_else(|| {
            doc.select(&selector("html"))
                .find_map(|e| optional(attr(e, "lang"), 40))
        }),
        canonical: canonical_meta(&doc, base, &structured),
        published: parse_date(structured["datePublished"].as_str()).or_else(|| {
            parse_date(metadata(&doc, &["article:published_time", "datePublished"]).as_deref())
        }),
        modified: parse_date(structured["dateModified"].as_str()).or_else(|| {
            parse_date(metadata(&doc, &["article:modified_time", "dateModified"]).as_deref())
        }),
        blocks,
        pictures,
    })
}
fn json_body(v: &Value) -> Option<String> {
    let field = ["articleBody", "body", "content", "text"]
        .iter()
        .find_map(|k| v.get(k))
        .or_else(|| v.pointer("/details/body"))?;
    if let Some(text) = field.as_str() {
        return Some(text.to_owned());
    }
    let parts: Vec<_> = field
        .as_array()?
        .iter()
        .filter_map(|a| {
            (a["content_type"] == "text/html")
                .then(|| a["content"].as_str())
                .flatten()
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn extract_api(v: &Value, base: &Url, report_title: &str) -> Result<Extracted> {
    if restricted_json(v) {
        return Err(failure("restricted"));
    }
    let title = optional(v["headline"].as_str(), 2000)
        .or_else(|| optional(v["title"].as_str(), 2000))
        .ok_or_else(|| failure("missing_title"))?;
    if !title_matches(report_title, &title) {
        return Err(failure("article_mismatch"));
    }
    let body = json_body(v).ok_or_else(|| failure("incomplete"))?;
    let (blocks, pictures) = if body.contains('<') {
        let doc = Html::parse_fragment(&body);
        if restriction_text(&visible_text(doc.root_element()))
            || doc
                .select(&selector(
                    "[class*=paywall], [id*=paywall], [data-paywall], [class*=subscription-wall]",
                ))
                .next()
                .is_some()
        {
            return Err(failure("restricted"));
        }
        (
            extract_blocks(doc.root_element()),
            dom_pictures(doc.root_element(), base, v),
        )
    } else {
        let blocks = body
            .split('\n')
            .map(clean)
            .filter(|s| !s.is_empty())
            .map(|text| Block {
                kind: "paragraph".into(),
                text,
            })
            .collect();
        let mut pictures = Vec::new();
        structured_pictures(&v["image"], base, &mut pictures);
        (blocks, pictures)
    };
    if !quality(&blocks) {
        return Err(failure("incomplete"));
    }
    Ok(Extracted {
        title,
        author: value_name(&v["author"]),
        language: optional(v["inLanguage"].as_str(), 40),
        canonical: v["canonicalUrl"]
            .as_str()
            .and_then(|s| picture_url(base, s)),
        published: parse_date(v["datePublished"].as_str())
            .or_else(|| parse_date(v["first_published_at"].as_str())),
        modified: parse_date(v["dateModified"].as_str())
            .or_else(|| parse_date(v["public_updated_at"].as_str())),
        blocks,
        pictures,
    })
}
fn status_ok(fetched: &Fetched) -> Result<()> {
    match fetched.status.as_u16() {
        206 => Err(failure("incomplete")),
        200..=299 if fetched.headers.contains_key(reqwest::header::CONTENT_RANGE) => {
            Err(failure("incomplete"))
        }
        200..=299 => Ok(()),
        401 | 402 | 403 | 451 => Err(failure("restricted")),
        404 | 410 => Err(failure("unavailable")),
        429 => Err(failure("rate_limited")),
        _ => Err(failure("http_error")),
    }
}
fn api_url(policy: &Policy, original: &Url) -> Option<Url> {
    if let Some(template) = &policy.api_template {
        let encoded =
            url::form_urlencoded::byte_serialize(original.as_str().as_bytes()).collect::<String>();
        return Url::parse(
            &template
                .replace("{url}", &encoded)
                .replace("{path}", original.path()),
        )
        .ok();
    }
    if matches!(policy.id.as_str(), "uk-foreign-office" | "uk-sports-safety")
        && original.host_str() == Some("www.gov.uk")
    {
        let path: Vec<_> = original.path_segments()?.collect();
        if path.len() == 3
            && path[0] == "government"
            && matches!(path[1], "news" | "speeches")
            && !path[2].is_empty()
            && path[2]
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Url::parse(&format!(
                "https://www.gov.uk/api/content/{}",
                original.path().trim_start_matches('/')
            ))
            .ok();
        }
    }
    None
}
async fn fetch_extract(
    pool: &PgPool,
    policy: &Policy,
    original: &Url,
    title: &str,
) -> Result<(Extracted, Url, String, Value)> {
    if let Some(api) = api_url(policy, original) {
        validate_url(&api, &policy.article_hosts)?;
        let attempt: Result<(Extracted, Url, String, Value)> = async {
            let fetched = permitted_get(
                pool,
                &api,
                &policy.article_hosts,
                policy.rate_seconds,
                MAX_PAGE,
            )
            .await?;
            status_ok(&fetched)?;
            let content_type = fetched
                .headers
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();
            let extracted = if content_type.contains("text/html")
                || content_type.contains("application/xhtml+xml")
            {
                let html =
                    std::str::from_utf8(&fetched.bytes).map_err(|_| failure("invalid_encoding"))?;
                extract_html(html, original, title)?
            } else {
                let v: Value = serde_json::from_slice(&fetched.bytes)
                    .map_err(|_| failure("invalid_response"))?;
                extract_api(&v, original, title)?
            };
            if extracted
                .canonical
                .as_ref()
                .is_some_and(|c| !same_article(c, original))
            {
                return Err(failure("article_mismatch"));
            }
            let metadata = http_metadata(&fetched);
            Ok((extracted, fetched.url, "publisher_api".into(), metadata))
        }
        .await;
        match attempt {
            Ok(result) => return Ok(result),
            Err(error) => {
                let recoverable = error.downcast_ref::<RetrievalError>().is_some_and(|e| {
                    matches!(
                        e.0,
                        "unavailable"
                            | "http_error"
                            | "request_failed"
                            | "timeout"
                            | "response_failed"
                            | "invalid_response"
                            | "incomplete"
                            | "article_mismatch"
                            | "missing_title"
                    )
                });
                if !recoverable {
                    return Err(error);
                }
            }
        }
    }
    let fetched = permitted_get(
        pool,
        original,
        &policy.article_hosts,
        policy.rate_seconds,
        MAX_PAGE,
    )
    .await?;
    status_ok(&fetched)?;
    if let Some(content_type) = fetched
        .headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|s| s.to_str().ok())
    {
        if !content_type.to_ascii_lowercase().contains("html")
            && !content_type.to_ascii_lowercase().contains("xhtml")
        {
            return Err(failure("unsupported_content_type"));
        }
    }
    let html = std::str::from_utf8(&fetched.bytes).map_err(|_| failure("invalid_encoding"))?;
    let extracted = extract_html(html, &fetched.url, title)?;
    let metadata = http_metadata(&fetched);
    Ok((extracted, fetched.url, "static_html".into(), metadata))
}
fn http_metadata(fetched: &Fetched) -> Value {
    let field = |key: reqwest::header::HeaderName| {
        fetched
            .headers
            .get(key)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| optional(Some(v), 500))
    };
    json!({"status":fetched.status.as_u16(),"etag":field(reqwest::header::ETAG),
        "lastModified":field(reqwest::header::LAST_MODIFIED),"contentType":field(reqwest::header::CONTENT_TYPE)})
}

struct Report {
    id: String,
    url: String,
    source: String,
    publisher: String,
    title: String,
    summary: Option<String>,
    published: Option<DateTime<Utc>>,
}
fn report_hash(report: &Report) -> String {
    hash(
        json!([
            report.url,
            report.title,
            report.summary,
            report.published,
            report.source,
            report.publisher
        ])
        .to_string(),
    )
}
fn media_base() -> Result<String> {
    let value = std::env::var("RED_LETTER_MEDIA_BASE_URL")
        .unwrap_or_else(|_| "http://localhost:8080".into());
    let parsed = Url::parse(&value).context("Invalid media base URL")?;
    ensure!(
        matches!(parsed.scheme(), "http" | "https")
            && parsed.host_str().is_some()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.query().is_none()
            && parsed.fragment().is_none()
            && parsed.path() == "/",
        "Media base URL must be an HTTP origin"
    );
    Ok(parsed.as_str().trim_end_matches('/').to_owned())
}
fn media_url(asset: &str, candidate: &str) -> Result<String> {
    Ok(format!(
        "{}/v1/media/{asset}?candidate={candidate}",
        media_base()?
    ))
}
fn item_rights(
    registry: &Value,
    policy: &Policy,
    picture: &Picture,
) -> (bool, bool, Value, Option<String>) {
    let entry = registry
        .as_array()
        .and_then(|a| a.iter().find(|v| v["id"] == policy.id));
    let override_item = entry.and_then(|e| e["image_item_overrides"].get(picture.url.as_str()));
    let mut storage = policy.image_storage;
    let mut publication = policy.image_publication;
    if let Some(item) = override_item {
        // Item rules can narrow a source grant, and cannot expand it.
        storage &= item["storage_allowed"].as_bool().unwrap_or(true);
        publication &= item["publication_allowed"].as_bool().unwrap_or(true);
    }
    let rights_text = picture.rights.to_string().to_ascii_lowercase();
    if [
        "all rights reserved",
        "no reuse",
        "no reproduction",
        "not for publication",
    ]
    .iter()
    .any(|s| rights_text.contains(s))
    {
        publication = false;
    }
    let host_ok = validate_url(&picture.url, &policy.image_hosts).is_ok();
    storage &= host_ok;
    let requires_item_grant = picture
        .url
        .host_str()
        .is_some_and(|host| policy.image_item_grant_hosts.iter().any(|h| h == host));
    if policy.image_storage_requires_item_grant || requires_item_grant {
        storage &= override_item.is_some_and(|v| v["storage_allowed"] == true);
    }
    publication &= storage;
    if policy.image_requires_item_grant || requires_item_grant {
        publication &= override_item.is_some_and(|v| v["publication_allowed"] == true);
    }
    let credit = override_item
        .and_then(|v| optional(v["credit"].as_str(), 2000))
        .or_else(|| picture.credit.clone());
    (
        storage,
        publication,
        json!({"source":picture.rights,"override":override_item}),
        credit,
    )
}
fn apply_item_alt(registry: &Value, policy: &Policy, picture: &mut Picture) {
    let alt = registry
        .as_array()
        .and_then(|entries| entries.iter().find(|entry| entry["id"] == policy.id))
        .and_then(|entry| entry["image_item_overrides"].get(picture.url.as_str()))
        .and_then(|item| optional(item["alt"].as_str(), 500));
    if let Some(alt) = alt {
        picture.alt = Some(alt);
    }
}
fn reference_pictures(registry: &Value, policy: &Policy, article: &Url) -> Vec<Picture> {
    let Some(entry) = registry
        .as_array()
        .and_then(|entries| entries.iter().find(|e| e["id"] == policy.id))
    else {
        return Vec::new();
    };
    entry["reference_images"][article.as_str()]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| {
            let url = Url::parse(value.as_str()?).ok()?;
            let item = &entry["image_item_overrides"][url.as_str()];
            if item["storage_allowed"] != true
                || item["publication_allowed"] != true
                || validate_url(&url, &policy.image_hosts).is_err()
            {
                return None;
            }
            Some(Picture {
                url,
                caption: optional(item["caption"].as_str(), 1000),
                alt: optional(item["alt"].as_str(), 500),
                credit: optional(item["credit"].as_str(), 2000),
                rights: json!({"license":item["license"],"origin":item["source_page"]}),
                provenance: "licensed_reference".into(),
                width: None,
                height: None,
            })
        })
        .collect()
}
fn media_root() -> PathBuf {
    std::env::var_os("RED_LETTER_MEDIA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("./media"))
}
fn store_object(root: &PathBuf, key: &str, bytes: &[u8], checksum: &str) -> Result<()> {
    use std::io::Write;
    let path = root.join(key);
    let parent = path.parent().context("Missing media directory")?;
    std::fs::create_dir_all(parent)?;
    if path.exists() {
        ensure!(
            hash(std::fs::read(&path)?) == checksum,
            "Existing media checksum mismatch"
        );
        return Ok(());
    }
    let mut random = [0u8; 12];
    getrandom::fill(&mut random).map_err(|_| anyhow::anyhow!("Random source unavailable"))?;
    let tmp = parent.join(format!(".upload-{}", hash(random)));
    let result = (|| -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&tmp, &path)?;
        ensure!(
            hash(std::fs::read(&path)?) == checksum,
            "Media checksum mismatch"
        );
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}
async fn read_verified_media(
    key: String,
    checksum: String,
    size: i64,
    mime: String,
) -> Result<Vec<u8>> {
    ensure!(
        checksum.len() == 64
            && checksum
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && key == format!("sha256/{}/{}.jpg", &checksum[..2], checksum)
            && mime == "image/jpeg"
            && size > 0
            && size <= MAX_IMAGE as i64,
        "Invalid stored media"
    );
    let path = media_root().join(key);
    tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        ensure!(
            std::fs::metadata(&path)?.len() == size as u64,
            "Media size mismatch"
        );
        let bytes = std::fs::read(path)?;
        ensure!(
            hash(&bytes) == checksum && image::guess_format(&bytes).ok() == Some(ImageFormat::Jpeg),
            "Media checksum or format mismatch"
        );
        Ok(bytes)
    })
    .await?
}
fn write_image(
    bytes: Vec<u8>,
    declared: String,
    root: PathBuf,
) -> Result<(String, String, String, i32, i32, i64)> {
    let format = image::guess_format(&bytes).map_err(|_| failure("invalid_image"))?;
    let expected = match format {
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Png => "image/png",
        ImageFormat::WebP => "image/webp",
        _ => return Err(failure("unsupported_image")),
    };
    if declared
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        != expected
    {
        return Err(failure("invalid_image_type"));
    }
    let original_hash = hash(&bytes);
    let reader = ImageReader::with_format(Cursor::new(&bytes), format);
    let (width, height) = reader
        .into_dimensions()
        .map_err(|_| failure("invalid_image"))?;
    if width < 320
        || height < 180
        || width > 8000
        || height > 8000
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(failure("image_dimensions"));
    }
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8000);
    limits.max_image_height = Some(8000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|_| failure("invalid_image"))?;
    let decoded = if width > 1920 || height > 1920 {
        decoded.resize(1920, 1920, image::imageops::FilterType::Lanczos3)
    } else {
        decoded
    };
    let rgba = decoded.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let a = u16::from(pixel[3]);
        let channel = |v: u8| ((u16::from(v) * a + 255 * (255 - a) + 127) / 255) as u8;
        rgb.put_pixel(
            x,
            y,
            image::Rgb([channel(pixel[0]), channel(pixel[1]), channel(pixel[2])]),
        );
    }
    let mut output = Vec::new();
    JpegEncoder::new_with_quality(&mut output, 85)
        .encode_image(&rgb)
        .map_err(|_| failure("image_encoding"))?;
    let content_hash = hash(&output);
    let object_key = format!("sha256/{}/{}.jpg", &content_hash[..2], content_hash);
    ensure!(
        output.len() <= MAX_IMAGE,
        "Image variant exceeds byte limit"
    );
    store_object(
        &root,
        &format!("original/{}/{}", &original_hash[..2], original_hash),
        &bytes,
        &original_hash,
    )?;
    store_object(&root, &object_key, &output, &content_hash)?;
    Ok((
        original_hash,
        content_hash,
        object_key,
        w as i32,
        h as i32,
        output.len() as i64,
    ))
}
async fn download_image(pool: &PgPool, policy: &Policy, url: &Url) -> Result<(String, String)> {
    // Rights are tied to the exact item URL. Redirects cannot inherit that grant.
    let delay = check_robots(pool, url, &policy.image_hosts, policy.rate_seconds).await?;
    let fetched = safe_get_single(pool, url, &policy.image_hosts, delay, MAX_IMAGE).await?;
    if fetched.status.is_redirection() {
        return Err(failure("image_redirect"));
    }
    status_ok(&fetched)?;
    let content_type = fetched
        .headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| failure("invalid_image_type"))?
        .to_owned();
    let root = media_root();
    let (original_hash, content_hash, object_key, width, height, byte_size) =
        tokio::task::spawn_blocking(move || write_image(fetched.bytes, content_type, root))
            .await??;
    let id = stable_id("ma", &[&content_hash]);
    let actual: String = sqlx::query_scalar(
        "INSERT INTO media_assets(id,original_hash,content_hash,object_key,media_type,width,height,byte_size)
         VALUES ($1,$2,$3,$4,'image/jpeg',$5,$6,$7)
         ON CONFLICT(content_hash) DO UPDATE SET content_hash=EXCLUDED.content_hash RETURNING id"
    ).bind(id).bind(&original_hash).bind(content_hash).bind(object_key).bind(width).bind(height)
        .bind(byte_size).fetch_one(pool).await?;
    Ok((actual, original_hash))
}
struct PreparedPicture {
    picture: Picture,
    storage: bool,
    publication: bool,
    rights: Value,
    credit: Option<String>,
    asset: Option<String>,
    original_hash: Option<String>,
    outcome: String,
}
// The binary identity participates in the snapshot version. A changed image at the
// same URL therefore creates a new snapshot without mutating previously used evidence.
async fn prepare_pictures(
    pool: &PgPool,
    pictures: &[Picture],
    policy: &Policy,
    registry: &Value,
) -> Vec<PreparedPicture> {
    let mut prepared = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    for picture in pictures.iter().take(MAX_IMAGES) {
        let (storage, publication, rights, credit) = item_rights(registry, policy, picture);
        let mut picture = picture.clone();
        if storage && publication {
            apply_item_alt(registry, policy, &mut picture);
        }
        let (asset, original_hash, outcome) = if storage {
            if tokio::time::Instant::now() >= deadline {
                (None, None, "image_timeout".to_owned())
            } else {
                match tokio::time::timeout_at(deadline, download_image(pool, policy, &picture.url))
                    .await
                {
                    Ok(Ok((asset, original_hash))) => {
                        (Some(asset), Some(original_hash), "stored".to_owned())
                    }
                    Ok(Err(error)) => (
                        None,
                        None,
                        error
                            .downcast_ref::<RetrievalError>()
                            .map(|e| e.0)
                            .unwrap_or("image_storage_failed")
                            .to_owned(),
                    ),
                    Err(_) => (None, None, "image_timeout".to_owned()),
                }
            }
        } else {
            (None, None, "private".to_owned())
        };
        prepared.push(PreparedPicture {
            picture,
            storage,
            publication,
            rights,
            credit,
            asset,
            original_hash,
            outcome,
        });
    }
    prepared
}
async fn save_pictures(
    pool: &PgPool,
    snapshot: &str,
    canonical: &Url,
    pictures: &[PreparedPicture],
) -> Result<()> {
    for (position, prepared) in pictures.iter().enumerate() {
        let picture = &prepared.picture;
        let id = stable_id(
            "im",
            &[snapshot, picture.url.as_str(), &position.to_string()],
        );
        sqlx::query(
            "INSERT INTO source_snapshot_images(id,snapshot_id,position,original_url,source_url,caption,alt,credit,
               rights,provenance,declared_width,declared_height,storage_allowed,publication_allowed,
               asset_id,original_hash,outcome)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)
             ON CONFLICT(id) DO NOTHING"
        ).bind(&id).bind(snapshot).bind(position as i32).bind(picture.url.as_str()).bind(canonical.as_str())
            .bind(&picture.caption).bind(&picture.alt).bind(&prepared.credit).bind(&prepared.rights)
            .bind(&picture.provenance).bind(picture.width).bind(picture.height)
            .bind(prepared.storage).bind(prepared.publication).bind(&prepared.asset)
            .bind(&prepared.original_hash).bind(&prepared.outcome).execute(pool).await?;
    }
    Ok(())
}

fn usable_alt(alt: Option<String>, caption: Option<String>) -> Option<String> {
    [alt, caption]
        .into_iter()
        .flatten()
        .find(|s| !s.trim().is_empty() && s.chars().count() <= 500)
}
async fn snapshot_pack(pool: &PgPool, id: &str, policy: &Policy) -> Result<Value> {
    let row = sqlx::query(
        "SELECT id,report_id,source_id,publisher,canonical_url,title,published_at,modified_at,fetched_at,
                blocks,body_model_allowed,article_evidence_allowed,retrieval_method FROM source_snapshots WHERE id=$1"
    ).bind(id).fetch_one(pool).await?;
    let rows = sqlx::query(
        "SELECT i.id,i.asset_id,i.caption,i.alt,i.credit,i.original_url,i.storage_allowed,i.publication_allowed,
                a.revoked_at,a.object_key,a.content_hash,a.byte_size,a.media_type
         FROM source_snapshot_images i LEFT JOIN media_assets a ON a.id=i.asset_id
         WHERE i.snapshot_id=$1 ORDER BY i.position"
    ).bind(id).fetch_all(pool).await?;
    let mut images = Vec::new();
    for image in rows {
        let candidate: String = image.try_get("id")?;
        let asset: Option<String> = image.try_get("asset_id")?;
        let storage: bool = image.try_get("storage_allowed")?;
        let publication: bool = image.try_get("publication_allowed")?;
        let original: String = image.try_get("original_url")?;
        let revoked: Option<DateTime<Utc>> = image.try_get("revoked_at")?;
        let alt: Option<String> = image.try_get("alt")?;
        let caption: Option<String> = image.try_get("caption")?;
        let mut eligible = storage
            && publication
            && row.try_get::<bool, _>("body_model_allowed")?
            && row.try_get::<bool, _>("article_evidence_allowed")?
            && (policy.brief || (policy.body_model && policy.article_evidence))
            && policy.image_storage
            && policy.image_publication
            && revoked.is_none()
            && asset.is_some()
            && usable_alt(alt.clone(), caption.clone()).is_some()
            && Url::parse(&original)
                .ok()
                .is_some_and(|u| validate_url(&u, &policy.image_hosts).is_ok());
        if eligible {
            let key: Option<String> = image.try_get("object_key")?;
            let checksum: Option<String> = image.try_get("content_hash")?;
            let size: Option<i64> = image.try_get("byte_size")?;
            let mime: Option<String> = image.try_get("media_type")?;
            eligible = match (key, checksum, size, mime) {
                (Some(k), Some(c), Some(n), Some(m)) => {
                    read_verified_media(k, c, n, m).await.is_ok()
                }
                _ => false,
            };
        }
        let public_url = if eligible {
            Some(media_url(asset.as_ref().unwrap(), &candidate)?)
        } else {
            None
        };
        images.push(json!({"id":candidate,"assetId":asset,"caption":image.try_get::<Option<String>,_>("caption")?,
            "alt":image.try_get::<Option<String>,_>("alt")?,"credit":image.try_get::<Option<String>,_>("credit")?,
            "publicUrl":public_url,"eligible":eligible}));
    }
    let allowed: bool = row.try_get::<bool, _>("body_model_allowed")?
        && row.try_get::<bool, _>("article_evidence_allowed")?
        && (policy.brief || (policy.body_model && policy.article_evidence));
    Ok(
        json!({"snapshotId":row.try_get::<String,_>("id")?,"reportId":row.try_get::<String,_>("report_id")?,
        "sourceId":row.try_get::<String,_>("source_id")?,"publisher":row.try_get::<String,_>("publisher")?,
        "url":row.try_get::<String,_>("canonical_url")?,"title":row.try_get::<String,_>("title")?,
        "publishedAt":row.try_get::<Option<DateTime<Utc>>,_>("published_at")?,
        "modifiedAt":row.try_get::<Option<DateTime<Utc>>,_>("modified_at")?,
        "fetchedAt":row.try_get::<DateTime<Utc>,_>("fetched_at")?,"blocks":row.try_get::<Value,_>("blocks")?,
        "images":images,"evidenceMode":row.try_get::<String,_>("retrieval_method")?,"eligibleForArticle":allowed}),
    )
}
async fn observe(
    pool: &PgPool,
    report: &str,
    snapshot: Option<&str>,
    code: &str,
    method: Option<&str>,
    detail: Value,
) -> Result<()> {
    sqlx::query("INSERT INTO source_retrieval_observations(report_id,snapshot_id,outcome,method,detail) VALUES ($1,$2,$3,$4,$5)")
        .bind(report).bind(snapshot).bind(code).bind(method).bind(detail).execute(pool).await?;
    Ok(())
}

async fn retrieve_inner(pool: &PgPool, report_id: &str, fresh: bool) -> Result<Value> {
    let row = sqlx::query("SELECT id,url,source_id,publisher,headline,summary,source_published_at FROM feed_reports WHERE id=$1")
        .bind(report_id).fetch_optional(pool).await?.ok_or_else(|| failure("unknown_report"))?;
    let report = Report {
        id: row.try_get("id")?,
        url: row.try_get("url")?,
        source: row.try_get("source_id")?,
        publisher: row.try_get("publisher")?,
        title: row.try_get("headline")?,
        summary: row.try_get("summary")?,
        published: row.try_get("source_published_at")?,
    };
    let registry = registry()?;
    let policy = policy_from(&registry, &report.source)?;
    if !policy.brief && (!policy.body_retrieval || !policy.body_model) {
        return Err(failure("policy_denied"));
    }
    let original = Url::parse(&report.url).map_err(|_| failure("unsafe_url"))?;
    validate_url(&original, &policy.article_hosts)?;
    let extractor = if publisher_body(original.host_str()).is_some() {
        SCOPED_VERSION
    } else {
        EXTRACT_VERSION
    };
    let report_hash = report_hash(&report);
    if !fresh && policy.max_age_seconds > 0 {
        // Inspect the newest version first. Never fall back to an older success
        // after a newer incomplete version or failed retrieval observation.
        let existing: Option<String> = sqlx::query_scalar(
            "WITH latest AS (
                SELECT * FROM source_snapshots WHERE report_id=$1
                ORDER BY last_verified_at DESC, fetched_at DESC, id DESC LIMIT 1
             )
             SELECT id FROM latest WHERE report_metadata_hash=$2 AND policy_version=$3
              AND extraction_version=$5 AND body_model_allowed AND completeness='complete' AND images_discovered
              AND (last_verified_at > now() - interval '60 seconds' OR NOT EXISTS (
                  SELECT 1 FROM source_snapshot_images i WHERE i.snapshot_id=latest.id
                  AND i.outcome NOT IN ('stored','private')))
              AND NOT EXISTS (
                  SELECT 1 FROM source_retrieval_observations o WHERE o.report_id=$1
                  AND o.observed_at > latest.last_verified_at AND o.outcome NOT IN ('cache_hit','fetched'))
              AND last_verified_at > now() - $4 * interval '1 second'"
        ).bind(&report.id).bind(&report_hash).bind(&policy.version).bind(policy.max_age_seconds as f64)
            .bind(extractor).fetch_optional(pool).await?;
        if let Some(id) = existing {
            observe(pool, &report.id, Some(&id), "cache_hit", None, json!({})).await?;
            return snapshot_pack(pool, &id, &policy).await;
        }
    }
    let page = if policy.brief {
        None
    } else {
        Some(
            tokio::time::timeout(
                Duration::from_secs(120),
                fetch_extract(pool, &policy, &original, &report.title),
            )
            .await
            .map_err(|_| failure("timeout"))
            .and_then(|result| result),
        )
    };
    // A public feed can corroborate a report when the article is unavailable.
    // Its evidence remains a separate, accurately labelled snapshot.
    let (mut extracted, fetched_url, method, http) = match page {
        Some(Ok(page)) => page,
        Some(Err(error))
            if !policy.brief_fallback
                || !sufficient_dispatch(&report.title, report.summary.as_deref())
                || error.downcast_ref::<RetrievalError>().is_none_or(|e| {
                    matches!(
                        e.0,
                        "article_mismatch"
                            | "unsafe_url"
                            | "unsafe_address"
                            | "unapproved_host"
                            | "invalid_redirect"
                            | "policy_denied"
                    )
                }) =>
        {
            return Err(error);
        }
        fallback => {
            let unavailable = fallback
                .and_then(|result| result.err())
                .and_then(|error| error.downcast_ref::<RetrievalError>().map(|e| e.0));
            let summary = report.summary.as_deref().unwrap_or("").trim();
            ensure!(
                sufficient_dispatch(&report.title, Some(summary)),
                "Insufficient publisher dispatch"
            );
            let extracted = Extracted {
                title: report.title.clone(),
                author: None,
                language: None,
                canonical: None,
                published: report.published,
                modified: None,
                pictures: reference_pictures(&registry, &policy, &original),
                blocks: vec![
                    Block {
                        kind: "feed_headline".into(),
                        text: report.title.clone(),
                    },
                    Block {
                        kind: "feed_summary".into(),
                        text: summary.to_owned(),
                    },
                ],
            };
            (
                extracted,
                original.clone(),
                "publisher_feed".to_owned(),
                json!({"scope":"publisher_feed","pageUnavailable":unavailable}),
            )
        }
    };
    let canonical = extracted.canonical.clone().unwrap_or_else(|| {
        if method == "publisher_api" {
            original.clone()
        } else {
            fetched_url.clone()
        }
    });
    validate_url(&canonical, &policy.article_hosts)?;
    if method != "publisher_feed" {
        for picture in reference_pictures(&registry, &policy, &canonical) {
            if extracted.pictures.len() < MAX_IMAGES
                && !extracted.pictures.iter().any(|p| p.url == picture.url)
            {
                extracted.pictures.push(picture);
            }
        }
    }
    let blocks: Vec<Value> = extracted
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| json!({"id":format!("b{:04}", i+1),"kind":b.kind,"text":b.text}))
        .collect();
    let body_hash = hash(
        extracted
            .blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let prepared = prepare_pictures(pool, &extracted.pictures, &policy, &registry).await;
    let pictures: Vec<Value> = prepared
        .iter()
        .map(|p| {
            json!({
                "url":p.picture.url.as_str(),"caption":p.picture.caption,"alt":p.picture.alt,
                "credit":p.credit,"rights":p.rights,"provenance":p.picture.provenance,
                "width":p.picture.width,"height":p.picture.height,"asset":p.asset,
                "originalHash":p.original_hash,"outcome":p.outcome
            })
        })
        .collect();
    let version_hash = hash(json!({"bodyHash":body_hash,"canonical":canonical.as_str(),"title":extracted.title,
        "author":extracted.author,"language":extracted.language,"published":extracted.published,
        "modified":extracted.modified,"pictures":pictures,"policy":policy.version,"report":report_hash,
        "extractor":extractor}).to_string());
    let id = stable_id("ss", &[&report.id, &version_hash]);
    sqlx::query(
        "INSERT INTO source_snapshots(id,report_id,source_id,publisher,requested_url,canonical_url,fetched_url,title,
          author,language,published_at,modified_at,retrieval_method,extraction_version,http_metadata,blocks,body_hash,
          version_hash,report_metadata_hash,policy_version,body_model_allowed,article_evidence_allowed,completeness,images_discovered,text_authorization_version)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,'complete',false,$23)
         ON CONFLICT(report_id,version_hash) DO UPDATE SET last_verified_at=now()"
    ).bind(&id).bind(&report.id).bind(&report.source).bind(&report.publisher).bind(original.as_str())
        .bind(canonical.as_str()).bind(fetched_url.as_str()).bind(&extracted.title).bind(&extracted.author)
        .bind(&extracted.language).bind(extracted.published.or(report.published)).bind(extracted.modified)
        .bind(&method).bind(extractor).bind(http).bind(json!(blocks)).bind(&body_hash)
        .bind(&version_hash).bind(&report_hash).bind(&policy.version).bind(policy.body_model || policy.brief)
        .bind(policy.article_evidence || policy.brief).bind(&policy.text_version).execute(pool).await?;
    save_pictures(pool, &id, &canonical, &prepared).await?;
    sqlx::query("UPDATE source_snapshots SET images_discovered=true WHERE id=$1")
        .bind(&id)
        .execute(pool)
        .await?;
    observe(
        pool,
        &report.id,
        Some(&id),
        "fetched",
        Some(&method),
        json!({}),
    )
    .await?;
    snapshot_pack(pool, &id, &policy).await
}

/// Load the exact frozen source version without making any network requests.
pub async fn load_snapshot(pool: &PgPool, snapshot_id: &str) -> Result<Value> {
    let row = sqlx::query(
        "SELECT source_id,canonical_url,policy_version,text_authorization_version,body_model_allowed,images_discovered
        FROM source_snapshots WHERE id=$1 AND completeness='complete' AND extraction_version IN ($2,$3,$4) AND images_discovered",
    )
    .bind(snapshot_id).bind(EXTRACT_VERSION).bind(SCOPED_VERSION).bind(PREVIOUS_SCOPED_VERSION)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| failure("unknown_snapshot"))?;
    let policy = policy_from(&registry()?, &row.try_get::<String, _>("source_id")?)?;
    let canonical: String = row.try_get("canonical_url")?;
    let version: String = row.try_get("policy_version")?;
    let text_version: Option<String> = row.try_get("text_authorization_version")?;
    if (!policy.brief && (!policy.body_retrieval || !policy.body_model))
        || !row.try_get::<bool, _>("body_model_allowed")?
        || !row.try_get::<bool, _>("images_discovered")?
        || !text_authorized(text_version.as_deref(), &version, &policy)
        || !Url::parse(&canonical)
            .ok()
            .is_some_and(|u| validate_url(&u, &policy.article_hosts).is_ok())
    {
        return Err(failure("policy_denied"));
    }
    snapshot_pack(pool, snapshot_id, &policy).await
}

/// Avoid spending the editor's whole window on discovery-only feeds. Final
/// eligibility still checks the exact URL and current policy before commission.
pub fn evidence_sources() -> Result<Vec<String>> {
    let entries = registry()?;
    let mut ids = Vec::new();
    for source in entries.as_array().context("Expected a source list")? {
        let id = source["id"].as_str().context("Missing source ID")?;
        let policy = policy_from(&entries, id)?;
        if (policy.brief || (policy.body_retrieval && policy.body_model && policy.article_evidence))
            && !policy.article_hosts.is_empty()
        {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

/// The editor may use an explicitly designated, currently eligible primary source.
pub fn primary_source(source_id: &str) -> bool {
    let Ok(registry) = registry() else {
        return false;
    };
    let Some(entry) = registry
        .as_array()
        .and_then(|a| a.iter().find(|v| v["id"] == source_id))
    else {
        return false;
    };
    entry["primary_source"] == true
        && policy_from(&registry, source_id).is_ok_and(|p| {
            p.body_retrieval && p.body_model && p.article_evidence && !p.article_hosts.is_empty()
        })
}

pub fn has_reference_image(source: &str, article: &str) -> bool {
    registry().ok().is_some_and(|registry| {
        registry.as_array().is_some_and(|entries| {
            entries
                .iter()
                .find(|entry| entry["id"] == source)
                .is_some_and(|entry| {
                    entry["reference_images"][article]
                        .as_array()
                        .is_some_and(|images| !images.is_empty())
                })
        })
    })
}

fn sufficient_dispatch(headline: &str, summary: Option<&str>) -> bool {
    summary.is_some_and(|s| {
        s.split_whitespace().count() >= 9 && !s.trim().eq_ignore_ascii_case(headline.trim())
    })
}

pub fn report_evidence_allowed(
    source_id: &str,
    url: &str,
    headline: &str,
    summary: Option<&str>,
) -> bool {
    let Ok(entries) = registry() else {
        return false;
    };
    let Ok(policy) = policy_from(&entries, source_id) else {
        return false;
    };
    (policy.brief || (policy.body_retrieval && policy.body_model && policy.article_evidence))
        && Url::parse(url).is_ok_and(|u| validate_url(&u, &policy.article_hosts).is_ok())
        && (!policy.brief || sufficient_dispatch(headline, summary))
}

/// Check whether a discovered report can supply publishable evidence, without fetching its body.
pub fn source_eligible(source_id: &str, url: &str) -> bool {
    let Ok(registry) = registry() else {
        return false;
    };
    let Ok(policy) = policy_from(&registry, source_id) else {
        return false;
    };
    (policy.brief || (policy.body_retrieval && policy.body_model && policy.article_evidence))
        && Url::parse(url)
            .ok()
            .is_some_and(|u| validate_url(&u, &policy.article_hosts).is_ok())
}

/// Retrieve only the assigned report. Failures have a downcastable RetrievalError code.
pub async fn retrieve(pool: &PgPool, report_id: &str) -> Result<Value> {
    retrieve_with_policy(pool, report_id, false).await
}

/// Revalidate the source over the network while enforcing the same access and rate policies.
pub async fn retrieve_fresh(pool: &PgPool, report_id: &str) -> Result<Value> {
    retrieve_with_policy(pool, report_id, true).await
}

async fn retrieve_with_policy(pool: &PgPool, report_id: &str, fresh: bool) -> Result<Value> {
    let _permit = CONCURRENCY
        .acquire()
        .await
        .context("Retrieval concurrency closed")?;
    let result = tokio::time::timeout(
        Duration::from_secs(180),
        retrieve_inner(pool, report_id, fresh),
    )
    .await
    .unwrap_or_else(|_| Err(failure("timeout")));
    if let Err(error) = &result {
        let code = error
            .downcast_ref::<RetrievalError>()
            .map(|e| e.0)
            .unwrap_or("internal_error");
        // Record failures only for known reports, without exposing fetched content or URLs.
        let _ = sqlx::query(
            "INSERT INTO source_retrieval_observations(report_id,outcome,detail)
             SELECT id,$2,'{}'::jsonb FROM feed_reports WHERE id=$1",
        )
        .bind(report_id)
        .bind(code)
        .execute(pool)
        .await;
    }
    result
}

async fn snapshot_allowed(
    db: &mut PgConnection,
    id: &str,
    registry: &Value,
    lock: bool,
) -> Result<bool> {
    let statement = if lock {
        "SELECT source_id,canonical_url,policy_version,text_authorization_version,body_model_allowed,article_evidence_allowed
         FROM source_snapshots WHERE id=$1 AND completeness='complete' AND images_discovered FOR SHARE"
    } else {
        "SELECT source_id,canonical_url,policy_version,text_authorization_version,body_model_allowed,article_evidence_allowed
         FROM source_snapshots WHERE id=$1 AND completeness='complete' AND images_discovered"
    };
    let Some(row) = sqlx::query(statement)
        .bind(id)
        .fetch_optional(&mut *db)
        .await?
    else {
        return Ok(false);
    };
    let source: String = row.try_get("source_id")?;
    let Ok(policy) = text_policy_from(registry, &source) else {
        return Ok(false);
    };
    let canonical: String = row.try_get("canonical_url")?;
    let version: String = row.try_get("policy_version")?;
    let text_version: Option<String> = row.try_get("text_authorization_version")?;
    let authorized = match text_version.as_deref() {
        Some(version) => version == policy.text_version,
        None => policy_from(registry, &source).is_ok_and(|legacy| legacy.version == version),
    };
    Ok(row.try_get::<bool, _>("body_model_allowed")?
        && row.try_get::<bool, _>("article_evidence_allowed")?
        && (policy.brief
            || (policy.body_retrieval && policy.body_model && policy.article_evidence))
        && authorized
        && Url::parse(&canonical)
            .ok()
            .is_some_and(|u| validate_url(&u, &policy.article_hosts).is_ok()))
}
pub async fn evidence_allowed(pool: &PgPool, snapshot_id: &str) -> Result<bool> {
    let mut db = pool.acquire().await?;
    let registry = live_registry(&mut db).await?;
    snapshot_allowed(&mut db, snapshot_id, &registry, false).await
}
fn current_image_rights(
    row: &sqlx::postgres::PgRow,
    registry: &Value,
    policy: &Policy,
) -> Result<bool> {
    let original: String = row.try_get("original_url")?;
    let Ok(url) = Url::parse(&original) else {
        return Ok(false);
    };
    let rights: Value = row.try_get("rights")?;
    let provenance: String = row.try_get("provenance")?;
    if provenance == "licensed_reference" {
        let canonical: String = row.try_get("canonical_url")?;
        let entry = registry
            .as_array()
            .and_then(|items| items.iter().find(|e| e["id"] == policy.id));
        let Some(entry) = entry else { return Ok(false) };
        let listed = entry["reference_images"][&canonical]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item == &original));
        let grant = &entry["image_item_overrides"][&original];
        if !listed
            || grant["storage_allowed"] != true
            || grant["publication_allowed"] != true
            || grant["license"] != rights["source"]["license"]
        {
            return Ok(false);
        }
    }
    let picture = Picture {
        url,
        caption: row.try_get("caption")?,
        alt: row.try_get("alt")?,
        credit: row.try_get("credit")?,
        rights: rights.get("source").cloned().unwrap_or(Value::Null),
        provenance: String::new(),
        width: None,
        height: None,
    };
    let (storage, publication, _, credit) = item_rights(registry, policy, &picture);
    Ok(storage && publication && credit == picture.credit)
}

/// Determine whether an explicit rights decision revokes published text.
/// An unrecognized legacy hash is held by the reader without turning an
/// uncertain migration into a permanent withdrawal.
pub(crate) async fn text_revoked(
    db: &mut PgConnection,
    snapshots: &[String],
    registry: &Value,
) -> Result<bool> {
    if snapshots.is_empty() {
        return Ok(true);
    }
    for snapshot in snapshots {
        let row = sqlx::query(
            "SELECT source_id,canonical_url,text_authorization_version,body_model_allowed,
             article_evidence_allowed FROM source_snapshots WHERE id=$1",
        )
        .bind(snapshot)
        .fetch_optional(&mut *db)
        .await?;
        let Some(row) = row else { return Ok(true) };
        let source: String = row.try_get("source_id")?;
        let exists = registry
            .as_array()
            .is_some_and(|items| items.iter().any(|e| e["id"] == source));
        if !exists {
            return Ok(true);
        }
        let policy = text_policy_from(registry, &source)?;
        let canonical: String = row.try_get("canonical_url")?;
        let version: Option<String> = row.try_get("text_authorization_version")?;
        if !row.try_get::<bool, _>("body_model_allowed")?
            || !row.try_get::<bool, _>("article_evidence_allowed")?
            || !(policy.brief
                || (policy.body_retrieval && policy.body_model && policy.article_evidence))
            || !Url::parse(&canonical)
                .is_ok_and(|url| validate_url(&url, &policy.article_hosts).is_ok())
            || version.as_ref().is_some_and(|v| v != &policy.text_version)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Check a published revision's text without requiring any model or network call.
pub(crate) async fn public_text_allowed(
    db: &mut PgConnection,
    snapshots: &[String],
    registry: &Value,
) -> Result<bool> {
    if snapshots.is_empty() {
        return Ok(false);
    }
    for snapshot in snapshots {
        if !snapshot_allowed(db, snapshot, registry, false).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Check the current grant for a single image. A rejected image does not
/// invalidate the article's independent text authorization.
pub(crate) async fn public_image_allowed(
    db: &mut PgConnection,
    snapshots: &[String],
    candidate: &str,
    registry: &Value,
) -> Result<bool> {
    let row = sqlx::query(
        "SELECT i.asset_id,i.alt,i.caption,i.credit,i.original_url,i.rights,i.provenance,i.storage_allowed,i.publication_allowed,
         s.source_id,s.policy_version,s.text_authorization_version,s.canonical_url,s.body_model_allowed,
         s.article_evidence_allowed,a.revoked_at FROM source_snapshot_images i
         JOIN source_snapshots s ON s.id=i.snapshot_id JOIN media_assets a ON a.id=i.asset_id
         WHERE i.id=$1 AND i.snapshot_id=ANY($2) AND s.images_discovered",
    ).bind(candidate).bind(snapshots).fetch_optional(&mut *db).await?;
    let Some(row) = row else { return Ok(false) };
    let source: String = row.try_get("source_id")?;
    let Ok(policy) = policy_from(registry, &source) else {
        return Ok(false);
    };
    let legacy: String = row.try_get("policy_version")?;
    let version: Option<String> = row.try_get("text_authorization_version")?;
    let canonical: String = row.try_get("canonical_url")?;
    Ok(row.try_get::<bool, _>("storage_allowed")?
        && row.try_get::<bool, _>("publication_allowed")?
        && row.try_get::<bool, _>("body_model_allowed")?
        && row.try_get::<bool, _>("article_evidence_allowed")?
        && row
            .try_get::<Option<DateTime<Utc>>, _>("revoked_at")?
            .is_none()
        && (policy.brief
            || (policy.body_retrieval && policy.body_model && policy.article_evidence))
        && text_authorized(version.as_deref(), &legacy, &policy)
        && Url::parse(&canonical)
            .is_ok_and(|url| validate_url(&url, &policy.article_hosts).is_ok())
        && current_image_rights(&row, registry, &policy)?)
}

async fn candidate_image(
    db: &mut PgConnection,
    snapshot_ids: &[String],
    candidate_id: &str,
    registry: &Value,
    lock: bool,
) -> Result<Option<Value>> {
    let query = if lock {
        "SELECT i.asset_id,i.alt,i.caption,i.credit,i.original_url,i.rights,i.provenance,i.storage_allowed,i.publication_allowed,
         s.source_id,s.policy_version,s.text_authorization_version,s.canonical_url,s.body_model_allowed,s.article_evidence_allowed,a.revoked_at,a.object_key,a.content_hash,a.byte_size,a.media_type FROM source_snapshot_images i
         JOIN source_snapshots s ON s.id=i.snapshot_id JOIN media_assets a ON a.id=i.asset_id
         WHERE i.id=$1 AND i.snapshot_id=ANY($2) AND s.images_discovered FOR SHARE OF i,s,a"
    } else {
        "SELECT i.asset_id,i.alt,i.caption,i.credit,i.original_url,i.rights,i.provenance,i.storage_allowed,i.publication_allowed,
         s.source_id,s.policy_version,s.text_authorization_version,s.canonical_url,s.body_model_allowed,s.article_evidence_allowed,a.revoked_at,a.object_key,a.content_hash,a.byte_size,a.media_type FROM source_snapshot_images i
         JOIN source_snapshots s ON s.id=i.snapshot_id JOIN media_assets a ON a.id=i.asset_id
         WHERE i.id=$1 AND i.snapshot_id=ANY($2) AND s.images_discovered"
    };
    let Some(row) = sqlx::query(query)
        .bind(candidate_id)
        .bind(snapshot_ids)
        .fetch_optional(&mut *db)
        .await?
    else {
        return Ok(None);
    };
    let source: String = row.try_get("source_id")?;
    let Ok(policy) = policy_from(registry, &source) else {
        return Ok(None);
    };
    let version: String = row.try_get("policy_version")?;
    let text_version: Option<String> = row.try_get("text_authorization_version")?;
    let original: String = row.try_get("original_url")?;
    let canonical: String = row.try_get("canonical_url")?;
    let allowed = Url::parse(&canonical)
        .ok()
        .is_some_and(|u| validate_url(&u, &policy.article_hosts).is_ok())
        && row.try_get::<bool, _>("storage_allowed")?
        && row.try_get::<bool, _>("publication_allowed")?
        && row.try_get::<bool, _>("body_model_allowed")?
        && row.try_get::<bool, _>("article_evidence_allowed")?
        && row
            .try_get::<Option<DateTime<Utc>>, _>("revoked_at")?
            .is_none()
        && (policy.brief
            || (policy.body_retrieval && policy.body_model && policy.article_evidence))
        && policy.image_storage
        && policy.image_publication
        && text_authorized(text_version.as_deref(), &version, &policy)
        && Url::parse(&original)
            .ok()
            .is_some_and(|u| validate_url(&u, &policy.image_hosts).is_ok())
        && current_image_rights(&row, registry, &policy)?;
    if !allowed {
        return Ok(None);
    }
    let alt: Option<String> = row.try_get("alt")?;
    let caption: Option<String> = row.try_get("caption")?;
    let Some(alt) = usable_alt(alt, caption.clone()) else {
        return Ok(None);
    };
    // Publication cannot reference an absent or damaged object.
    if read_verified_media(
        row.try_get("object_key")?,
        row.try_get("content_hash")?,
        row.try_get("byte_size")?,
        row.try_get("media_type")?,
    )
    .await
    .is_err()
    {
        return Ok(None);
    }
    let asset: String = row.try_get("asset_id")?;
    Ok(Some(
        json!({"url":media_url(&asset,candidate_id)?,"alt":alt,"caption":caption,
        "credit":row.try_get::<Option<String>,_>("credit")?}),
    ))
}
pub async fn image_for_article(
    pool: &PgPool,
    snapshot_ids: &[String],
    candidate_id: &str,
) -> Result<Option<Value>> {
    let mut db = pool.acquire().await?;
    let registry = live_registry(&mut db).await?;
    candidate_image(&mut db, snapshot_ids, candidate_id, &registry, false).await
}
/// Call inside the publication transaction. Row locks protect asset revocations until commit.
pub async fn publication_allowed(
    db: &mut PgConnection,
    snapshot_ids: &[String],
    image_candidate_ids: &[String],
    article: &Value,
) -> Result<bool> {
    if snapshot_ids.is_empty() {
        return Ok(false);
    }
    let registry = live_registry(db).await?;
    let mut seen = HashSet::new();
    for id in snapshot_ids {
        if !seen.insert(id) || !snapshot_allowed(db, id, &registry, true).await? {
            return Ok(false);
        }
    }
    let Some(citations) = article["sources"].as_array() else {
        return Ok(false);
    };
    if citations.is_empty() {
        return Ok(false);
    }
    let sources = sqlx::query(
        "SELECT id,report_id,publisher,canonical_url,requested_url FROM source_snapshots WHERE id=ANY($1)"
    ).bind(snapshot_ids).fetch_all(&mut *db).await?;
    for citation in citations {
        let Some(citation_id) = citation["id"].as_str() else {
            return Ok(false);
        };
        let Some(citation_url) = citation["url"].as_str() else {
            return Ok(false);
        };
        let Some(publisher) = citation["publisher"].as_str() else {
            return Ok(false);
        };
        let mut matched = false;
        for source in &sources {
            let id: String = source.try_get("id")?;
            let report: String = source.try_get("report_id")?;
            let name: String = source.try_get("publisher")?;
            let canonical: String = source.try_get("canonical_url")?;
            let requested: String = source.try_get("requested_url")?;
            if (citation_id == id || citation_id == report)
                && publisher == name
                && (citation_url == canonical || citation_url == requested)
            {
                matched = true;
                break;
            }
        }
        if !matched {
            return Ok(false);
        }
    }
    let mut actual: Vec<&Value> = Vec::new();
    if let Some(image) = article.get("image").filter(|v| !v.is_null()) {
        actual.push(image);
    }
    if let Some(inline) = article["inlineMedia"].as_array() {
        for item in inline {
            let Some(image) = item.get("image").filter(|v| !v.is_null()) else {
                return Ok(false);
            };
            actual.push(image);
        }
    }
    if actual.len() != image_candidate_ids.len() {
        return Ok(false);
    }
    let mut seen = HashSet::new();
    for candidate in image_candidate_ids {
        if !seen.insert(candidate) {
            return Ok(false);
        }
        let Some(expected) = candidate_image(db, snapshot_ids, candidate, &registry, true).await?
        else {
            return Ok(false);
        };
        let Some(index) = actual.iter().position(|value| {
            ["url", "alt", "caption", "credit"]
                .iter()
                .all(|key| value.get(key).unwrap_or(&Value::Null) == &expected[key])
        }) else {
            return Ok(false);
        };
        actual.remove(index);
    }
    Ok(actual.is_empty())
}

pub fn media_router(pool: PgPool) -> Router {
    Router::new()
        .route("/v1/media/{asset_id}", get(media))
        .with_state(pool)
}
async fn media(
    State(pool): State<PgPool>,
    AxumPath(asset): AxumPath<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let missing = || StatusCode::NOT_FOUND.into_response();
    let Some(candidate) = query.get("candidate") else {
        return missing();
    };
    if !valid_media_id(&asset, "ma") || !valid_media_id(candidate, "im") {
        return missing();
    }
    let Ok(url) = media_url(&asset, candidate) else {
        return missing();
    };
    let mut db = match pool.begin().await {
        Ok(db) => db,
        Err(_) => return missing(),
    };
    if sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *db)
        .await
        .is_err()
    {
        return missing();
    }
    let row = sqlx::query(
        "SELECT object_key,media_type,byte_size,content_hash
         FROM published_media_assets WHERE asset_id=$1 AND candidate_id=$2 AND public_url=$3",
    )
    .bind(&asset)
    .bind(candidate)
    .bind(&url)
    .fetch_optional(&mut *db)
    .await;
    let Ok(Some(row)) = row else { return missing() };
    let snapshot: Option<String> =
        match sqlx::query_scalar("SELECT snapshot_id FROM source_snapshot_images WHERE id=$1")
            .bind(candidate)
            .fetch_optional(&mut *db)
            .await
        {
            Ok(snapshot) => snapshot,
            Err(_) => return missing(),
        };
    let Some(snapshot) = snapshot else {
        return missing();
    };
    let registry = match rights_registry(&mut db).await {
        Ok(registry) => registry,
        Err(_) => return missing(),
    };
    // A photograph cannot outlive the text authorization of every current
    // article that refers to it, even if its own image grant remains valid.
    let referring: Vec<Vec<String>> = match sqlx::query_scalar(
        "SELECT e.snapshot_ids FROM articles a
         JOIN article_revision_evidence e ON e.article_id=a.id AND e.revision=a.revision
         WHERE a.withdrawal IS NULL AND $1=ANY(e.image_candidate_ids)
           AND (a.content->'image'->>'url'=$2 OR EXISTS (
               SELECT 1 FROM jsonb_array_elements(COALESCE(a.content->'inlineMedia','[]'::jsonb)) item
               WHERE item->'image'->>'url'=$2))"
    ).bind(candidate).bind(&url).fetch_all(&mut *db).await {
        Ok(rows) => rows, Err(_) => return missing(),
    };
    let mut visible = false;
    for snapshots in referring {
        if public_text_allowed(&mut db, &snapshots, &registry)
            .await
            .unwrap_or(false)
        {
            visible = true;
            break;
        }
    }
    if !visible {
        return missing();
    }
    if !public_image_allowed(&mut db, &[snapshot], candidate, &registry)
        .await
        .unwrap_or(false)
    {
        return missing();
    }
    let result = (|| -> Result<(String, String, i64)> {
        let key: String = row.try_get("object_key")?;
        let checksum: String = row.try_get("content_hash")?;
        let size: i64 = row.try_get("byte_size")?;
        let mime: String = row.try_get("media_type")?;
        ensure!(
            checksum.len() == 64
                && checksum.bytes().all(|c| c.is_ascii_hexdigit())
                && key == format!("sha256/{}/{}.jpg", &checksum[..2], checksum)
                && mime == "image/jpeg"
                && size > 0
                && size <= MAX_IMAGE as i64,
            "Invalid stored media"
        );
        Ok((key, checksum, size))
    })();
    let Ok((key, checksum, size)) = result else {
        return missing();
    };
    drop(db);
    let Ok(bytes) = read_verified_media(key, checksum, size, "image/jpeg".into()).await else {
        return missing();
    };
    jpeg_response(bytes)
}

fn jpeg_response(bytes: Vec<u8>) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, "image/jpeg".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    (headers, Body::from(bytes)).into_response()
}

pub(crate) async fn preview_media(
    State(pool): State<PgPool>,
    AxumPath(asset): AxumPath<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let missing = || StatusCode::NOT_FOUND.into_response();
    let Some(candidate) = query.get("candidate") else {
        return missing();
    };
    if !valid_media_id(&asset, "ma") || !valid_media_id(candidate, "im") {
        return missing();
    }
    // Published and carried photographs retain the normal public checks.
    let public = media(
        State(pool.clone()),
        AxumPath(asset.clone()),
        Query(query.clone()),
    )
    .await;
    if public.status() != StatusCode::NOT_FOUND {
        return public;
    }
    let preview = match crate::publication::read_staged_preview(
        &pool,
        crate::publication::PreviewSelection::Image(candidate),
    )
    .await
    {
        Ok(Some(preview)) => preview,
        Ok(None) => return missing(),
        Err(error) => return error.into_response(),
    };
    let Ok(url) = media_url(&asset, candidate) else {
        return missing();
    };
    for entry in preview.entries {
        let result = image_for_article(&pool, &entry.snapshots, candidate).await;
        if !matches!(result, Ok(Some(ref image)) if image["url"].as_str() == Some(url.as_str())) {
            continue;
        }
        let row: Option<(String, String, i64, String)> = match sqlx::query_as(
            "SELECT object_key,content_hash,byte_size,media_type FROM media_assets
             WHERE id=$1 AND revoked_at IS NULL",
        )
        .bind(&asset)
        .fetch_optional(&pool)
        .await
        {
            Ok(row) => row,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if let Some((key, checksum, size, mime)) = row {
            if let Ok(bytes) = read_verified_media(key, checksum, size, mime).await {
                return jpeg_response(bytes);
            }
        }
    }
    missing()
}
fn valid_media_id(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix)
        .and_then(|s| s.strip_prefix('_'))
        .is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_authorization_ignores_operational_and_image_changes() {
        let mut registry = json!([{"id":"source", "article_hosts":["news.example.org"],
            "image_hosts":["img.example.org"],"body_retrieval_allowed":true,
            "body_model_allowed":true,"article_evidence_allowed":true,
            "image_storage_allowed":true,"image_publication_allowed":true,
            "policy_version":"grant-1","request_interval_seconds":2,"snapshot_max_age_seconds":1200}]);
        let before = text_policy_from(&registry, "source").unwrap();
        let legacy = policy_from(&registry, "source").unwrap().version;
        registry[0]["request_interval_seconds"] = json!(9);
        registry[0]["snapshot_max_age_seconds"] = json!(60);
        registry[0]["image_publication_allowed"] = json!(false);
        registry[0]["image_item_overrides"] =
            json!({"https://img.example.org/a.jpg":{"publication_allowed":false}});
        let after = text_policy_from(&registry, "source").unwrap();
        assert_eq!(before.text_version, after.text_version);
        assert_ne!(legacy, policy_from(&registry, "source").unwrap().version);
        assert!(text_authorized(Some(&before.text_version), "old", &after));
        registry[0]["policy_version"] = json!("grant-2");
        let revised = text_policy_from(&registry, "source").unwrap();
        assert!(!text_authorized(
            Some(&before.text_version),
            "old",
            &revised
        ));
        assert!(!text_authorized(None, "unknown-legacy-hash", &revised));
    }

    #[test]
    fn revoking_one_reference_image_keeps_other_grants_and_text_valid() {
        let mut registry = json!([{"id":"source", "article_hosts":["news.example.org"],
            "image_hosts":["img.example.org"],"body_retrieval_allowed":true,
            "body_model_allowed":true,"article_evidence_allowed":true,
            "image_storage_allowed":true,"image_publication_allowed":true,
            "image_storage_requires_item_grant":true,"image_publication_requires_item_grant":true,
            "reference_images":{"https://news.example.org/story":["https://img.example.org/a.jpg","https://img.example.org/b.jpg"]},
            "image_item_overrides":{
                "https://img.example.org/a.jpg":{"storage_allowed":true,"publication_allowed":true,"alt":"A","caption":"A","credit":"Agency","license":"Grant"},
                "https://img.example.org/b.jpg":{"storage_allowed":true,"publication_allowed":true,"alt":"B","caption":"B","credit":"Agency","license":"Grant"}}}]);
        let original = text_policy_from(&registry, "source").unwrap().text_version;
        registry[0]["image_item_overrides"]["https://img.example.org/a.jpg"]["publication_allowed"] =
            json!(false);
        let policy = policy_from(&registry, "source").unwrap();
        let pictures = reference_pictures(
            &registry,
            &policy,
            &Url::parse("https://news.example.org/story").unwrap(),
        );
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].url.as_str(), "https://img.example.org/b.jpg");
        assert_eq!(
            original,
            text_policy_from(&registry, "source").unwrap().text_version
        );
    }

    #[test]
    fn staging_registry_policies_and_reference_images_are_scoped() {
        let registry: Value =
            serde_json::from_str(include_str!("../config/feeds/staging.json")).unwrap();
        for entry in registry.as_array().unwrap() {
            let policy = policy_from(&registry, entry["id"].as_str().unwrap()).unwrap();
            if policy.brief {
                assert!(!policy.body_retrieval);
                assert!(!entry["primary_source"].as_bool().unwrap_or(false));
            }
        }
        let policy = policy_from(&registry, "hindu-india").unwrap();
        assert!(policy.brief);
        let entry = registry
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "hindu-india")
            .unwrap();
        let article = entry["reference_images"]
            .as_object()
            .unwrap()
            .keys()
            .next()
            .unwrap();
        let pictures = reference_pictures(&registry, &policy, &Url::parse(article).unwrap());
        assert_eq!(pictures.len(), 1);
        assert!(item_rights(&registry, &policy, &pictures[0]).1);
        assert!(
            reference_pictures(
                &registry,
                &policy,
                &Url::parse("https://www.thehindu.com/unrelated").unwrap()
            )
            .is_empty()
        );
        assert!(!sufficient_dispatch("Breaking news", Some("Breaking news")));
        assert!(sufficient_dispatch(
            "Train service opens",
            Some("A new service carrying passengers will begin running on Monday.")
        ));
    }

    #[test]
    fn robots_redirect_allows_only_allowlisted_https_canonical_host() {
        let hosts = vec!["pib.gov.in".into(), "www.pib.gov.in".into()];
        let base = Url::parse("https://pib.gov.in/robots.txt").unwrap();
        assert_eq!(
            canonical_robots_redirect(&base, "https://www.pib.gov.in/robots.txt", &hosts)
                .unwrap()
                .as_str(),
            "https://www.pib.gov.in/robots.txt"
        );
        for location in [
            "http://www.pib.gov.in/robots.txt",
            "https://other.gov.in/robots.txt",
            "https://www.pib.gov.in/robots.txt?x=1",
            "https://www.pib.gov.in/robots.txt#fragment",
            "https://user@www.pib.gov.in/robots.txt",
            "https://www.pib.gov.in/other",
            "/robots.txt",
        ] {
            assert!(
                canonical_robots_redirect(&base, location, &hosts).is_err(),
                "{location}"
            );
        }
        assert!(
            canonical_robots_redirect(&base, "https://www.pib.gov.in/robots.txt", &hosts[..1])
                .is_err()
        );
        let www = Url::parse("https://www.pib.gov.in/robots.txt").unwrap();
        assert!(canonical_robots_redirect(&www, base.as_str(), &hosts).is_err());
    }

    #[test]
    fn pib_release_extracts_only_identified_english_body() {
        let base = Url::parse(
            "https://www.pib.gov.in/PressReleaseIframePage.aspx?PRID=2356883&reg=48&lang=2",
        )
        .unwrap();
        let html = r#"<html><head><meta property="og:title" content="Advancing Poverty Reduction among Tribal Communities">
            <meta property="og:url" content="www.pib.gov.in/Pressreleaseshare.aspx?PRID=2356883"></head>
            <body><input id="hydpermid" value="2356883" type="hidden">
            <div class="innner-page-main-about-us-content-right-part">
            <div id="MinistryName">Ministry of Tribal Affairs</div>
            <div><h1 id="Titleh2">Advancing Poverty Reduction among Tribal Communities</h1></div>
            <div id="PrDateTime">30 DEC 2026</div>
            <p>Government programmes have improved access to education and health services in communities across the region. The ministry said the latest figures show progress in several measures of living standards over the period covered by its report.</p>
            <p>The report also describes efforts to improve access to basic infrastructure and employment. Officials said the figures draw on surveys conducted across rural and urban areas and cautioned that the results vary between regions.</p>
            <p>Further information is available in the published report.</p>
            <span id="ReleaseId">Release ID: 2356883</span>
            <div id="second_t">Share this on social media</div></div>
            <div id="PdfDiv">Duplicate PDF text</div></body></html>"#;
        let result = extract_html(
            html,
            &base,
            "Advancing Poverty Reduction among Tribal Communities",
        )
        .unwrap();
        assert_eq!(
            result.author.as_deref(),
            Some("Ministry of Tribal Affairs, Press Information Bureau")
        );
        assert_eq!(result.blocks.len(), 3);
        assert!(
            result
                .blocks
                .iter()
                .all(|b| !b.text.contains("Share this") && !b.text.contains("Duplicate PDF"))
        );
        let wrong =
            Url::parse("https://www.pib.gov.in/PressReleaseIframePage.aspx?PRID=123&lang=2")
                .unwrap();
        assert!(
            extract_html(
                html,
                &wrong,
                "Advancing Poverty Reduction among Tribal Communities"
            )
            .is_err()
        );
        let hindi =
            Url::parse("https://www.pib.gov.in/PressReleaseIframePage.aspx?PRID=2356883&lang=1")
                .unwrap();
        assert!(pib_release_id(&hindi).is_none());
    }

    #[test]
    fn split_story_needs_visible_siblings_and_matching_word_count() {
        let title = "Rail authority approves the northern railway route";
        let url = Url::parse("https://www.hindustantimes.com/news/rail").unwrap();
        let first = "Rail officials confirmed that construction of the route starts in May. ".repeat(6);
        let second = "Funding was approved by the board at the meeting on Friday. ".repeat(6);
        let expected = first.split_whitespace().count() + second.split_whitespace().count();
        let html = format!(r#"<h1>{title}</h1><script type="application/ld+json">{{"@type":"NewsArticle","headline":"{title}","wordCount":{expected}}}</script>
            <div class="articleDetail"><div class="taboola-readmore"><div class="listElements">
            <div class="artContent"><p>{first}</p></div><aside>Widget</aside>
            <div class="artContent"><p>{second}</p></div></div></div></div>"#);
        assert_eq!(extract_html(&html, &url, title).unwrap().blocks.len(), 2);
        for bad in [
            html.replace(&second, &first),
            html.replace("<aside>", "</div><div class='listElements'><aside>"),
            html.replace(&format!(":{expected}"), ":900"),
            html.replace(&format!(":{expected}"), ":12"),
            html.replace(&format!("<p>{second}"), &format!("<p hidden>{second}")),
        ] {
            assert!(extract_html(&bad, &url, title).is_err());
        }
    }

    #[test]
    fn publisher_body_excludes_widgets_and_still_requires_complete_public_text() {
        let headline = "Transport authority approves a new rail line";
        for (host, outer, middle, body) in [
            ("www.hindustantimes.com", "articleDetail", "listElements", "artContent"),
            ("www.livemint.com", "storyBox", "container", "storyContent"),
        ] {
            let url = Url::parse(&format!("https://{host}/transport")).unwrap();
            let prose = "The board approved the line on Friday. Engineers will inspect the crossings before the first service begins. ".repeat(6);
            let html = format!(r#"<h1>{headline}</h1><main><div class="{outer}"><div class="taboola-readmore"><div class="{middle}"><div class="{body}"><p>{prose}</p><div class="related-content"><p>Ad copy</p></div><p>{prose}</p></div></div></div></div><aside><p>Author biography</p></aside></main>"#);
            let result = extract_html(&html, &url, headline).unwrap();
            assert_eq!(result.blocks.len(), 2);
            assert!(result.blocks.iter().all(|b| b.text == prose.trim()));
            for invalid in [
                html.replace(&prose, "Short teaser"),
                html.replace(&prose, "Subscribe to continue reading"),
                html.replace("<main>", "<main hidden>"),
                html.replace("<main>", "<main data-paywall>"),
                html.replace("<main>", "<link rel='canonical' href='/other'><main>"),
            ] {
                assert!(extract_html(&invalid, &url, headline).is_err());
            }
        }
    }

    #[test]
    fn extracts_ordered_blocks_and_pairs_figures_with_their_own_captions() {
        let html = r#"
        <html lang="en"><head>
        <meta property="article:published_time" content="2026-12-01T12:00:00Z">
        <link rel="canonical" href="https://news.example.org/story">
        <script type="application/ld+json">{"@type":"NewsArticle","headline":"Harbor council opens new flood shelters","author":{"name":"Jane Doe"},"image":{"url":"https://img.example.org/first.jpg","creditText":"Photo Agency"}}</script>
        </head><body><nav><p>Site navigation</p></nav>
        <article><h1>Harbor council opens new flood shelters</h1>
        <p>The Harbor council opened three new shelters on Tuesday as river levels rose across the district.</p>
        <div class="advertisement"><p>Buy something at the store and support our local sponsors today.</p></div>
        <h2>Emergency response</h2>
        <p>Officials said the shelters will remain open overnight while emergency crews inspect the damaged roads and arrange transport for residents. The local authority also asked residents to avoid the river crossings until engineers can confirm that they are safe to use. Officials said updates would be issued throughout the evening as conditions changed.</p>
        <figure><img src="https://img.example.org/first.jpg" alt="Shelter entrance"><figcaption>Entrance to the shelter</figcaption></figure>
        <figure><img src="https://img.example.org/second.jpg" alt="Council workers"><figcaption>Workers prepare beds</figcaption></figure>
        <ul><li>Additional buses will run throughout the evening.</li></ul>
        <table><tr><td>North</td><td>40 beds</td></tr></table>
        </article></body></html>"#;
        let base = Url::parse("https://news.example.org/story").unwrap();
        let result = extract_html(html, &base, "Harbor council opens new flood shelters").unwrap();
        assert_eq!(result.author.as_deref(), Some("Jane Doe"));
        assert_eq!(
            result
                .blocks
                .iter()
                .map(|b| b.kind.as_str())
                .collect::<Vec<_>>(),
            vec!["paragraph", "heading", "paragraph", "list", "table_row"]
        );
        assert!(!result.blocks.iter().any(|b| b.text.contains("sponsors")));
        assert_eq!(result.pictures.len(), 2);
        assert_eq!(
            result.pictures[0].caption.as_deref(),
            Some("Entrance to the shelter")
        );
        assert_eq!(result.pictures[0].credit.as_deref(), Some("Photo Agency"));
        assert_eq!(
            result.pictures[1].caption.as_deref(),
            Some("Workers prepare beds")
        );
    }
    #[test]
    fn bbc_rss_tracking_preserves_article_identity() {
        let canonical = Url::parse("https://www.bbc.co.uk/news/articles/cw0kkx3gdgz4o").unwrap();
        let feed = Url::parse("https://www.bbc.co.uk/news/articles/cw0kkx3gdgz4o?at_medium=RSS&at_campaign=rss").unwrap();
        assert!(same_article(&canonical, &feed));
        let different = Url::parse("https://www.bbc.co.uk/news/articles/cw0kkx3gdgz4o?at_medium=RSS&at_campaign=rss&id=1").unwrap();
        assert!(!same_article(&canonical, &different));
        let non_bbc = Url::parse("https://example.org/story?at_medium=RSS&at_campaign=rss").unwrap();
        assert!(!same_article(&non_bbc, &Url::parse("https://example.org/story").unwrap()));
    }

    #[test]
    fn rejects_paywalls_mismatches_and_previews() {
        let base = Url::parse("https://news.example.org/story").unwrap();
        let paywall = r#"<script type="application/ld+json">{"@type":"NewsArticle","isAccessibleForFree":false}</script><article><h1>Harbor flood shelter opens</h1><p>Subscribe to continue reading</p></article>"#;
        assert_eq!(
            extract_html(paywall, &base, "Harbor flood shelter opens").unwrap_err_code(),
            "restricted"
        );
        let teaser = "<article><h1>Harbor flood shelter opens</h1><p>A short preview of this story.</p></article>";
        assert_eq!(
            extract_html(teaser, &base, "Harbor flood shelter opens").unwrap_err_code(),
            "incomplete"
        );
        assert_eq!(
            extract_html(teaser, &base, "Different news about space").unwrap_err_code(),
            "article_mismatch"
        );
    }
    #[test]
    fn structured_api_requires_full_body() {
        let base = Url::parse("https://news.example.org/story").unwrap();
        let content = json!({"title":"Harbor council opens shelters","details":{"body":[
            {"content_type":"text/html","content":"<p>The Harbor council opened three shelters on Tuesday for residents whose homes were damaged when the river flooded the district.</p><p>Officials said the shelters will remain open overnight while emergency crews inspect the damaged roads and arrange transport for residents. The local authority also asked residents to avoid the river crossings until engineers can confirm that they are safe to use. Officials said updates would be issued throughout the evening as conditions changed.</p>"}
        ]}});
        let result = extract_api(&content, &base, "Harbor council opens shelters").unwrap();
        assert_eq!(result.blocks.len(), 2);
        assert!(
            extract_api(
                &json!({"title":"Harbor council opens shelters","body":"Preview"}),
                &base,
                "Harbor council opens shelters"
            )
            .is_err()
        );
    }
    #[test]
    fn robots_obeys_specific_agents_longest_rules_and_delay() {
        let rules = robots_parse(
            "User-agent: *\nDisallow: /\nUser-agent: RedLetter\nDisallow: /private\nAllow: /private/news\nCrawl-delay: 3\n",
        );
        assert_eq!(rules.delay, 3);
        assert!(!robots_allows(
            &rules,
            &Url::parse("https://news.example.org/private/a").unwrap()
        ));
        assert!(robots_allows(
            &rules,
            &Url::parse("https://news.example.org/private/news").unwrap()
        ));
        assert!(robots_allows(
            &rules,
            &Url::parse("https://news.example.org/story").unwrap()
        ));
        assert!(robots_pattern("/news/*/archive$", "/news/a/archive"));
        assert!(!robots_pattern("/news/*/archive$", "/news/a/archive/extra"));
    }
    #[test]
    fn blocks_private_networks_and_unapproved_hosts() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.169.254",
            "192.168.1.1",
            "100.64.0.1",
            "192.0.2.2",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
        ] {
            assert!(!public_ip(address.parse().unwrap()), "{address}");
        }
        assert!(public_ip("8.8.8.8".parse().unwrap()));
        assert!(public_ip("2606:4700:4700::1111".parse().unwrap()));
        let hosts = vec!["news.example.org".to_owned()];
        for url in [
            "http://news.example.org/story",
            "https://news.example.org.evil.org/story",
            "https://user@news.example.org/story",
            "https://news.example.org:444/story",
            "https://127.0.0.1/story",
        ] {
            assert!(
                validate_url(&Url::parse(url).unwrap(), &hosts).is_err(),
                "{url}"
            );
        }
    }
    #[test]
    fn policy_is_conservative_and_item_rights_can_narrow_it() {
        let registry = json!([{"id":"source","article_hosts":["news.example.org"],"image_hosts":["img.example.org"],
            "body_retrieval_allowed":true,"body_model_allowed":true,"article_evidence_allowed":true,
            "image_storage_allowed":true,"image_publication_allowed":true,
            "image_item_overrides":{"https://img.example.org/a.jpg":{"publication_allowed":false}}}]);
        let policy = policy_from(&registry, "source").unwrap();
        let picture = Picture {
            url: Url::parse("https://img.example.org/a.jpg").unwrap(),
            caption: None,
            alt: None,
            credit: None,
            rights: json!({}),
            provenance: "figure".into(),
            width: None,
            height: None,
        };
        let (storage, publication, _, _) = item_rights(&registry, &policy, &picture);
        assert!(storage && !publication);
        let minimal = policy_from(&json!([{"id":"source"}]), "source").unwrap();
        assert!(!minimal.body_retrieval && !minimal.article_evidence && !minimal.image_publication);
    }
    #[test]
    fn nested_quotes_lists_and_repeated_paragraphs_are_preserved_in_order() {
        let doc = Html::parse_fragment(
            "<article><p>First.</p><blockquote><p>Quoted.</p></blockquote><ul><li>Before<p>Nested.</p>After</li></ul><p>First.</p></article>",
        );
        let root = doc.select(&selector("article")).next().unwrap();
        let blocks = extract_blocks(root);
        assert_eq!(
            blocks
                .iter()
                .map(|b| (b.kind.as_str(), b.text.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("paragraph", "First."),
                ("quote", "Quoted."),
                ("list", "Before"),
                ("list", "Nested."),
                ("list", "After"),
                ("paragraph", "First.")
            ]
        );
    }
    #[test]
    fn rejects_short_access_prompts_partial_and_unrelated_canonical() {
        let blocks = vec![
            Block {
                kind: "paragraph".into(),
                text: "A".repeat(220),
            },
            Block {
                kind: "paragraph".into(),
                text: "B".repeat(220),
            },
            Block {
                kind: "paragraph".into(),
                text: "Subscribe to continue reading".into(),
            },
        ];
        assert!(!quality(&blocks));
        let fetched = Fetched {
            url: Url::parse("https://news.example.org/story").unwrap(),
            bytes: Vec::new(),
            headers: RequestHeaders::new(),
            status: reqwest::StatusCode::PARTIAL_CONTENT,
        };
        assert!(status_ok(&fetched).is_err());
        let html = r#"<link rel="canonical" href="https://news.example.org/other"><article>
            <h1>Harbor council opens new flood shelters</h1>
            <p>The Harbor council opened three new shelters on Tuesday as river levels rose across the district. Residents were advised to use the designated bus routes to reach the shelters and to avoid flooded roads.</p>
            <p>Officials said the shelters will remain open overnight while emergency crews inspect the damaged roads and arrange transport for residents. The local authority also asked residents to avoid river crossings until engineers confirm that they are safe.</p></article>"#;
        assert_eq!(
            extract_html(
                html,
                &fetched.url,
                "Harbor council opens new flood shelters"
            )
            .unwrap_err_code(),
            "article_mismatch"
        );
        assert!(!title_matches(
            "Harbor council opens flood shelters",
            "Harbor council approves new tax plan"
        ));
    }
    #[test]
    fn ambiguous_figure_captions_do_not_leak_between_images() {
        let doc = Html::parse_fragment(
            "<article><figure><img src='/a.jpg' alt='A'><img src='/b.jpg' alt='B'><figcaption>Ambiguous</figcaption></figure></article>",
        );
        let root = doc.select(&selector("article")).next().unwrap();
        let pictures = dom_pictures(
            root,
            &Url::parse("https://news.example.org/story").unwrap(),
            &Value::Null,
        );
        assert_eq!(pictures.len(), 2);
        assert!(
            pictures
                .iter()
                .all(|p| p.caption.is_none() && p.credit.is_none())
        );
    }
    #[test]
    fn combines_all_html_api_body_parts() {
        let body = json_body(&json!({"details":{"body":[
            {"content_type":"text/html","content":"<p>First</p>"},
            {"content_type":"text/html","content":"<p>Second</p>"}]}}))
        .unwrap();
        assert!(body.contains("First") && body.contains("Second"));
    }
    #[test]
    fn promotes_only_matching_gov_uk_lead_renditions() {
        let doc = Html::parse_document(
            r#"<head>
            <meta property="og:image" content="https://www.gov.uk/assets/default.png">
            <meta property="og:image" content="https://assets.publishing.service.gov.uk/media/123456789012345678901234/s960_tree.jpg">
            <meta property="og:image" content="https://elsewhere.example/media/123456789012345678901234/s960_other.jpg">
            </head><main>
            <figure><img src="https://assets.publishing.service.gov.uk/media/abcdefabcdefabcdefabcdef/s300_tree.jpg"><figcaption>Tree planting</figcaption></figure>
            <figure><img src="https://assets.publishing.service.gov.uk/media/abcdefabcdefabcdefabcdef/s300_other.jpg"></figure>
            </main>"#,
        );
        let root = doc.select(&selector("main")).next().unwrap();
        let base = Url::parse("https://www.gov.uk/government/news/example").unwrap();
        let mut pictures = dom_pictures(root, &base, &Value::Null);
        promote_gov_uk_renditions(&doc, &base, &mut pictures);
        assert_eq!(
            pictures[0].url.as_str(),
            "https://assets.publishing.service.gov.uk/media/123456789012345678901234/s960_tree.jpg"
        );
        assert_eq!(pictures[0].caption.as_deref(), Some("Tree planting"));
        assert!(pictures[1].url.as_str().ends_with("/s300_other.jpg"));
        let foreign = Url::parse("https://news.example.org/story").unwrap();
        let mut pictures = dom_pictures(root, &foreign, &Value::Null);
        promote_gov_uk_renditions(&doc, &foreign, &mut pictures);
        assert!(pictures[0].url.as_str().ends_with("/s300_tree.jpg"));
    }
    #[test]
    fn item_grant_can_be_required_and_credit_override_is_explicit() {
        let registry = json!([{"id":"source","article_hosts":["news.example.org"],"image_hosts":["img.example.org"],
            "image_storage_allowed":true,"image_publication_allowed":true,
            "image_publication_requires_item_grant":true,
            "image_item_overrides":{"https://img.example.org/a.jpg":{"publication_allowed":true,"credit":"Agency","alt":"People planting a tree"}}}]);
        let policy = policy_from(&registry, "source").unwrap();
        let mut picture = Picture {
            url: Url::parse("https://img.example.org/a.jpg").unwrap(),
            caption: None,
            alt: None,
            credit: Some("Generic".into()),
            rights: json!({}),
            provenance: "figure".into(),
            width: None,
            height: None,
        };
        let (_, allowed, _, credit) = item_rights(&registry, &policy, &picture);
        assert!(allowed);
        assert_eq!(credit.as_deref(), Some("Agency"));
        apply_item_alt(&registry, &policy, &mut picture);
        assert_eq!(picture.alt.as_deref(), Some("People planting a tree"));
        picture.url = Url::parse("https://img.example.org/b.jpg").unwrap();
        assert!(!item_rights(&registry, &policy, &picture).1);
        picture.alt = None;
        apply_item_alt(&registry, &policy, &mut picture);
        assert!(picture.alt.is_none());
    }
    #[test]
    fn storage_item_grants_are_independent_of_publication_grants() {
        let mut registry = json!([{
            "id":"source","article_hosts":["news.example.org"],"image_hosts":["img.example.org"],
            "image_storage_allowed":true,"image_publication_allowed":true,
            "image_publication_requires_item_grant":true,
            "image_storage_requires_item_grant":true,
            "image_item_overrides":{
                "https://img.example.org/a.jpg":{"storage_allowed":true,"publication_allowed":true},
                "https://img.example.org/b.jpg":{"storage_allowed":false,"publication_allowed":true},
                "https://img.example.org/c.jpg":{"publication_allowed":true}
            }
        }]);
        let policy = policy_from(&registry, "source").unwrap();
        let mut picture = Picture {
            url: Url::parse("https://img.example.org/a.jpg").unwrap(),
            caption: None,
            alt: None,
            credit: None,
            rights: json!({}),
            provenance: "figure".into(),
            width: None,
            height: None,
        };
        let (storage, publication, _, _) = item_rights(&registry, &policy, &picture);
        assert!(storage && publication);
        for name in ["b", "c", "d"] {
            picture.url = Url::parse(&format!("https://img.example.org/{name}.jpg")).unwrap();
            let (storage, publication, _, _) = item_rights(&registry, &policy, &picture);
            assert!(!storage && !publication);
        }
        registry[0]
            .as_object_mut()
            .unwrap()
            .remove("image_storage_requires_item_grant");
        let previous_policy = policy_from(&registry, "source").unwrap();
        assert_ne!(policy.version, previous_policy.version);
        let (storage, publication, _, _) = item_rights(&registry, &previous_policy, &picture);
        assert!(storage && !publication);
        registry[0]["image_storage_requires_item_grant"] = json!("true");
        assert!(policy_from(&registry, "source").is_err());
    }
    #[test]
    fn rejects_malformed_item_permissions() {
        for invalid in [
            json!({"publication_allowed":"false"}),
            json!({"storage_allowed":null}),
            json!({"alt":"x".repeat(501)}),
            json!({"alt":false}),
            json!(true),
        ] {
            let registry = json!([{"id":"source","image_item_overrides":{"https://img.example.org/a.jpg":invalid}}]);
            assert!(policy_from(&registry, "source").is_err());
        }
    }
    #[test]
    fn alt_text_and_caption_match_selection_rules() {
        assert_eq!(
            usable_alt(Some(" ".into()), Some("Caption".into())).as_deref(),
            Some("Caption")
        );
        assert!(usable_alt(Some("x".repeat(501)), None).is_none());
        assert!(usable_alt(None, None).is_none());
    }
    #[test]
    fn extracts_direct_text_and_line_breaks_in_order() {
        let doc = Html::parse_fragment(
            "<article>Opening<div>First<br>Second</div><p>Third</p></article>",
        );
        let root = doc.select(&selector("article")).next().unwrap();
        assert_eq!(
            extract_blocks(root)
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>(),
            vec!["Opening", "First", "Second", "Third"]
        );
    }
    trait ErrorCode {
        fn unwrap_err_code(self) -> &'static str;
    }
    impl ErrorCode for Result<Extracted> {
        fn unwrap_err_code(self) -> &'static str {
            match self {
                Ok(_) => panic!("Expected retrieval failure"),
                Err(e) => e.downcast_ref::<RetrievalError>().unwrap().0,
            }
        }
    }
}
