#!/usr/bin/env bash
# Boot the exact release image twice in an isolated network and disposable storage.
set -Eeuo pipefail
cd "$(dirname "$0")/.."
image=${1:?Usage: test-release-image.sh red-letter:COMMIT}
scratch=$(mktemp -d)
chmod 700 "$scratch"
container="red-letter-release-test-$(date +%s)-$$"
cleanup() {
  docker rm -f -v "$container" >/dev/null 2>&1 || true
  docker volume rm "$container-credentials" >/dev/null 2>&1 || true
  rm -rf "$scratch"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

umask 077
docker run --rm --network none --entrypoint red-letter "$image" init-env > "$scratch/.env.production"
cp compose.production.yaml "$scratch/compose.production.yaml"
cp backend/config/feeds/production.json "$scratch/feeds.production.json"
RED_LETTER_IMAGE="$image" docker compose --env-file "$scratch/.env.production" \
  -f "$scratch/compose.production.yaml" config --quiet

docker run -d --network none --name "$container" --env-file "$scratch/.env.production" \
  -e RED_LETTER_FEED_REGISTRY=/etc/red-letter/feeds.json \
  -e RED_LETTER_MEDIA_BASE_URL=https://redletter.page -e RED_LETTER_ENVIRONMENT=production \
  -e RED_LETTER_NEWSROOM_MODE=shadow -e RED_LETTER_POLL_PAUSED=true \
  -e RED_LETTER_EMBEDDING_PAUSED=true -e RED_LETTER_MODEL_PAUSED=true \
  -e RED_LETTER_PREVIEW_ENABLED=false \
  --mount "type=volume,src=$container-credentials,dst=/var/lib/red-letter/credentials" \
  --mount "type=bind,src=$PWD/backend/config/feeds/production.json,dst=/etc/red-letter/feeds.json,readonly" \
  "$image" >/dev/null

wait_ready() {
  local i
  for ((i=0; i<180; i++)); do
    if [[ $(docker inspect -f '{{.State.Running}}' "$container") != true ]]; then
      echo "Release test container exited before becoming ready" >&2
      return 1
    fi
    if docker exec "$container" red-letter probe http://127.0.0.1:8080/ready >/dev/null 2>&1 &&
       docker exec "$container" red-letter probe http://127.0.0.1:8081/ready >/dev/null 2>&1 &&
       docker exec "$container" node -e "fetch('http://127.0.0.1:3000/about').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))" >/dev/null 2>&1 &&
       docker exec "$container" sh -c 'PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U postgres -d red_letter -Atqc "SELECT count(*) FROM schema_migrations" | grep -Eq "^[1-9][0-9]*$"' >/dev/null 2>&1; then
      return 0
    fi
    sleep 1
  done
  echo "Release test container did not become ready" >&2
  return 1
}
wait_ready
docker restart "$container" >/dev/null
wait_ready
echo "Exact image passed isolated boot, database migration, reader and restart checks."
