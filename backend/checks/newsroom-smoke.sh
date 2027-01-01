#!/usr/bin/env bash
# Fictional evidence, local model responses, and a fresh disposable Compose project.
set -euo pipefail
cd "$(dirname "$0")/../.."

project="red-letter-check-newsroom-$(date +%s)-$$"
scratch=$(mktemp -d)
model_pid=
export READER_PORT=${READER_PORT:-18680}
export PUBLISHER_PORT=${PUBLISHER_PORT:-18681}
export FRONTEND_PORT=${FRONTEND_PORT:-18682}
reader="http://127.0.0.1:$READER_PORT"
publisher="http://127.0.0.1:$PUBLISHER_PORT"
frontend="http://127.0.0.1:$FRONTEND_PORT"
compose=(docker compose -f "$PWD/compose.yaml" -p "$project" --profile news)
if [[ ${RED_LETTER_SMOKE_FRONTEND:-0} == 1 ]]; then
  compose+=(-f "$PWD/compose.frontend.yaml")
fi
# Docker Desktop resolves host.docker.internal itself. Native Linux needs
# Docker's host-gateway mapping for the same keyless fixture endpoint.
if [[ $(uname -s) == Linux ]]; then
  cat > "$scratch/compose.fixture.yaml" <<'EOF'
services:
  news:
    extra_hosts:
      - "host.docker.internal:host-gateway"
EOF
  compose+=(-f "$scratch/compose.fixture.yaml")
fi

cleanup() {
  status=$?
  if [[ -n $model_pid ]]; then kill "$model_pid" 2>/dev/null || true; fi
  if [[ $status -eq 0 && ${RED_LETTER_SMOKE_KEEP:-0} != 1 ]]; then
    "${compose[@]}" down --volumes --remove-orphans >/dev/null 2>&1 || true
    rm -rf "$scratch"
  else
    "${compose[@]}" ps -a >&2 || true
    "${compose[@]}" logs --no-color --tail 60 migrate reader publisher >&2 || true
    echo "Disposable smoke project: $project. Fixture directory: $scratch" >&2
    echo "Remove with: docker compose -p $project --profile news down --volumes" >&2
  fi
}
trap cleanup EXIT

python3 backend/checks/newsroom-fixture.py prepare "$scratch"
# These files are synthetic and are bind-mounted into unprivileged containers.
chmod a+r "$scratch/feeds.json"
chmod -R a+rX "$scratch/media"
python3 backend/checks/newsroom-fixture.py serve 0 > "$scratch/model.port" &
model_pid=$!
for _ in $(seq 1 50); do
  [[ -s $scratch/model.port ]] && break
  sleep 0.2
done
model_port=$(cat "$scratch/model.port")
[[ $model_port =~ ^[0-9]+$ ]]
export RED_LETTER_FEED_REGISTRY_FILE="$scratch/feeds.json"
export RED_LETTER_MEDIA_BASE_URL="$reader"
export RED_LETTER_EMBEDDING_URL="http://host.docker.internal:$model_port/embeddings"
export RED_LETTER_EMBEDDING_MODEL=fixture-embedding
export RED_LETTER_EMBEDDING_VERSION=fixture-1
export RED_LETTER_EMBEDDING_KEY=
export RED_LETTER_EMBEDDING_ALLOW_HTTP=1
export RED_LETTER_SYNTHESIS_URL="http://host.docker.internal:$model_port/chat/completions"
export RED_LETTER_SYNTHESIS_MODEL=fixture-newsroom
export RED_LETTER_SYNTHESIS_KEY=
export RED_LETTER_MODEL_ALLOW_HTTP=1
export RED_LETTER_EDITOR_URL= RED_LETTER_EDITOR_MODEL= RED_LETTER_EDITOR_KEY=
export RED_LETTER_WRITER_URL= RED_LETTER_WRITER_MODEL= RED_LETTER_WRITER_KEY=
export RED_LETTER_VALIDATOR_URL= RED_LETTER_VALIDATOR_MODEL= RED_LETTER_VALIDATOR_KEY=
export RED_LETTER_EDITION_URL= RED_LETTER_EDITION_MODEL= RED_LETTER_EDITION_KEY=
export RED_LETTER_ARTICLE_TARGET=7 RED_LETTER_EDITOR_TARGET=7
export RED_LETTER_NEWS_MODE=shadow RED_LETTER_NEWSROOM_MODE=shadow
export RED_LETTER_AUTO_LIVE=false

