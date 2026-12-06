//! Source-body evidence from the documented public GOV.UK Content API.

use anyhow::{Result, ensure};
use quick_xml::{Reader, events::Event};
use reqwest::{Client, StatusCode, header::ACCEPT};
use serde_json::Value;
use std::time::Duration;
use url::Url;

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_TEXT_CHARS: usize = 6_000;

fn endpoint(source_id: &str, article_url: &str) -> Option<Url> {
    if !matches!(source_id, "uk-foreign-office" | "uk-sports-safety") {
        return None;
    }
    let article = Url::parse(article_url).ok()?;
    if article.scheme() != "https"
        || article.host_str() != Some("www.gov.uk")
        || article.port().is_some()
        || !article.username().is_empty()
        || article.password().is_some()
    {
        return None;
    }
    let mut segments = article.path_segments()?;
    if segments.next()? != "government" {
        return None;
    }
    let kind = segments.next()?;
    if !matches!(kind, "news" | "speeches") {
        return None;
    }
    let slug = segments.next()?;
    if segments.next().is_some()
        || slug.is_empty()
        || slug.len() > 220
        || !slug
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return None;
    }
    Url::parse(&format!(
        "https://www.gov.uk/api/content/government/{kind}/{slug}"
    ))
    .ok()
}

/// The worker must supply a client with redirect following disabled.
pub async fn fetch(client: &Client, source_id: &str, article_url: &str) -> Result<Option<String>> {
    let Some(url) = endpoint(source_id, article_url) else {
        return Ok(None);
    };
    let mut response = client
        .get(url.clone())
        .header(ACCEPT, "application/json")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    ensure!(response.url() == &url, "GOV.UK body response redirected");
    if response.status().is_redirection()
        || matches!(response.status(), StatusCode::NOT_FOUND | StatusCode::GONE)
    {
        return Ok(None);
    }
    ensure!(
        response.status().is_success(),
        "GOV.UK body response failed ({})",
        response.status()
    );
    ensure!(
        response
            .content_length()
            .is_none_or(|length| length <= MAX_RESPONSE_BYTES as u64),
        "GOV.UK body response exceeds byte limit"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)?
    {
        ensure!(
            chunk.len() <= MAX_RESPONSE_BYTES.saturating_sub(bytes.len()),
            "GOV.UK body response exceeds byte limit"
        );
        bytes.extend_from_slice(&chunk);
    }
    let content: Value = serde_json::from_slice(&bytes)?;
    Ok(body_html(&content).and_then(plain_text))
}

fn body_html(content: &Value) -> Option<&str> {
    let body = content.pointer("/details/body")?;
    body.as_str().or_else(|| {
        body.as_array()?.iter().find_map(|variant| {
            if variant.get("content_type")?.as_str()? != "text/html" {
                return None;
            }
            variant.get("content")?.as_str()
        })
    })
}

fn hidden_tag(name: &[u8]) -> bool {
    [
        b"script".as_slice(),
        b"style",
        b"noscript",
        b"template",
        b"iframe",
        b"object",
        b"svg",
        b"math",
    ]
    .iter()
    .any(|tag| name.eq_ignore_ascii_case(tag))
}

fn append_entity(text: &mut String, name: &str) {
    if let Some(literal) = quick_xml::escape::resolve_xml_entity(name) {
        text.push_str(literal);
    } else if let Some(numeric) = name.strip_prefix('#') {
        let value = if let Some(hex) = numeric
            .strip_prefix('x')
            .or_else(|| numeric.strip_prefix('X'))
        {
            u32::from_str_radix(hex, 16)
        } else {
            numeric.parse::<u32>()
        };
        if let Some(ch) = value.ok().and_then(char::from_u32) {
            text.push(ch);
        }
    } else {
        text.push(match name {
            "nbsp" => ' ',
            "ndash" => '–',
            "mdash" => '—',
            "lsquo" => '‘',
            "rsquo" => '’',
            "ldquo" => '“',
            "rdquo" => '”',
            "hellip" => '…',
            "pound" => '£',
            _ => ' ',
        });
    }
}

