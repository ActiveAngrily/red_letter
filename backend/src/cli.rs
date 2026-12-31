use crate::{SECTIONS, slot, timestamp};
use anyhow::{Context, Result, bail};
use chrono::{Duration, Utc};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use std::{env, fs, io::Write};

const KEYS: [&str; 5] = [
    "POSTGRES_PASSWORD",
    "DB_OWNER_PASSWORD",
    "DB_READER_PASSWORD",
    "DB_PUBLISHER_PASSWORD",
    "PUBLISHER_TOKEN",
];

pub fn init_env() -> Result<()> {
    let mut config = Vec::new();
    for key in KEYS {
        let mut bytes = [0_u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|error| anyhow::anyhow!("Could not get random credentials: {error}"))?;
        let value: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        writeln!(&mut config, "{key}={value}")?;
    }
    std::io::stdout().lock().write_all(&config)?;
    Ok(())
}

fn setting(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.into())
}

fn token() -> Result<String> {
    if let Ok(value) = env::var("PUBLISHER_TOKEN") {
        return Ok(value);
    }
    let config = fs::read_to_string(".env").context("Generate .env or set PUBLISHER_TOKEN")?;
    config
        .lines()
        .find_map(|line| line.strip_prefix("PUBLISHER_TOKEN="))
        .map(str::to_owned)
        .context("PUBLISHER_TOKEN is required")
}

fn http_client() -> Result<Client> {
    Ok(Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()?)
}

async fn request(
    client: &Client,
    base: &str,
    path: &str,
    body: Option<&Value>,
    auth: Option<&str>,
    expected: u16,
) -> Result<Value> {
    let url = format!("{}{path}", base.trim_end_matches('/'));
    let mut request = if let Some(body) = body {
        client.put(url).json(body)
    } else {
        client.get(url)
    };
    if let Some(token) = auth {
        request = request.bearer_auth(token);
    }
    let response = request.send().await?;
    let status = response.status();
    if status.as_u16() != expected {
        bail!(
            "{path}: expected HTTP {expected}, received {status}: {}",
            response.text().await?
        );
    }
    if status == StatusCode::NO_CONTENT {
        return Ok(Value::Null);
    }
    Ok(response.json().await?)
}

fn fixture() -> (Value, Value, Value, Value) {
    let slot = slot(Utc::now());
    let stamp = timestamp(slot - Duration::minutes(10));
    let slug = slot.format("%Y%m%d-%H");
    let aid = format!("demo-article-{slug}");
    let source = json!({"id":"demo-source", "publisher":"Fictional sample source", "url":"https://example.org/red-letter-sample"});
    let article = json!({"id":aid, "revision":1, "headline":"Fictional edition: overnight bus trial", "kind":"news",
        "publishedAt":stamp, "updatedAt":stamp, "bodyMarkdown":"This is fictional material for testing the Red Letter sample.",
        "publicationByline":"Red Letter sample", "sectionSlugs":&SECTIONS[1..], "sources":[source], "corrections":[]});
    let groups: serde_json::Map<String, Value> = SECTIONS
        .iter()
        .map(|key| (key.to_string(), json!([{"id":key,"articleIds":[aid]}])))
        .collect();
    let edition = json!({"id":format!("demo-edition-{slug}"),"scheduledAt":timestamp(slot),"groupsBySection":groups});
    let event = json!({"id":format!("demo-live-{slug}"), "revision":1, "headline":"Fictional live coverage",
        "summary":"An example event summary.", "status":"active", "publishedAt":stamp, "updatedAt":stamp,
        "updates":[{"id":"update-1","publishedAt":stamp,"text":"An example verified update.","sources":[source]}],
        "relatedArticleIds":[aid]});
    let briefing = json!({"id":"sample-briefing","revision":1,"updatedAt":stamp,"items":[
        {"id":"item-1","headline":"Fictional bus trial","summary":"The sample demonstrates article links.",
            "target":{"kind":"article","id":aid}},
        {"id":"item-2","headline":"Fictional stand-alone headline","summary":"Tests unrelated coverage."}
    ]});
    (article, edition, event, briefing)
}

