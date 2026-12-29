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
# Only synthetic evidence in this disposable project is cleared for publication.
jq -n '
  ["fixture-a", "fixture-b", "fixture-c", "fixture-d", "fixture-filler",
   "fixture-later", "fixture-bulk", "fixture-old", "starve", "historic",
   "admit", "admit-b", "aging", "sat", "sat-b", "sat-c", "fixture-private"]
  | map({id: ., publisher: ., section: "world", url: ("https://example.org/" + .),
         public_reuse: (. != "fixture-private"), synthesis_allowed: (. != "fixture-private")})
' > "$fixture_registry"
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

# More than 12 reports must not hide later developments from live coverage.
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
SELECT 'report-filler-' || n, 'https://example.org/filler-' || n, 'fixture-filler',
       'Publisher A', 'Wildfire emergency: Regional officials order evacuations near Ridge City',
       'Regional officials said they issued an evacuation order.', now(), 'world'
FROM generate_series(1, 9) AS n;
INSERT INTO news_cluster_reports (cluster_id, report_id)
SELECT c.id, f.id FROM news_clusters c CROSS JOIN feed_reports f
WHERE c.anchor_report_id = 'report-a' AND f.id LIKE 'report-filler-%';
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
VALUES ('report-after-limit','https://example.org/after-limit','fixture-later','Publisher E',
 'Wildfire emergency: Regional officials order evacuations near Ridge City as hospitals close overnight',
 'Hospitals have closed in the area of the evacuation order.',now(),'world');
INSERT INTO news_cluster_reports (cluster_id, report_id)
SELECT id, 'report-after-limit' FROM news_clusters WHERE anchor_report_id = 'report-a';
SQL
publish | jq -e '.liveUpdated == 1'
curl -fsS "$reader/v1/live/$event_id" |
  jq -e '(.updates | length == 3) and (.updates[0].text | contains("hospitals close"))'

# A page of duplicates advances the cursor; a later update is not starved.
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
SELECT 'bulk-duplicate-' || n, 'https://example.org/bulk-' || n, 'fixture-bulk',
       'Publisher A', 'Wildfire emergency: Regional officials order evacuations near Ridge City',
       'Regional officials said they issued an evacuation order.', now(), 'world'
FROM generate_series(1, 101) AS n;
INSERT INTO news_cluster_reports (cluster_id, report_id)
SELECT c.id, f.id FROM news_clusters c CROSS JOIN feed_reports f
WHERE c.anchor_report_id = 'report-a' AND f.id LIKE 'bulk-duplicate-%' ORDER BY f.id;
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
VALUES ('after-bulk','https://example.org/after-bulk','fixture-later','Publisher E',
 'Wildfire emergency: Regional officials order evacuations near Ridge City as railways halt services',
 'Railways have closed in the area of the evacuation order.',now(),'world');
INSERT INTO news_cluster_reports (cluster_id, report_id)
SELECT id, 'after-bulk' FROM news_clusters WHERE anchor_report_id = 'report-a';
SQL
publish | jq -e '.liveUpdated == 0'
publish | jq -e '.liveUpdated == 1'
curl -fsS "$reader/v1/live/$event_id" |
  jq -e '(.updates | length == 4) and (.updates[0].text | contains("railways halt services"))'
publish | jq -e '.liveUpdated == 0'

# An older active event must still receive updates when more than 20 newer stories exist.
db <<'SQL'
UPDATE news_drafts SET evidence_at=now()-interval '25 hours' WHERE article_id LIKE 'news-%';
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
VALUES ('old-event-update','https://example.org/old-event','fixture-old','Publisher E',
 'Wildfire emergency: Regional officials order evacuations near Ridge City as bridges collapse',
 'Bridges collapsed in the area of the evacuation order.',now(),'world');
INSERT INTO news_cluster_reports (cluster_id, report_id)
SELECT id, 'old-event-update' FROM news_clusters WHERE anchor_report_id = 'report-a';
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
SELECT 'starve-report-'||n,'https://example.org/starve-'||n,'starve','Publisher S',
       'Ordinary unrelated article '||n,'Fixture.',now(),'world' FROM generate_series(1,21) n;
