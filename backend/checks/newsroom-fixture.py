#!/usr/bin/env python3
"""Generate synthetic newsroom evidence and serve deterministic model fixtures."""

import hashlib
import json
import sys
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


EVENTS = [
    ("world", "Aster City", "Aster City council opens river flood shelters",
     "River flooding prompts shelter openings in Aster City"),
    ("india", "Kaveri district", "Kaveri district launches electric bus trial",
     "Electric buses begin trial in Kaveri district"),
    ("politics", "Northland assembly", "Northland assembly approves transparency bill",
     "Transparency legislation passes vote in Northland assembly"),
    ("business", "Harbor Exchange", "Harbor Exchange publishes manufacturing trade figures",
     "Harbor Exchange details factory trade statistics"),
    ("tech", "Meridian laboratory", "Meridian laboratory announces satellite battery research",
     "Satellite batteries studied in new Meridian laboratory work"),
    ("sports", "Cedar club", "Cedar club wins regional volleyball championship",
     "Volleyball regional title goes to Cedar club"),
    ("culture", "Maple Museum", "Maple Museum opens maritime map restoration exhibition",
     "Restored nautical charts debut exhibition at Maple Museum"),
]


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def digest(value):
    return hashlib.sha256(value if isinstance(value, bytes) else value.encode()).hexdigest()


def stable_id(prefix, *parts):
    hashed = hashlib.sha256()
    for part in parts:
        encoded = part.encode()
        hashed.update(len(encoded).to_bytes(8, "big"))
        hashed.update(encoded)
    return f"{prefix}_{hashed.hexdigest()}"


def literal(value):
    if value is None:
        return "NULL"
    if isinstance(value, bool):
        return "TRUE" if value else "FALSE"
    if isinstance(value, (int, float)):
        return str(value)
    return "'" + str(value).replace("'", "''") + "'"


def record(table, values):
    return (
        f"INSERT INTO {table} ({', '.join(values)}) VALUES "
        f"({', '.join(literal(value) for value in values.values())});"
    )


def sample_image():
    # Generated solid-color test asset with no external content.
    return Path(__file__).with_name("newsroom-fixture.jpg").read_bytes()