pub async fn run(args: &[String]) -> Result<()> {
    let client = http_client()?;
    if args[0] == "probe" {
        client
            .get(args.get(1).context("probe <url>")?)
            .send()
            .await?
            .error_for_status()?;
        return Ok(());
    }
    let publisher = setting("PUBLISHER_URL", "http://127.0.0.1:8081");
    let token = token()?;
    if args[0] == "smoke" {
        return smoke(&client, &publisher, &token).await;
    }
    if args[0] == "stage" {
        let data: Value =
            serde_json::from_str(&fs::read_to_string(args.get(1).context("stage <file>")?)?)?;
        let id = data["id"]
            .as_str()
            .filter(|id| crate::reader::valid_id(id))
            .context("Valid edition ID required")?;
        let receipt = request(
            &client,
            &publisher,
            &format!("/v1/stage/editions/{id}"),
            Some(&data),
            Some(&token),
            200,
        )
        .await?;
        println!("{receipt}");
    } else {
        let (article, edition, event, briefing) = fixture();
        for (endpoint, payload) in [
            (
                format!("articles/{}", article["id"].as_str().unwrap()),
                &article,
            ),
            (
                format!("editions/{}", edition["id"].as_str().unwrap()),
                &edition,
            ),
            (format!("live/{}", event["id"].as_str().unwrap()), &event),
            ("catch-up".into(), &briefing),
        ] {
            request(
                &client,
                &publisher,
                &format!("/v1/publish/{endpoint}"),
                Some(payload),
                Some(&token),
                200,
            )
            .await?;
        }
        println!("Published the fictional fixture edition {}.", edition["id"]);
    }
    Ok(())
}

