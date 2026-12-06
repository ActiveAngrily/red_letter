"""Exercise real PostgreSQL through both REST services. Requires a fresh test database."""

import argparse
import subprocess
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
from datetime import datetime, timedelta, timezone

from backend.pilot_cli import fixture, request, token_from_env


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reader", default="http://127.0.0.1:18080")
    parser.add_argument("--publisher", default="http://127.0.0.1:18081")
    parser.add_argument("--scheduler-project", help="Activate the staged fixture through this Compose project")
    args = parser.parse_args()
    reader, publisher = args.reader, args.publisher
    token = token_from_env()
    now = datetime.now(timezone.utc)
    article, edition, event, briefing = fixture(now)
    article_id, edition_id, event_id = article["id"], edition["id"], event["id"]
    article_route = f"/v1/publish/articles/{article_id}"
    edition_route = f"/v1/publish/editions/{edition_id}"
    event_route = f"/v1/publish/live/{event_id}"

    request(reader, "/ready")
    request(publisher, "/ready")
    assert request(reader, "/openapi.json")["paths"]["/v1/articles/{identifier}"]
    assert request(publisher, "/openapi.json")["paths"]["/v1/stage/editions/{identifier}"]
    request(reader, "/v1/editions/current", expected=503)
    request(reader, "/v1/catch-up", expected=204)
    request(reader, "/v1/sections/moon", expected=404)
    request(reader, "/v1/articles/absent", expected=404)
    request(publisher, article_route, article, "wrong-token", expected=401)
    request(publisher, edition_route, edition, token, expected=409)

    india_only = {**article, "id": "india-only", "sectionSlugs": ["india"]}
    request(publisher, "/v1/publish/articles/india-only", india_only, token)
    mismatched = deepcopy(edition)
    mismatched["groupsBySection"]["world"][0]["articleIds"] = ["india-only"]
    request(publisher, edition_route, mismatched, token, expected=409)

    request(publisher, article_route, article, token)
    with ThreadPoolExecutor(max_workers=4) as workers:
        assert all(result["replayed"] for result in workers.map(
            lambda _: request(publisher, article_route, article, token), range(4)
        ))
    alias_route = "/v1/publish/article-aliases/legacy-pilot-id"
    request(publisher, alias_route, {"articleId": article_id}, token)
    assert request(reader, "/v1/articles/legacy-pilot-id")["id"] == article_id
    request(publisher, "/v1/publish/articles/legacy-pilot-id", {**article, "id": "legacy-pilot-id"},
            token, expected=409)
    previous = {**edition, "scheduledAt": (
        datetime.fromisoformat(edition["scheduledAt"]) - timedelta(hours=12)
    ).isoformat()}
    request(publisher, edition_route, previous, token, expected=409)
    if args.scheduler_project:
        request(publisher, f"/v1/stage/editions/{edition_id}", edition, token)
        subprocess.run(
            ["docker", "compose", "-p", args.scheduler_project, "exec", "-T", "scheduler",
             "python", "-m", "backend.scheduler", "--once"],
            check=True,
        )
    else:
        assert request(publisher, edition_route, edition, token)["id"] == edition_id
    assert request(publisher, edition_route, edition, token)["replayed"]
    duplicate = {**edition, "id": "second-edition-same-slot"}
    request(publisher, f'/v1/publish/editions/{duplicate["id"]}', duplicate, token, expected=409)
    assert request(reader, "/v1/editions/current")["id"] == edition_id
    assert request(reader, "/v1/sections/india")["groups"][0]["articles"][0]["id"] == article_id
    assert request(reader, f"/v1/articles/{article_id}")["revision"] == 1

    request(publisher, event_route, event, token)
    assert request(reader, f"/v1/articles/{article_id}")["relatedLiveId"] == event_id
    assert request(reader, f"/v1/live/{event_id}")["status"] == "active"
    assert request(reader, f"/v1/live/{event_id}")["updates"][0]["id"] == "update-1"
    request(publisher, "/v1/publish/catch-up", briefing, token)
    assert len(request(reader, "/v1/catch-up")["items"]) == 2

    correction = {**article, "revision": 2, "headline": "Corrected fictional bus trial", "updatedAt": now.isoformat(),
                  "corrections": [{"id": "fix-1", "publishedAt": now.isoformat(), "note": "Corrected the schedule."}]}
    request(publisher, article_route, correction, token)
    assert request(reader, f"/v1/articles/{article_id}")["corrections"][0]["id"] == "fix-1"
    assert request(reader, "/v1/sections/india")["groups"][0]["articles"][0]["headline"] == correction["headline"]
    assert [item["id"] for item in request(reader, "/v1/catch-up")["items"]] == ["item-2"]
    request(publisher, article_route, article, token, expected=409)

    withdrawal = {"revision": 3, "notice": "Fictional withdrawal for the pilot."}
    request(publisher, f"{article_route}/withdrawal", withdrawal, token)
    assert request(publisher, f"{article_route}/withdrawal", withdrawal, token)["replayed"]
    assert request(reader, f"/v1/articles/{article_id}", expected=410)["withdrawal"]["notice"] == withdrawal["notice"]
    assert request(reader, "/v1/articles/legacy-pilot-id", expected=410)["withdrawal"]
    assert request(reader, "/v1/sections/india")["groups"] == []
    assert request(reader, f"/v1/live/{event_id}")["relatedArticles"] == []
    print("REST smoke passed against PostgreSQL: edition, idempotency, correction, withdrawal, live and catch-up.")


if __name__ == "__main__":
    main()