if [[ ${RED_LETTER_SMOKE_BUILD:-1} == 1 ]]; then
  "${compose[@]}" build news
  if [[ ${RED_LETTER_SMOKE_FRONTEND:-0} == 1 ]]; then
    "${compose[@]}" build frontend
  fi
fi
# Leave the scheduler stopped until private staging has been checked.
services=(db migrate reader publisher)
if [[ ${RED_LETTER_SMOKE_FRONTEND:-0} == 1 ]]; then services+=(frontend); fi
"${compose[@]}" up -d --wait "${services[@]}"
if [[ ${RED_LETTER_SMOKE_FRONTEND:-0} == 1 ]]; then
  # Next.js has no Compose health check. Wait for its actual unavailable page.
  frontend_ready=0
  for _ in $(seq 1 60); do
    code=$(curl -sS -o "$scratch/frontend-home.html" -w '%{http_code}' "$frontend/" 2>/dev/null || true)
    if [[ $code == 503 ]]; then frontend_ready=1; break; fi
    sleep 1
  done
  [[ $frontend_ready == 1 ]]
fi
db() { "${compose[@]}" exec -T db psql -U postgres -d red_letter -X -v ON_ERROR_STOP=1 "$@"; }
worker() { "${compose[@]}" run --rm --no-deps news "$@"; }
check_html() {
  python3 - "$@" <<'PY'
import sys
from html.parser import HTMLParser
from pathlib import Path

class VisiblePage(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.hidden = 0
        self.text = []
        self.images = []
    def handle_starttag(self, tag, attrs):
        if tag in ("script", "style"):
            self.hidden += 1
        if tag == "img" and not self.hidden:
            self.images.append(dict(attrs).get("src"))
    def handle_endtag(self, tag):
        if tag in ("script", "style") and self.hidden:
            self.hidden -= 1
    def handle_data(self, data):
        if not self.hidden:
            self.text.append(data)

page = VisiblePage()
page.feed(Path(sys.argv[1]).read_text())
visible = " ".join(" ".join(page.text).split())
for argument in sys.argv[2:]:
    if argument.startswith("image:"):
        if argument[6:] not in page.images:
            raise SystemExit("Missing managed image in rendered HTML")
    elif argument not in visible:
        raise SystemExit(f"Missing visible text: {argument}")
PY
}
db < "$scratch/seed.sql"
"${compose[@]}" run --rm --no-deps --entrypoint sh \
  -v "$scratch/media:/fixture-media:ro" news \
  -c 'cp -R /fixture-media/. "$RED_LETTER_MEDIA_DIR/"'

worker newsroom-cluster
[[ $(db -Atc 'SELECT COUNT(*) FROM report_embeddings') == 14 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM discovery_clusters') == 7 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM discovery_cluster_snapshots WHERE independent_count=2') == 7 ]]
worker newsroom-editor --current
[[ $(db -Atc 'SELECT COUNT(*) FROM newsroom_assignments') == 7 ]]
for _ in $(seq 1 12); do
  worker newsroom-writer
  if [[ $(db -Atc "SELECT COUNT(*) FROM newsroom_assignment_versions WHERE status='ready'") == 7 ]]; then
    break
  fi
