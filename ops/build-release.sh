#!/usr/bin/env bash
# Build once and exercise the exact image that will be saved and published.
set -Eeuo pipefail
cd "$(dirname "$0")/.."
sha=${1:?Usage: build-release.sh COMMIT OUTPUT_DIRECTORY}
output=${2:?Usage: build-release.sh COMMIT OUTPUT_DIRECTORY}
[[ $sha =~ ^[0-9a-f]{40}$ ]] || { echo "Invalid commit" >&2; exit 2; }
mkdir -p "$output"
image="red-letter:$sha"
docker build -f Dockerfile -t "$image" .
ops/test-release-image.sh "$image"
bash ops/tests/test-runtime-isolation.sh "$image"
docker image save "$image" | gzip -1 > "$output/red-letter-$sha.tar.gz"
install -m 644 compose.production.yaml "$output/compose.production.yaml"
install -m 644 backend/config/feeds/production.json "$output/feeds.production.json"
install -m 644 ops/Caddyfile.production "$output/Caddyfile.production"
install -m 755 ops/deploy-release.sh "$output/deploy-release.sh"
install -m 755 ops/admin/redletter-admin.py "$output/redletter-admin.py"
install -m 644 ops/pager/pager-gateway.py "$output/pager-gateway.py"