// shortcut: GOV.UK's rendered body is handled as XML events, so broken HTML falls
// back to RSS evidence. Use a full HTML parser if more publishers need body retrieval.
fn plain_text(html: &str) -> Option<String> {
    let mut reader = Reader::from_str(html);
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_unmatched_ends = true;
    let mut hidden = None::<(Vec<u8>, usize)>;
    let mut plain = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Eof => break,
            Event::Start(tag) => {
                let name = tag.name();
                if let Some((region, depth)) = &mut hidden {
                    if name.as_ref().eq_ignore_ascii_case(region) {
                        *depth += 1;
                    }
                } else if hidden_tag(name.as_ref()) {
                    hidden = Some((name.as_ref().to_vec(), 1));
                } else {
                    plain.push(' ');
                }
            }
            Event::End(tag) => {
                if let Some((region, depth)) = &mut hidden {
                    if tag.name().as_ref().eq_ignore_ascii_case(region) {
                        *depth -= 1;
                        if *depth == 0 {
                            hidden = None;
                        }
                    }
                }
                if hidden.is_none() {
                    plain.push(' ');
                }
            }
            Event::Empty(_) if hidden.is_none() => plain.push(' '),
            Event::Text(text) if hidden.is_none() => plain.push_str(&text.decode().ok()?),
            Event::CData(text) if hidden.is_none() => plain.push_str(&text.decode().ok()?),
            Event::GeneralRef(reference) if hidden.is_none() => {
                append_entity(&mut plain, &reference.decode().ok()?);
            }
            _ => {}
        }
    }
    let cleaned: String = plain
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '<' | '>') {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut cutoff = cleaned
        .char_indices()
        .nth(MAX_TEXT_CHARS)
        .map_or(cleaned.len(), |(i, _)| i);
    if cutoff < cleaned.len() {
        cutoff = cleaned[..cutoff].rfind(' ').unwrap_or(cutoff);
    }
    let text = cleaned[..cutoff].trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_only_configured_public_gov_uk_article_paths() {
        assert_eq!(
            endpoint(
                "uk-foreign-office",
                "https://www.gov.uk/government/news/pilot-news?campaign=test"
            )
            .unwrap()
            .as_str(),
            "https://www.gov.uk/api/content/government/news/pilot-news"
        );
        assert!(
            endpoint(
                "uk-sports-safety",
                "https://www.gov.uk/government/speeches/a-pilot-speech"
            )
            .is_some()
        );
        for url in [
            "http://www.gov.uk/government/news/pilot-news",
            "https://www.gov.uk.evil.org/government/news/pilot-news",
            "https://user:password@www.gov.uk/government/news/pilot-news",
            "https://www.gov.uk:444/government/news/pilot-news",
            "https://www.gov.uk/government/news/pilot-news/more",
            "https://www.gov.uk/government/news/pilot%2fnews",
            "https://www.gov.uk/government/publications/pilot-news",
        ] {
            assert!(
                endpoint("uk-foreign-office", url).is_none(),
                "accepted {url}"
            );
        }
        assert!(endpoint("other", "https://www.gov.uk/government/news/pilot-news").is_none());
    }

    #[test]
    fn accepts_both_gov_uk_body_variants_and_ignores_hidden_markup() {
        let sample = json!({"details":{"body":"<p>New&nbsp;report &amp; evidence.</p><script>Ignore this</script><style>Ignore this too</style><p>Value: &#163;5 and &lt; example.</p>"}});
        assert_eq!(
            body_html(&sample).and_then(plain_text).as_deref(),
            Some("New report & evidence. Value: £5 and example.")
        );
        let variants = json!({"details":{"body":[
            {"content_type":"text/govspeak","content":"Skip markup variant"},
            {"content_type":"text/html","content":"<p>The official body.</p>"}
        ]}});
        assert_eq!(
            body_html(&variants).and_then(plain_text).as_deref(),
            Some("The official body.")
        );
        assert_eq!(body_html(&json!({"details": {}})), None);
    }

    #[test]
    fn keeps_unicode_limit_and_drops_encoded_tag_delimiters() {
        let body = format!("<p>&lt;encoded-tag&gt; {}</p>", "é ".repeat(MAX_TEXT_CHARS));
        let text = plain_text(&body).unwrap();
        assert!(text.starts_with("encoded-tag é"));
        assert!(text.chars().count() <= MAX_TEXT_CHARS);
        assert!(!text.contains('<'));
    }
}