def prepare(output):
    output.mkdir(parents=True, exist_ok=True)
    now = datetime.now(timezone.utc)
    cutoff = now.replace(hour=12 if now.hour >= 12 else 0, minute=0, second=0, microsecond=0)
    observed = (cutoff - timedelta(minutes=5)).isoformat().replace("+00:00", "Z")
    registry = []
    statements = ["BEGIN;"]
    image = sample_image()
    image_hash = digest(image)
    asset_id = stable_id("ma", image_hash)
    object_key = f"sha256/{image_hash[:2]}/{image_hash}.jpg"
    media = output / "media"
    (media / object_key).parent.mkdir(parents=True, exist_ok=True)
    (media / object_key).write_bytes(image)
    original_key = f"original/{image_hash[:2]}/{image_hash}"
    (media / original_key).parent.mkdir(parents=True, exist_ok=True)
    (media / original_key).write_bytes(image)
    statements.append(
        record(
            "media_assets",
            {
                "id": asset_id,
                "original_hash": image_hash,
                "content_hash": image_hash,
                "object_key": object_key,
                "media_type": "image/jpeg",
                "width": 320,
                "height": 180,
                "byte_size": len(image),
            },
        )
    )
    for section, subject, headline, other_headline in EVENTS:
        for suffix in ("a", "b"):
            source_id = f"fixture-{section}-{suffix}"
            publisher = f"Fictional {section.title()} desk {suffix.upper()}"
            url = f"https://example.org/{source_id}/article"
            title = headline if suffix == "a" else other_headline
            summary = (
                f"Fictional coverage of the {subject} announcement for integration testing."
                if suffix == "a" else
                f"An independent synthetic fixture report supplies context for the {subject} development."
            )
            source = {
                "id": source_id,
                "publisher": publisher,
                "section": section,
                "url": f"https://example.org/{source_id}/feed",
                "public_reuse": True,
                "synthesis_allowed": True,
                "embedding_allowed": True,
                "independence_group": source_id,
                "article_hosts": ["example.org"],
                "image_hosts": ["example.org"],
                "body_retrieval_allowed": True,
                "body_model_allowed": True,
                "article_evidence_allowed": True,
                "image_storage_allowed": True,
                "image_publication_allowed": True,
                "request_interval_seconds": 2,
                "snapshot_max_age_seconds": 86400,
                "policy_version": "fictional-fixture-1",
            }
            if suffix == "a":
                source["image_publication_requires_item_grant"] = True
                source["image_item_overrides"] = {
                    f"https://example.org/{source_id}/photo.jpg": {
                        "storage_allowed": True,
                        "publication_allowed": True,
                        "credit": "Synthetic newsroom fixture",
                    }
                }
            registry.append(source)
            fields = [
                "body_retrieval_allowed",
                "body_model_allowed",
                "article_evidence_allowed",
                "image_storage_allowed",
                "image_publication_allowed",
                "article_hosts",
                "image_hosts",
                "policy_version",
                "content_api_url_template",
                "request_interval_seconds",
                "snapshot_max_age_seconds",
                "image_item_overrides",
            ]
            if "image_publication_requires_item_grant" in source:
                fields.append("image_publication_requires_item_grant")
            policy_hash = digest(compact({key: source.get(key) for key in fields}))
            report_id = f"report-{section}-{suffix}"
            snapshot_id = f"snapshot-{section}-{suffix}"
            blocks = [
                {"id": "p1", "text": f"{title}. This announcement is a fictional integration fixture."},
                {
                    "id": "p2",
                    "text": f"The {subject} announcement was reported by {publisher}. "
                    "Further details are reserved for a subsequent update.",
                },
            ]
            statements.append(
                record(
                    "feed_reports",
                    {
                        "id": report_id,
                        "url": url,
                        "source_id": source_id,
                        "publisher": publisher,
                        "headline": title,
                        "summary": summary,
                        "discovered_at": observed,
                        "section": section,
                        "public_reuse": True,
                        "synthesis_allowed": True,
                    },
                )
            )
            statements.append(
                record(
                    "source_snapshots",
                    {
                        "id": snapshot_id,
                        "report_id": report_id,
                        "source_id": source_id,
                        "publisher": publisher,
                        "requested_url": url,
                        "canonical_url": url,
                        "fetched_url": url,
                        "title": title,
                        "fetched_at": observed,
                        "retrieval_method": "fixture",
                        "extraction_version": "reader-dom-2",
                        "blocks": compact(blocks),
                        "body_hash": digest(compact(blocks)),
                        "version_hash": digest(snapshot_id),
                        "report_metadata_hash": digest(
                            compact([url, title, summary, None, source_id, publisher])
                        ),
                        "policy_version": policy_hash,
                        "body_model_allowed": True,
                        "article_evidence_allowed": True,
                        "completeness": "complete",
                    },
                )
            )
            if suffix == "a":
                image_url = f"https://example.org/{source_id}/photo.jpg"
                statements.append(
                    record(
                        "source_snapshot_images",
                        {
                            "id": stable_id("im", snapshot_id, image_url, "0"),
                            "snapshot_id": snapshot_id,
                            "position": 0,
                            "original_url": image_url,
                            "source_url": url,
                            "caption": f"Fictional illustrative image for {subject}.",
                            "alt": "Solid red synthetic illustration",
                            "credit": "Synthetic newsroom fixture",
                            "rights": compact({"license": "https://example.org/fixture-license"}),
                            "provenance": "fixture",
                            "asset_id": asset_id,
                            "original_hash": image_hash,
                            "storage_allowed": True,
                            "publication_allowed": True,
                            "outcome": "stored",
                        },
                    )
                )
    statements.append("COMMIT;")
    (output / "feeds.json").write_text(json.dumps(registry, indent=2))
    (output / "seed.sql").write_text("\n".join(statements) + "\n")
    (output / "slot.txt").write_text(cutoff.isoformat().replace("+00:00", "Z"))
    (output / "asset.txt").write_text(asset_id)


def embedding_for(text):
    normalized = text.casefold()
    for index, (_, subject, _, _) in enumerate(EVENTS):
        if subject.casefold() in normalized:
            return [1.0 if position == index else 0.0 for position in range(len(EVENTS))]
    return [0.1] * len(EVENTS)


