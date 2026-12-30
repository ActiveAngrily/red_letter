#!/bin/bash
set -Eeuo pipefail
# Keep the database, API and web credentials in separate process environments.
db_pid=
children=()
shutdown() {
  trap - EXIT TERM INT
  for pid in "${children[@]}"; do kill -TERM "$pid" 2>/dev/null || true; done
  if [[ -n $db_pid ]]; then
    kill -INT "$db_pid" 2>/dev/null || true
    wait "$db_pid" || true
  fi
}
trap shutdown EXIT
trap 'exit 0' TERM INT
env -i PATH="$PATH" PGDATA="$PGDATA" POSTGRES_PASSWORD="$POSTGRES_PASSWORD" POSTGRES_DB=red_letter \
  docker-entrypoint.sh postgres -c listen_addresses=127.0.0.1 &
db_pid=$!
for i in {1..90}; do
  if pg_isready -h 127.0.0.1 -U postgres -d red_letter -q; then break; fi
  kill -0 "$db_pid"
  sleep 1
done
db_url() { printf 'postgresql://%s:%s@127.0.0.1/red_letter' "$1" "$2"; }
export DATABASE_URL="$(db_url red_letter_owner "$DB_OWNER_PASSWORD")"
BOOTSTRAP_DATABASE_URL="$(db_url postgres "$POSTGRES_PASSWORD")" red-letter migrate
reader="$(db_url red_letter_reader "$DB_READER_PASSWORD")"
publisher="$(db_url red_letter_publisher "$DB_PUBLISHER_PASSWORD")"
token="$PUBLISHER_TOKEN"
unset POSTGRES_PASSWORD DATABASE_URL DB_OWNER_PASSWORD DB_READER_PASSWORD DB_PUBLISHER_PASSWORD PUBLISHER_TOKEN
gosu nobody env DATABASE_URL="$reader" red-letter reader &
children+=($!)
gosu nobody env DATABASE_URL="$publisher" PUBLISHER_TOKEN="$token" READER_URL=http://localhost:8080 PUBLISHER_URL=http://127.0.0.1:8081 red-letter publisher &
children+=($!)
for command in scheduler newsroom-worker; do
  gosu nobody env DATABASE_URL="$publisher" red-letter "$command" &
  children+=($!)
done
web_reader=http://127.0.0.1:8080
if [[ ${RED_LETTER_PREVIEW_ENABLED:-false} == true ]]; then
  gosu nobody env DATABASE_URL="$publisher" red-letter preview-reader &
  children+=($!)
  web_reader=http://127.0.0.1:8082
fi
cd /web
env -i PATH="$PATH" NODE_ENV=production PORT=3000 HOSTNAME=0.0.0.0 READER_API_URL="$web_reader" \
  READER_MEDIA_ORIGIN="$RED_LETTER_MEDIA_BASE_URL" gosu nobody node server.js &
children+=($!)
wait -n
exit 1
