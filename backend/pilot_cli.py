"""Load fictional pilot data or stage an editorial edition from a JSON file."""

import argparse
import json
import os
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

SECTIONS = ("frontpage", "world", "india", "politics", "business", "tech", "sports", "culture")


def request(base, path, data=None, token=None, expected=200):
    headers = {"Accept": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    body = None
    if data is not None:
        headers["Content-Type"] = "application/json"
        body = json.dumps(data).encode()
    query = Request(f"{base.rstrip('/')}{path}", data=body, headers=headers, method="PUT" if body else "GET")
    try:
        with urlopen(query, timeout=12) as response:
            code, payload = response.status, response.read()
    except HTTPError as error:
        code, payload = error.code, error.read()
    if code != expected:
        raise RuntimeError(f"{path}: expected HTTP {expected}, got {code}: {payload.decode()}")
    return json.loads(payload) if payload else None


def token_from_env():
    if token := os.getenv("PUBLISHER_TOKEN"):
        return token
    env = Path(".env")
    if env.exists():
        for line in env.read_text().splitlines():
            if line.startswith("PUBLISHER_TOKEN="):
                return line.removeprefix("PUBLISHER_TOKEN=")
    raise RuntimeError("Run python3 -m backend.local_env or supply PUBLISHER_TOKEN.")


def fixture(source_time=None):
    now = source_time or datetime.now(timezone.utc)
    slot = now.replace(hour=0 if now.hour < 12 else 12, minute=0, second=0, microsecond=0)
    stamp = (slot - timedelta(minutes=10)).isoformat()
    slug = slot.strftime("%Y%m%d-%H")
    source = {"id": "demo-source", "publisher": "Fictional pilot source",
              "url": "https://example.org/red-letter-pilot"}
    article = {
        "id": f"demo-article-{slug}", "revision": 1, "headline": "Fictional pilot: overnight bus trial",
        "kind": "news", "publishedAt": stamp, "updatedAt": stamp,
        "bodyMarkdown": "This is fictional material for testing the Red Letter pilot.",
        "publicationByline": "Red Letter pilot", "sectionSlugs": list(SECTIONS[1:]),
        "sources": [source], "corrections": [],
    }
    edition = {"id": f"demo-edition-{slug}", "scheduledAt": slot.isoformat(),
               "groupsBySection": {key: [{"id": key, "articleIds": [article["id"]]}] for key in SECTIONS}}
    event = {
        "id": f"demo-live-{slug}", "revision": 1, "headline": "Fictional pilot live coverage",
        "summary": "An example event summary.", "status": "active", "publishedAt": stamp,
        "updatedAt": stamp, "updates": [{"id": "update-1", "publishedAt": stamp,
                                        "text": "An example verified update.", "sources": [source]}],
        "relatedArticleIds": [article["id"]],
    }
    briefing = {
        "id": "pilot-briefing", "revision": 1, "updatedAt": stamp,
        "items": [
            {"id": "item-1", "headline": "Fictional bus trial", "summary": "The pilot tests article links.",
             "target": {"kind": "article", "id": article["id"]}},
            {"id": "item-2", "headline": "Fictional stand-alone headline", "summary": "Tests unrelated coverage."},
        ],
    }
    return article, edition, event, briefing


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publisher", default="http://127.0.0.1:8081")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("seed", help="Load fictional data into a fresh database")
    stage = commands.add_parser("stage", help="Stage a specific edition for the scheduler")
    stage.add_argument("file", type=Path)
    args = parser.parse_args()
    token = token_from_env()
    if args.command == "seed":
        article, edition, event, briefing = fixture()
        for path, payload in (
            (f'articles/{article["id"]}', article), (f'editions/{edition["id"]}', edition),
            (f'live/{event["id"]}', event), ("catch-up", briefing),
        ):
            request(args.publisher, f"/v1/publish/{path}", payload, token)
        print(f'Published the fictional fixture edition {edition["id"]}.')
    else:
        edition = json.loads(args.file.read_text())
        result = request(args.publisher, f'/v1/stage/editions/{edition["id"]}', edition, token)
        print(json.dumps(result))


if __name__ == "__main__":
    main()