INSERT INTO news_clusters (id,anchor_report_id)
SELECT 'starve-'||n,'starve-report-'||n FROM generate_series(1,21) n;
INSERT INTO news_cluster_reports (cluster_id,report_id)
SELECT 'starve-'||n,'starve-report-'||n FROM generate_series(1,21) n;
INSERT INTO articles (id, revision, content)
SELECT 'starve-'||n,1,a.content || jsonb_build_object('id','starve-'||n)
FROM articles a CROSS JOIN generate_series(1,21) n WHERE a.id LIKE 'news-%' LIMIT 21;
INSERT INTO news_drafts (article_id,cluster_id,evidence_at,content,evidence)
SELECT 'starve-'||n,'starve-'||n,now(),d.content || jsonb_build_object('id','starve-'||n),d.evidence
FROM news_drafts d CROSS JOIN generate_series(1,21) n WHERE d.article_id LIKE 'news-%' LIMIT 21;
SQL
publish | jq -e '.liveUpdated == 1'
curl -fsS "$reader/v1/live/$event_id" |
  jq -e '(.updates | length == 5) and (.updates[0].text | contains("bridges collapse"))'

# Upgrade watermark must survive more than one page of old report memberships.
db <<'SQL'
DELETE FROM news_live_progress WHERE article_id=(SELECT anchor.article_id FROM news_drafts anchor JOIN news_clusters c ON c.id=anchor.cluster_id WHERE c.anchor_report_id='report-a');
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,discovered_at,section)
SELECT 'historical-'||n,'https://example.org/historical-'||n,'historic','Publisher H',
       'Wildfire emergency: Historical report number '||n,'Fixture.',now()-interval '1 hour',now()-interval '1 hour','world'
FROM generate_series(1,101) n;
INSERT INTO news_cluster_reports (cluster_id,report_id)
SELECT c.id,f.id FROM news_clusters c CROSS JOIN feed_reports f
WHERE c.anchor_report_id='report-a' AND f.id LIKE 'historical-%' ORDER BY f.id;
SQL
publish | jq -e '.liveUpdated == 0'
publish | jq -e '.liveUpdated == 0'
curl -fsS "$reader/v1/live/$event_id" | jq -e '.updates | length == 5'

# Before admission, a page of candidate updates must survive until a second publisher arrives.
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
SELECT 'admit-report-'||n,'https://example.org/admit-'||n,'admit','Publisher A',
       'Wildfire emergency near Ridge City report number '||n,'Fixture.',now(),'world'
FROM generate_series(1,100) n;
INSERT INTO news_clusters (id,anchor_report_id) VALUES ('admit-story','admit-report-1');
INSERT INTO news_cluster_reports (cluster_id,report_id)
SELECT 'admit-story',id FROM feed_reports WHERE id LIKE 'admit-report-%' ORDER BY id;
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
VALUES ('admit-report-last','https://example.org/admit-last','admit-b','Publisher B',
        'Wildfire emergency near Ridge City report number 101','Fixture.',now(),'world');
INSERT INTO news_cluster_reports (cluster_id,report_id) VALUES ('admit-story','admit-report-last');
INSERT INTO articles (id,revision,content)
SELECT 'admit-story',1,content || '{"id":"admit-story"}'::jsonb FROM articles WHERE id LIKE 'news-%' LIMIT 1;
INSERT INTO news_drafts (article_id,cluster_id,evidence_at,content,evidence)
SELECT 'admit-story','admit-story',now(),content || '{"id":"admit-story"}'::jsonb,evidence FROM news_drafts WHERE article_id LIKE 'news-%' LIMIT 1;
SQL
publish | jq -e '.liveUpdated == 0'
publish | jq -e '.liveUpdated == 1'
db -Atc "SELECT jsonb_array_length(content->'updates') FROM live_events WHERE content->'relatedArticleIds' @> '[\"admit-story\"]'::jsonb" | grep -qx 101

# Expiring one source must retain other recent corroboration and candidates.
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,discovered_at,section) VALUES
 ('aging-old','https://example.org/aging-old','aging','Publisher A','Wildfire emergency old','Fixture.',now()-interval '25 hours',now()-interval '25 hours','world'),
 ('aging-fresh','https://example.org/aging-fresh','aging','Publisher B','Wildfire emergency fresh report','Fixture.',now()-interval '1 hour',now()-interval '1 hour','world'),
 ('aging-new','https://example.org/aging-new','aging','Publisher C','New evacuations expand rapidly','Fixture.',now(),now(),'world');
INSERT INTO news_clusters (id,anchor_report_id) VALUES ('aging-story','aging-old');
INSERT INTO news_cluster_reports (cluster_id,report_id) VALUES ('aging-story','aging-old'),('aging-story','aging-fresh'),('aging-story','aging-new');
INSERT INTO articles (id,revision,content)
SELECT 'aging-story',1,content || '{"id":"aging-story"}'::jsonb FROM articles WHERE id LIKE 'news-%' LIMIT 1;
INSERT INTO news_drafts (article_id,cluster_id,evidence_at,content,evidence)
SELECT 'aging-story','aging-story',now(),content || '{"id":"aging-story"}'::jsonb,evidence FROM news_drafts WHERE article_id LIKE 'news-%' LIMIT 1;
INSERT INTO news_live_progress (article_id,last_sequence,publishers,live_term_at,pending_ids)
SELECT 'aging-story',sequence,
       jsonb_build_array(jsonb_build_object('name','Publisher A','at',now()-interval '25 hours'),
                         jsonb_build_object('name','Publisher B','at',now()-interval '1 hour')),
       now()-interval '1 hour', ARRAY['aging-fresh']