done
worker newsroom-status
[[ $(db -Atc "SELECT COUNT(*) FROM newsroom_assignment_versions WHERE status='ready'") == 7 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM source_snapshots') == 14 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM articles') == 0 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM staged_editions') == 0 ]]
[[ $(curl -sS -o /dev/null -w '%{http_code}' "$reader/v1/editions/current") == 503 ]]

world_candidate=$(db -Atc "SELECT i.id FROM source_snapshot_images i JOIN source_snapshots s ON s.id=i.snapshot_id WHERE s.report_id='report-world-a'")
asset=$(cat "$scratch/asset.txt")
[[ $(curl -sS -o /dev/null -w '%{http_code}' "$reader/v1/media/$asset?candidate=$world_candidate") == 404 ]]

"${compose[@]}" run --rm --no-deps -e RED_LETTER_NEWSROOM_MODE=publish news newsroom-stage --current
[[ $(db -Atc 'SELECT COUNT(*) FROM staged_editions WHERE bundle IS NOT NULL') == 1 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM articles') == 0 ]]
[[ $(curl -sS -o /dev/null -w '%{http_code}' "$reader/v1/editions/current") == 503 ]]
if [[ ${RED_LETTER_SMOKE_FRONTEND:-0} == 1 ]]; then
  world_id=$(db -Atc "SELECT a.article_id FROM newsroom_assignments a
    JOIN newsroom_assignment_versions v ON v.assignment_id=a.id AND v.version=a.current_version
    WHERE 'world'=ANY(v.sections)")
  [[ $world_id =~ ^[A-Za-z0-9_-]+$ ]]
  [[ $(curl -sS -o "$scratch/frontend-private-home.html" -w '%{http_code}' "$frontend/") == 503 ]]
  check_html "$scratch/frontend-private-home.html" "Front page unavailable"
  [[ $(curl -sS -o /dev/null -w '%{http_code}' "$frontend/article/$world_id") == 404 ]]
  [[ $(curl -sS -o /dev/null -w '%{http_code}' \
    "$frontend/v1/media/$asset?candidate=$world_candidate") == 404 ]]
fi
# A shadow scheduler must leave even a previously staged newsroom bundle private.
if "${compose[@]}" run --rm --no-deps scheduler scheduler --once > "$scratch/shadow-scheduler.log" 2>&1; then
  echo "Shadow scheduler unexpectedly activated a staged newsroom bundle" >&2
  exit 1
fi
if ! grep -q "Newsroom publication is disabled in shadow mode" "$scratch/shadow-scheduler.log"; then
  cat "$scratch/shadow-scheduler.log" >&2
  echo "Shadow scheduler failed for an unexpected reason" >&2
  exit 1
fi
[[ $(db -Atc 'SELECT COUNT(*) FROM articles') == 0 ]]
# A staged bundle must be rejected atomically if any current assignment is held.
IFS='|' read -r held_assignment held_version <<< "$(db -Atc \
  "SELECT v.assignment_id,v.version FROM newsroom_assignment_versions v
   JOIN newsroom_assignments a ON a.id=v.assignment_id AND a.current_version=v.version
   WHERE v.status='staged' ORDER BY v.assignment_id LIMIT 1")"
[[ $held_assignment =~ ^[A-Za-z0-9_-]+$ && $held_version =~ ^[0-9]+$ ]]
[[ $(db -Atc "WITH changed AS (
  UPDATE newsroom_assignment_versions SET status='held'
  WHERE assignment_id='$held_assignment' AND version=$held_version AND status='staged'
  RETURNING 1) SELECT COUNT(*) FROM changed") == 1 ]]
if "${compose[@]}" run --rm --no-deps -e RED_LETTER_NEWSROOM_MODE=publish \
  scheduler scheduler --once > "$scratch/held-scheduler.log" 2>&1; then
  echo "Scheduler unexpectedly activated a held assignment" >&2
  exit 1
fi
if ! grep -q "The newsroom assignment is no longer ready for publication" "$scratch/held-scheduler.log"; then
  cat "$scratch/held-scheduler.log" >&2
  echo "Held-assignment activation failed for an unexpected reason" >&2
  exit 1
fi
[[ $(db -Atc 'SELECT COUNT(*) FROM articles') == 0 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM editions') == 0 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM article_revisions') == 0 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM article_revision_evidence') == 0 ]]
[[ $(db -Atc "WITH changed AS (
  UPDATE newsroom_assignment_versions SET status='staged'
  WHERE assignment_id='$held_assignment' AND version=$held_version AND status='held'
  RETURNING 1) SELECT COUNT(*) FROM changed") == 1 ]]
"${compose[@]}" run --rm --no-deps -e RED_LETTER_NEWSROOM_MODE=publish scheduler scheduler --once

curl -fsS "$reader/v1/editions/current" |
  jq -e '(.groupsBySection | length) == 8 and (all(.groupsBySection[]; length > 0))'
[[ $(db -Atc 'SELECT COUNT(*) FROM articles') == 7 ]]
[[ $(db -Atc 'SELECT COUNT(*) FROM article_revision_evidence') == 7 ]]
world_id=$(db -Atc "SELECT id FROM articles WHERE content->'sectionSlugs' ? 'world'")
india_id=$(db -Atc "SELECT id FROM articles WHERE content->'sectionSlugs' ? 'india'")
curl -fsS "$reader/v1/articles/$world_id" > "$scratch/world.json"
junk_id=missing-fixture
curl -fsS "$reader/v1/article-cards?ids=$world_id,$india_id,$junk_id" |
  jq -e 'map(.status) == ["ok","ok","missing"] and
         (all(.[]; (.card | has("bodyMarkdown") | not)))' > /dev/null
jq -e '(.sources | length) == 2 and (.image.caption | length) > 0 and (.image.credit | length) > 0' "$scratch/world.json"
world_image=$(jq -r '.image.url' "$scratch/world.json")
india_image=$(curl -fsS "$reader/v1/articles/$india_id" | jq -r '.image.url')
curl -fsS "$world_image" > "$scratch/published.jpg"
cmp "$scratch/published.jpg" backend/checks/newsroom-fixture.jpg
curl -fsS "$india_image" > /dev/null
if [[ ${RED_LETTER_SMOKE_FRONTEND:-0} == 1 ]]; then
  world_title=$(jq -r '.headline' "$scratch/world.json")
  world_media_path=$(python3 -c 'import sys; from urllib.parse import urlsplit; u=urlsplit(sys.argv[1]); print(u.path + "?" + u.query)' "$world_image")
  india_media_path=$(python3 -c 'import sys; from urllib.parse import urlsplit; u=urlsplit(sys.argv[1]); print(u.path + "?" + u.query)' "$india_image")
  [[ $world_media_path == "/v1/media/$asset?candidate=$world_candidate" ]]
  curl -fsS "$frontend/" > "$scratch/frontend-home.html"
  curl -fsS "$frontend/section/world" > "$scratch/frontend-world.html"
  curl -fsS "$frontend/article/$world_id" > "$scratch/frontend-article.html"
  check_html "$scratch/frontend-home.html" "$world_title" "image:$world_media_path"
  check_html "$scratch/frontend-world.html" "$world_title" "image:$world_media_path"
  check_html "$scratch/frontend-article.html" "$world_title" "image:$world_media_path"
  while IFS= read -r source; do
    check_html "$scratch/frontend-article.html" "$source"
  done < <(jq -r '.sources[].publisher' "$scratch/world.json")
  curl -fsS "$frontend$world_media_path" > "$scratch/frontend-published.jpg"
  cmp "$scratch/frontend-published.jpg" "$scratch/published.jpg"
  curl -fsS "$frontend$india_media_path" > /dev/null
fi

# The authenticated publisher cannot use an unmanaged candidate reference.
publisher_token=$("${compose[@]}" exec -T publisher sh -c 'printf %s "$PUBLISHER_TOKEN"')
jq 'del(.relatedLiveId) | .id = "unverified-media-fixture"' "$scratch/world.json" > "$scratch/unverified.json"
unverified_status=$(curl -sS -o "$scratch/unverified-response.json" -w '%{http_code}' \
  -X PUT -H "Authorization: Bearer $publisher_token" -H 'Content-Type: application/json' \
  --data-binary "@$scratch/unverified.json" "$publisher/v1/publish/articles/unverified-media-fixture")
[[ $unverified_status == 409 || $unverified_status == 422 ]]
curl -fsS -X PUT -H "Authorization: Bearer $publisher_token" -H 'Content-Type: application/json' \
  -d '{"revision":2,"notice":"Synthetic newsroom smoke withdrawal."}' \
  "$publisher/v1/publish/articles/$world_id/withdrawal" > /dev/null
unset publisher_token
[[ $(curl -sS -o /dev/null -w '%{http_code}' "$reader/v1/articles/$world_id") == 410 ]]
curl -fsS "$reader/v1/article-cards?ids=$world_id,$india_id" |
  jq -e 'map(.status) == ["withdrawn","ok"] and (.[0] | has("card") | not)' > /dev/null
[[ $(curl -sS -o /dev/null -w '%{http_code}' "$world_image") == 404 ]]
curl -fsS "$india_image" > /dev/null
if [[ ${RED_LETTER_SMOKE_FRONTEND:-0} == 1 ]]; then
  [[ $(curl -sS -o "$scratch/frontend-withdrawn.html" -w '%{http_code}' "$frontend/article/$world_id") == 410 ]]
  check_html "$scratch/frontend-withdrawn.html" "Withdrawn" "Synthetic newsroom smoke withdrawal."
  [[ $(curl -sS -o /dev/null -w '%{http_code}' "$frontend$world_media_path") == 404 ]]
  curl -fsS "$frontend$india_media_path" > "$scratch/frontend-india.jpg"
  cmp "$scratch/frontend-india.jpg" "$scratch/published.jpg"
fi
"${compose[@]}" run --rm --no-deps -e RED_LETTER_NEWSROOM_MODE=publish scheduler scheduler --once
[[ $(db -Atc 'SELECT COUNT(*) FROM editions') == 1 ]]
echo 'Newsroom smoke passed: embeddings, commissioning, private drafting and staging, atomic edition, source and image provenance, and withdrawal.'
