#!/usr/bin/env bash
# Run only against a disposable, freshly migrated Compose project with fixture data.
set -euo pipefail

project=${1:?Usage: pipeline-smoke.sh <disposable-project> <reader-base-url>}
reader=${2:?Usage: pipeline-smoke.sh <disposable-project> <reader-base-url>}
[[ $project == red-letter-check-* ]] || {
  echo 'Use a disposable Compose project whose name starts with red-letter-check-.' >&2
  exit 2
}
compose=(docker compose -p "$project" --profile news)
db() { "${compose[@]}" exec -T db psql -U postgres -d red_letter -v ON_ERROR_STOP=1 "$@"; }
fixture_registry=$(mktemp)
trap 'rm -f "$fixture_registry"' EXIT
jq -n '["fixture-a","fixture-b","fixture-c","fixture-d"] |
  map({id:.,publisher:.,section:"world",url:("https://example.org/"+.),
       public_reuse:true,synthesis_allowed:true})' > "$fixture_registry"
chmod 644 "$fixture_registry"
publish() {
  "${compose[@]}" run --rm --no-deps -e RED_LETTER_AUTO_LIVE=true \
    -e RED_LETTER_SYNTHESIS_URL= -e RED_LETTER_RETRIEVE_BODY=false \
    -e RED_LETTER_FEED_REGISTRY=/fixtures/feeds.json \
    -v "$fixture_registry:/fixtures/feeds.json:ro" news publish-news --once
}

"${compose[@]}" exec -T publisher red-letter smoke

# Source URLs below are fixture metadata. The worker must never fetch them.
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section) VALUES
('report-a','https://example.org/a','fixture-a','Publisher A',
 'Wildfire emergency: Regional officials order evacuations near Ridge City',
 'Regional officials said they issued an evacuation order.',now(),'world'),
('report-b','https://example.org/b','fixture-b','Publisher B',
 'Wildfire emergency: Regional officials order mandatory evacuations near Ridge City',
 'The evacuation order applies near Ridge City.',now(),'world');
SQL

publish | jq -e '.liveUpdated == 1 and .catchUpChanged == false'
event_id=$(db -Atc "SELECT id FROM live_events WHERE id LIKE 'live-%'")
[[ $event_id == live-* ]]
curl -fsS "$reader/v1/live/$event_id" | jq -e '.status == "active" and (.updates | length == 1)'

db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section) VALUES
('report-c','https://example.org/c','fixture-c','Publisher C',
 'Wildfire emergency: Regional officials order evacuations near Ridge City area',
 'Regional officials said they issued an evacuation order.',now(),'world');
SQL

publish | jq -e '.liveUpdated == 0 and .catchUpChanged == false'
curl -fsS "$reader/v1/live/$event_id" | jq -e '.updates | length == 1'

db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section) VALUES
('report-d','https://example.org/d','fixture-d','Publisher D',
 'Wildfire emergency: Regional officials order evacuations near Ridge City as schools close',
 'Schools have closed in the area of the evacuation order.',now(),'world');
SQL

publish | jq -e '.liveUpdated == 1 and .catchUpChanged == false'
curl -fsS "$reader/v1/live/$event_id" |
  jq -e '(.updates | length == 2) and (.updates[0].text | contains("schools close"))'

# Store a model-style pending draft without making a live provider request.
db <<'SQL'
INSERT INTO news_clusters (id, anchor_report_id)
VALUES ('review-required-example', 'report-a');
INSERT INTO news_drafts (article_id,cluster_id,evidence_at,content,evidence,requires_review)
SELECT 'review-required-example','review-required-example',now(),
       content || '{"id":"review-required-example","headline":"Proposed editorial article"}'::jsonb,
       evidence,true
FROM news_drafts WHERE article_id LIKE 'news-%' LIMIT 1;
SQL
publish | jq -e '.articlesPublished == 0'
test "$(curl -sS -o /dev/null -w '%{http_code}' "$reader/v1/articles/review-required-example")" = 404
"${compose[@]}" exec -T publisher red-letter approve-draft review-required-example |
  jq -e '.id == "review-required-example" and .approvedAt'
publish | jq -e '.articlesPublished == 1'
curl -fsS "$reader/v1/articles/review-required-example" |
  jq -e '.id == "review-required-example"'

import_legacy() {
  "${compose[@]}" exec -T publisher sh -c '
    set -eu
    file=$(mktemp)
    trap "rm -f \"$file\"" EXIT
    cat > "$file"
    red-letter import-legacy "$file"
  ' <<'JSON'
{"documents":[{"$id":"legacy-opinion-example","$createdAt":"2025-01-01T09:30:00Z","title":"An archival opinion","markdownContent":"This article is an import fixture.","category":"opinion","author":"OPINION: Alias","sources":["https://example.org/archive"]}]}
JSON
}
import_legacy | jq -e '.imported == 1'
import_legacy | jq -e '.unchanged == 1'
curl -fsS "$reader/v1/articles/legacy-opinion-example" |
  jq -e '.id == "legacy-opinion-example" and .kind == "opinion" and .publishedAt == "2025-01-01T09:30:00Z"'
echo 'Pipeline smoke passed for live admission, duplicate suppression, substantive updates, review gating, and idempotent legacy opinion import.'
