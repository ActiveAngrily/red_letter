#!/usr/bin/env bash
# Exercise the bundled image with disposable data and synthetic credentials.
set -Eeuo pipefail
image=${1:?Usage: test-runtime-isolation.sh IMAGE}
name="red-letter-isolation-$(date +%s)-$$"
cleanup() {
  docker rm -f -v "$name" >/dev/null 2>&1 || true
  docker volume rm "$name-credentials" >/dev/null 2>&1 || true
}
trap cleanup EXIT
docker run -d --name "$name" --network none \
  --mount "type=volume,src=$name-credentials,dst=/var/lib/red-letter/credentials" \
  -e POSTGRES_PASSWORD=postgres-fixture-password \
  -e DB_OWNER_PASSWORD=owner-fixture-password \
  -e DB_READER_PASSWORD=reader-fixture-password \
  -e DB_PUBLISHER_PASSWORD=publisher-fixture-password \
  -e PUBLISHER_TOKEN=fixture-publisher-token-at-least-thirty-two-characters \
  -e RED_LETTER_ENVIRONMENT=production \
  -e RED_LETTER_NEWSROOM_MODE=shadow -e RED_LETTER_POLL_PAUSED=true \
  -e RED_LETTER_EMBEDDING_PAUSED=true -e RED_LETTER_MODEL_PAUSED=true \
  -e RED_LETTER_MEDIA_BASE_URL=https://example.test "$image" >/dev/null
for _ in $(seq 1 120); do
  if docker exec "$name" red-letter probe http://127.0.0.1:8080/ready >/dev/null 2>&1; then break; fi
  if [[ $(docker inspect -f '{{.State.Running}}' "$name") != true ]]; then
    docker logs "$name" >&2
    exit 1
  fi
  sleep 1
done
docker exec "$name" red-letter probe http://127.0.0.1:8080/ready
docker exec "$name" red-letter probe http://127.0.0.1:8081/ready
# Neither TCP nor a local socket may authenticate an unprivileged process as postgres.
for host in 127.0.0.1 /var/run/postgresql; do
  if docker exec --user redletter-reader "$name" psql -w -h "$host" -U postgres -d red_letter -c 'SELECT 1' >/dev/null 2>&1; then
    echo "Unexpected passwordless postgres access via $host" >&2
    exit 1
  fi
done
# Each application role must authenticate with its own password file.
for role in reader publisher worker scheduler admin; do
  docker exec --user "redletter-$role" "$name" bash -c '
    IFS= read -r password < "/var/lib/red-letter/credentials/database/$1"
    PGPASSWORD="$password" psql -w -h 127.0.0.1 -U "red_letter_$1" -d red_letter -Atqc "SELECT 1" | grep -qx 1
  ' _ "$role"
done
for role in reader publisher scheduler; do
  if docker exec --user "redletter-$role" "$name" test -r /var/lib/red-letter/credentials/models; then
    echo "Unexpected model store access for $role" >&2
    exit 1
  fi
done
docker exec --user redletter-scheduler "$name" bash -c '
  IFS= read -r password < /var/lib/red-letter/credentials/database/scheduler
  PGPASSWORD="$password" psql -w -v ON_ERROR_STOP=1 -h 127.0.0.1 -U red_letter_scheduler -d red_letter -q <<SQL
BEGIN;
SELECT id FROM source_snapshots LIMIT 1 FOR SHARE;
SELECT id FROM source_snapshot_images LIMIT 1 FOR SHARE;
SELECT id FROM media_assets LIMIT 1 FOR SHARE;
SELECT id FROM newsroom_drafts LIMIT 1 FOR SHARE;
SELECT id FROM newsroom_reviews LIMIT 1 FOR SHARE;
ROLLBACK;
SQL
' >/dev/null
if docker exec --user redletter-worker "$name" test -w /var/lib/red-letter/credentials/models; then
  echo 'Worker can modify the credential store' >&2
  exit 1
fi
response=$(printf '%s' '{"action":"whoami"}' | docker exec -i \
  -e RED_LETTER_ADMIN_ACTOR=fixture-owner -e RED_LETTER_ADMIN_REQUIRE_TOKEN=0 \
  "$name" /usr/local/bin/red-letter-admin-entry)
python3 -c 'import json,sys; r=json.load(sys.stdin); assert r["ok"] and r["data"]["role"]=="administrator", r' <<<"$response"
response=$(printf '%s' '{"action":"analytics_status","hours":24}' | docker exec -i \
  -e RED_LETTER_ADMIN_ACTOR=fixture-owner -e RED_LETTER_ADMIN_REQUIRE_TOKEN=0 \
  "$name" /usr/local/bin/red-letter-admin-entry)
python3 -c 'import json,sys; r=json.load(sys.stdin); assert r["ok"] and "models" in r["data"], r' <<<"$response"
response=$(printf '%s' '{"action":"analytics_dump","hours":168}' | docker exec -i \
  -e RED_LETTER_ADMIN_ACTOR=fixture-owner -e RED_LETTER_ADMIN_REQUIRE_TOKEN=0 \
  "$name" /usr/local/bin/red-letter-admin-entry)
python3 -c 'import json,sys
reply=json.load(sys.stdin)
assert reply["ok"], reply
report=reply["data"]
assert report["windowHours"]==168 and len(report["timeline"])==168
assert report["database"]["invalid_indexes"]==0
assert isinstance(report["issues"],list)' <<<"$response"
echo 'Runtime isolation passed: authentication, service roles, credential permissions and admin gateway.'