async fn smoke(client: &Client, publisher: &str, token: &str) -> Result<()> {
    let reader = setting("READER_URL", "http://127.0.0.1:8080");
    let (article, edition, event, briefing) = fixture();
    let (aid, eid, lid) = (
        article["id"].as_str().unwrap(),
        edition["id"].as_str().unwrap(),
        event["id"].as_str().unwrap(),
    );
    let article_write = format!("/v1/publish/articles/{aid}");
    let article_read = format!("/v1/articles/{aid}");
    let edition_write = format!("/v1/publish/editions/{eid}");
    let live_write = format!("/v1/publish/live/{lid}");
    for (path, expected) in [
        ("/ready", 200),
        ("/openapi.json", 200),
        ("/v1/editions/current", 503),
        ("/v1/catch-up", 204),
        ("/v1/sections/moon", 404),
        ("/v1/articles/absent", 404),
    ] {
        request(client, &reader, path, None, None, expected).await?;
    }
    request(
        client,
        publisher,
        &article_write,
        Some(&article),
        Some("wrong"),
        401,
    )
    .await?;
    request(
        client,
        publisher,
        &edition_write,
        Some(&edition),
        Some(token),
        409,
    )
    .await?;
    request(
        client,
        publisher,
        &article_write,
        Some(&article),
        Some(token),
        200,
    )
    .await?;
    let mut india_only = article.clone();
    india_only["id"] = json!("india-only");
    india_only["sectionSlugs"] = json!(["india"]);
    request(
        client,
        publisher,
        "/v1/publish/articles/india-only",
        Some(&india_only),
        Some(token),
        200,
    )
    .await?;
    let mut wrong_section = edition.clone();
    wrong_section["groupsBySection"]["world"][0]["articleIds"] = json!(["india-only"]);
    request(
        client,
        publisher,
        &edition_write,
        Some(&wrong_section),
        Some(token),
        409,
    )
    .await?;
    let retry = || {
        request(
            client,
            publisher,
            &article_write,
            Some(&article),
            Some(token),
            200,
        )
    };
    let (one, two, three) = tokio::try_join!(retry(), retry(), retry())?;
    for answer in [one, two, three] {
        assert_eq!(answer["replayed"], true);
    }
    let other = json!({"articleId":aid});
    let alias = "/v1/publish/article-aliases/alternate-article-id";
    request(client, publisher, alias, Some(&other), Some(token), 200).await?;
    assert_eq!(
        request(
            client,
            &reader,
            "/v1/articles/alternate-article-id",
            None,
            None,
            200
        )
        .await?["id"],
        aid
    );
    let mut expired = edition.clone();
    expired["scheduledAt"] = json!(timestamp(
        crate::utc(&edition["scheduledAt"]).unwrap() - Duration::hours(12)
    ));
    request(
        client,
        publisher,
        &edition_write,
        Some(&expired),
        Some(token),
        409,
    )
    .await?;
    request(
        client,
        publisher,
        &format!("/v1/stage/editions/{eid}"),
        Some(&edition),
        Some(token),
        200,
    )
    .await?;
    if env::var_os("DATABASE_URL").is_some() {
        crate::publication::schedule(&crate::pool()?, true).await?;
    } else {
        request(
            client,
            publisher,
            &edition_write,
            Some(&edition),
            Some(token),
            200,
        )
        .await?;
    }
    assert_eq!(
        request(
            client,
            publisher,
            &edition_write,
            Some(&edition),
            Some(token),
            200
        )
        .await?["replayed"],
        true
    );
    assert_eq!(
        request(client, &reader, "/v1/editions/current", None, None, 200).await?["id"],
        eid
    );
    assert_eq!(
        request(client, &reader, "/v1/sections/india", None, None, 200).await?["groups"][0]["articles"]
            [0]["id"],
        aid
    );
    request(
        client,
        publisher,
        &live_write,
        Some(&event),
        Some(token),
        200,
    )
    .await?;
    assert_eq!(
        request(client, &reader, &article_read, None, None, 200).await?["relatedLiveId"],
        lid
    );
    request(
        client,
        publisher,
        "/v1/publish/catch-up",
        Some(&briefing),
        Some(token),
        200,
    )
    .await?;
    let mut correction = article.clone();
    let time = timestamp(Utc::now());
    correction["revision"] = json!(2);
    correction["headline"] = json!("Corrected fictional bus trial");
    correction["updatedAt"] = json!(time);
    correction["corrections"] =
        json!([{"id":"fix-1", "publishedAt":time,"note":"Corrected the schedule."}]);
    request(
        client,
        publisher,
        &article_write,
        Some(&correction),
        Some(token),
        200,
    )
    .await?;
    let revised = request(client, &reader, "/v1/catch-up", None, None, 200).await?;
    assert_eq!(revised["items"].as_array().unwrap().len(), 1);
    assert_eq!(revised["items"][0]["id"], "item-2");
    let withdrawal = json!({"revision":3,"notice":"Fictional withdrawal for testing."});
    let withdraw = format!("{article_write}/withdrawal");
    request(
        client,
        publisher,
        &withdraw,
        Some(&withdrawal),
        Some(token),
        200,
    )
    .await?;
    assert_eq!(
        request(
            client,
            publisher,
            &withdraw,
            Some(&withdrawal),
            Some(token),
            200
        )
        .await?["replayed"],
        true
    );
    assert_eq!(
        request(
            client,
            &reader,
            "/v1/articles/alternate-article-id",
            None,
            None,
            410
        )
        .await?["withdrawal"]["notice"],
        withdrawal["notice"]
    );
    assert_eq!(
        request(client, &reader, "/v1/sections/india", None, None, 200).await?["groups"],
        json!([])
    );
    assert_eq!(
        request(client, &reader, &format!("/v1/live/{lid}"), None, None, 200).await?["relatedArticles"],
        json!([])
    );
    println!(
        "Rust REST smoke passed: edition, concurrent replay, article alias, correction, withdrawal, live and catch-up."
    );
    Ok(())
}
