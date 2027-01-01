#!/usr/bin/env python3
"""Create the manifest only after the exact image has passed the release checks."""
import argparse
import hashlib
import json
from pathlib import Path
import re


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", type=Path, required=True)
    parser.add_argument("--source", type=Path, default=Path("."))
    parser.add_argument("--commit", required=True)
    parser.add_argument("--source-ref", required=True)
    parser.add_argument("--image-id", required=True)
    parser.add_argument("--run-id", required=True)
    parser.add_argument("--run-attempt", required=True)
    parser.add_argument("--compatibility", type=Path, required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.commit):
        parser.error("Invalid commit")
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", args.image_id):
        parser.error("Invalid Docker image ID")
    if not args.run_id.isdigit() or not args.run_attempt.isdigit():
        parser.error("Invalid workflow run")
    names = [
        f"red-letter-{args.commit}.tar.gz", "compose.production.yaml",
        "feeds.production.json", "Caddyfile.production", "deploy-release.sh",
        "redletter-admin.py", "pager-gateway.py", "release.spdx.json",
    ]
    migrations = sorted((args.source / "backend/migrations").glob("*.sql"))
    if not migrations:
        parser.error("No migrations found")
    manifest = {
        "format": 1,
        "repository": "ActiveAngrily/red_letter",
        "workflow": ".github/workflows/production.yml",
        "source_ref": args.source_ref,
        "commit": args.commit,
        "run": {"id": args.run_id, "attempt": args.run_attempt},
        "image": {"tag": f"red-letter:{args.commit}", "id": args.image_id,
                  "archive": names[0]},
        "assets": {name: digest(args.directory / name) for name in names},
        "migrations": [{"name": path.name, "sha256": digest(path)} for path in migrations],
        "rollback_policy": "same-migrations-or-tested-additive",
        "rollback_from": json.loads(args.compatibility.read_text(encoding="utf-8")),
    }
    (args.directory / "release-manifest.json").write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
