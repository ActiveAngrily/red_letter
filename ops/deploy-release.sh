#!/usr/bin/env bash
set -Eeuo pipefail

readonly REPOSITORY="ActiveAngrily/red_letter"
readonly RELEASES_API="https://api.github.com/repos/${REPOSITORY}/releases?per_page=100"
readonly LIVE_DIR="/home/redletter/.red-letter"
readonly RELEASE_PREFIX="prod-"

temporary_dir="$(mktemp -d /tmp/red-letter-release.XXXXXX)"
trap 'rm -rf "$temporary_dir"' EXIT

curl -fsSL --retry 3 --retry-delay 2 \
    -H 'Accept: application/vnd.github+json' \
    -H 'X-GitHub-Api-Version: 2022-11-28' \
    "$RELEASES_API" -o "$temporary_dir/releases.json"

python3 - "$temporary_dir/releases.json" "$temporary_dir/release.json" <<'PY'
import json
import re
import sys

with open(sys.argv[1], encoding="utf-8") as source:
    releases = json.load(source)

valid = [
    release for release in releases
    if not release.get("draft")
    and not release.get("prerelease")
    and re.fullmatch(r"prod-[0-9a-f]{40}", release.get("tag_name", ""))
]
if not valid:
    raise SystemExit("No published production release is available")

release = max(valid, key=lambda item: item.get("published_at", ""))
sha = release["tag_name"][len("prod-"):]
assets = {asset["name"]: asset for asset in release.get("assets", [])}
required = [
    f"red-letter-{sha}.tar.gz",
    "compose.production.yaml",
    "feeds.production.json",
    "Caddyfile.production",
    "deploy-release.sh",
    "redletter-admin.py",
]
if any(name not in assets for name in required):
    raise SystemExit("The latest production release is missing deployment assets")
for name in required:
    asset = assets[name]
    digest = asset.get("digest", "")
    if not digest.startswith("sha256:"):
        raise SystemExit(f"GitHub did not provide a SHA-256 digest for {name}")
    if not asset.get("browser_download_url"):
        raise SystemExit(f"GitHub did not provide a download URL for {name}")

with open(sys.argv[2], "w", encoding="utf-8") as output:
    json.dump({
        "tag": release["tag_name"],
        "sha": sha,
        "assets": {
            name: {
                "url": assets[name]["browser_download_url"],
                "digest": assets[name]["digest"][len("sha256:"):],
            }
            for name in required
        },
    }, output)
PY

release_sha="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["sha"])' "$temporary_dir/release.json")"
if [[ ! "$release_sha" =~ ^[0-9a-f]{40}$ ]]; then
    echo "Invalid production release identifier" >&2
    exit 1
fi

mkdir -p "$LIVE_DIR/releases"
if [[ -f "$LIVE_DIR/current-release" ]] && [[ "$(cat "$LIVE_DIR/current-release")" == "$release_sha" ]]; then
    exit 0
fi

release_dir="$LIVE_DIR/releases/$release_sha"
mkdir -p "$release_dir"
while IFS=$'\t' read -r name url expected_digest; do
    downloaded="$temporary_dir/$name"
    curl -fsSL --retry 3 --retry-delay 2 "$url" -o "$downloaded"
    actual_digest="$(sha256sum "$downloaded" | cut -d' ' -f1)"
    if [[ "$actual_digest" != "$expected_digest" ]]; then
        echo "Release asset digest check failed for $name" >&2
        exit 1
    fi
    install -m 644 "$downloaded" "$release_dir/$name"
done < <(python3 - "$temporary_dir/release.json" <<'PY'
import json
import sys

release = json.load(open(sys.argv[1], encoding="utf-8"))
for name, asset in release["assets"].items():
    print(f'{name}\t{asset["url"]}\t{asset["digest"]}')
PY
)

if [[ ! -s "$LIVE_DIR/.env.production" ]]; then
    echo "Production environment file is missing" >&2
    exit 1
fi
chmod 600 "$LIVE_DIR/.env.production"
chmod 700 "$release_dir/deploy-release.sh"
ln -sfn "$LIVE_DIR/.env.production" "$release_dir/.env.production"

image_archive="$release_dir/red-letter-$release_sha.tar.gz"
gzip -dc "$image_archive" | docker load
RED_LETTER_IMAGE="red-letter:$release_sha" \
    docker compose -f "$release_dir/compose.production.yaml" up \
    -d --no-build --wait --wait-timeout 180

caddy validate --config "$release_dir/Caddyfile.production"
caddy reload --config "$release_dir/Caddyfile.production" --adapter caddyfile

ln -sfn "$release_dir" "$LIVE_DIR/current.next"
mv -Tf "$LIVE_DIR/current.next" "$LIVE_DIR/current"
printf '%s\n' "$release_sha" > "$LIVE_DIR/current-release.tmp"
mv -f "$LIVE_DIR/current-release.tmp" "$LIVE_DIR/current-release"

docker image ls --format '{{.Repository}}:{{.Tag}}' | while IFS= read -r image; do
    if [[ "$image" =~ ^red-letter:[0-9a-f]{40}$ ]] && [[ "$image" != "red-letter:$release_sha" ]]; then
        docker image rm "$image" >/dev/null 2>&1 || true
    fi
done