def model_response(input_data):
    role = input_data["role"]
    if role == "editor":
        decisions = []
        for candidate in input_data["candidates"]:
            report_ids = [report["id"] for report in candidate["reports"]]
            if len(report_ids) < 2:
                continue
            decisions.append({
                "clusterId": candidate["id"],
                "snapshotId": candidate["snapshotId"],
                "decision": "commission",
                "headline": candidate["headline"],
                "angle": "Explain the fictional development and its reported context.",
                "selectedReportIds": report_ids[:2],
                "alternateReportIds": report_ids[2:],
                "kind": "news",
                "sections": [candidate["section"]],
                "priority": 70,
                "reason": "Independent synthetic reports establish a distinct development.",
                "expectedEvidence": "Both source pages describe the fictional announcement.",
                "angleKey": "primary",
            })
        return {"decisions": decisions}
    if role == "writer":
        sources = input_data["sources"]
        titles = " ".join(source["title"] for source in sources).casefold()
        section, subject, headline, other_headline = next(
            event for event in EVENTS if event[1].casefold() in titles
        )
        images = [
            image for source in sources for image in source.get("images", [])
            if image["eligible"]
        ]
        first_evidence = [
            {"snapshotId": source["snapshotId"], "blockIds": ["p1"]}
            for source in sources
        ]
        second_evidence = [
            {"snapshotId": source["snapshotId"], "blockIds": ["p2"]}
            for source in sources
        ]
        draft = {
            "headline": f"Latest report from {subject}",
            "summary": f"Two independent fictional reports cover the development involving {subject}.",
            "sections": [section],
            "kind": "news",
            "paragraphs": [
                {
                    "text": f"Two fictional source desks reported a new development involving {subject}. "
                            f"The reports describe this announcement for the newsroom integration fixture.",
                    "evidence": first_evidence,
                },
                {
                    "text": f"Both accounts identify {subject} in their reporting. "
                            "The two desks indicate that additional information is expected later.",
                    "evidence": second_evidence,
                },
            ],
            "heroImageId": images[0]["id"] if images else None,
            "inlineImages": [],
        }
        draft["claims"] = [
            {"id": "headline", "target": "headline", "text": draft["headline"], "evidence": first_evidence},
            {"id": "summary", "target": "summary", "text": draft["summary"], "evidence": first_evidence},
            *[{"id": f"paragraph-{index}", "target": "paragraph", "paragraph": index,
               "text": paragraph["text"], "evidence": paragraph["evidence"]}
              for index, paragraph in enumerate(draft["paragraphs"], 1)],
        ]
        return draft
    if role == "validator":
        return {"decision": "approve", "primaryScopeVerified": True, "claimDecisions": [
            {"claimId": claim["id"], "decision": "support", "attributionVerified": True,
             "reason": "The cited fictional fixture blocks support this claim."}
            for claim in input_data["draft"]["claims"]
        ], "reasons": [
            "The supplied fixture supports the timing, attribution and facts of this draft. "
            "Both independent accounts agree on the principal development and every cited "
            "paragraph is consistent with the evidence for this assignment."
        ]}
    if role == "edition":
        groups = {}
        ordered = []
        for section, _, _, _ in EVENTS:
            article_ids = [
                article["id"] for article in input_data["inventory"]
                if section in article["sectionSlugs"]
            ]
            groups[section] = [{"id": section, "articleIds": article_ids}]
            ordered.extend(article_id for article_id in article_ids if article_id not in ordered)
        groups["frontpage"] = [{"id": "lead", "articleIds": ordered[:1]}]
        if len(ordered) > 1:
            groups["frontpage"].append({"id": "top-stories", "articleIds": ordered[1:]})
        return {"groupsBySection": groups}
    raise ValueError("Unexpected fixture model role")


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        try:
            if self.path not in ("/embeddings", "/chat/completions"):
                self.send_error(404)
                return
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 2_000_000:
                self.send_error(413)
                return
            self.connection.settimeout(15)
            body = json.loads(self.rfile.read(length))
            if self.path == "/embeddings":
                inputs = body["input"]
                if isinstance(inputs, str):
                    inputs = [inputs]
                if not isinstance(inputs, list) or not all(isinstance(text, str) for text in inputs):
                    raise ValueError("Invalid embedding input")
                response = {
                    "data": [
                        {"index": index, "embedding": embedding_for(text)}
                        for index, text in enumerate(inputs)
                    ]
                }
            else:
                input_data = json.loads(body["messages"][-1]["content"])
                response = {
                    "choices": [{
                        "index": 0,
                        "message": {"role": "assistant", "content": compact(model_response(input_data))},
                        "finish_reason": "stop",
                    }],
                    "usage": {"prompt_tokens": 10, "completion_tokens": 10, "total_tokens": 20},
                }
        except (KeyError, IndexError, TypeError, ValueError, StopIteration, TimeoutError) as error:
            self.send_error(400, f"Invalid synthetic model request {type(error).__name__}")
            return
        data = compact(response).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, fmt, *args):
        return


if __name__ == "__main__":
    command = sys.argv[1]
    if command == "prepare":
        prepare(Path(sys.argv[2]))
    elif command == "serve":
        # Docker Desktop and Linux bridge containers both need a host-reachable
        # listener. This ephemeral server serves synthetic fixtures only.
        server = ThreadingHTTPServer(("0.0.0.0", int(sys.argv[2])), Handler)
        print(server.server_port, flush=True)
        server.serve_forever()
    else:
        raise SystemExit("Use prepare <directory> or serve <port>")