FROM news_cluster_reports WHERE report_id='aging-fresh';
SQL
publish | jq -e '.liveUpdated == 1'
db -Atc "SELECT jsonb_array_length(content->'updates') FROM live_events WHERE content->'relatedArticleIds' @> '[\"aging-story\"]'::jsonb" | grep -qx 2

# A full pending queue keeps newer candidates and a full event stops consuming work.
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,discovered_at,section)
SELECT 'saturation-'||n,'https://example.org/saturation-'||n,'sat','Publisher A',
       'Wildfire emergency near Ridge City report number '||n,'Fixture.',now(),
       now()-interval '2 hours'+n*interval '1 second','world' FROM generate_series(1,301) n;
INSERT INTO news_clusters (id,anchor_report_id) VALUES ('saturation-story','saturation-1');
INSERT INTO news_cluster_reports (cluster_id,report_id)
SELECT 'saturation-story','saturation-'||n FROM generate_series(1,301) n ORDER BY n;
INSERT INTO articles (id,revision,content)
SELECT 'saturation-story',1,content || '{"id":"saturation-story"}'::jsonb FROM articles WHERE id LIKE 'news-%' LIMIT 1;
INSERT INTO news_drafts (article_id,cluster_id,evidence_at,content,evidence)
SELECT 'saturation-story','saturation-story',now(),content || '{"id":"saturation-story"}'::jsonb,evidence FROM news_drafts WHERE article_id LIKE 'news-%' LIMIT 1;
SQL
for _ in 1 2 3 4; do publish >/dev/null; done
db -Atc "SELECT cardinality(pending_ids)=300 AND NOT ('saturation-1'=ANY(pending_ids)) AND 'saturation-301'=ANY(pending_ids) FROM news_live_progress WHERE article_id='saturation-story'" | grep -qx t
db <<'SQL'
UPDATE feed_reports SET discovered_at=now()-interval '25 hours' WHERE id='saturation-2';
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
VALUES ('saturation-confirm','https://example.org/saturation-confirm','sat-b','Publisher B',
        'Wildfire emergency near Ridge City report number 302','Fixture.',now(),'world');
INSERT INTO news_cluster_reports (cluster_id,report_id) VALUES ('saturation-story','saturation-confirm');
SQL
publish >/dev/null
db -Atc "SELECT saturated FROM news_live_progress WHERE article_id='saturation-story'" | grep -qx t
db -Atc "SELECT jsonb_array_length(content->'updates') FROM live_events WHERE content->'relatedArticleIds' @> '[\"saturation-story\"]'::jsonb" | grep -qx 300
db -Atc "SELECT NOT (content->'updates' @> '[{\"id\":\"saturation-2\"}]'::jsonb) AND content->'updates' @> '[{\"id\":\"saturation-confirm\"}]'::jsonb FROM live_events WHERE content->'relatedArticleIds' @> '[\"saturation-story\"]'::jsonb" | grep -qx t
cursor_before=$(db -Atc "SELECT last_sequence FROM news_live_progress WHERE article_id='saturation-story'")
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
VALUES ('saturation-later','https://example.org/saturation-later','sat-c','Publisher C',
        'Wildfire emergency near Ridge City report number 303','Fixture.',now(),'world');
INSERT INTO news_cluster_reports (cluster_id,report_id) VALUES ('saturation-story','saturation-later');
SQL
publish >/dev/null
[[ $(db -Atc "SELECT last_sequence FROM news_live_progress WHERE article_id='saturation-story'") == "$cursor_before" ]]

# Revoking a source blocks new live output even for an existing published story.
db <<'SQL'
INSERT INTO feed_reports (id,url,source_id,publisher,headline,summary,source_published_at,section)
VALUES ('private-live','https://example.org/private-live','fixture-private','Publisher P',
        'Wildfire emergency near Ridge City as officials reopen schools','Local-only fixture.',now(),'world');
INSERT INTO news_cluster_reports (cluster_id,report_id)
SELECT id,'private-live' FROM news_clusters WHERE anchor_report_id='report-a';
SQL
publish | jq -e '.liveUpdated == 0 and .articlesPublished == 0'
curl -fsS "$reader/v1/live/$event_id" |
  jq -e 'all(.updates[]; .id != "private-live")'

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
