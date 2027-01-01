#!/bin/bash
set -Eeuo pipefail
# Root provisions role credentials, then each service runs with its own UID.
base=/var/lib/red-letter/credentials
case "${RED_LETTER_ENVIRONMENT:-development}" in
  production|staging)
    mountpoint -q "$base" || { echo "A persistent credential volume is required." >&2; exit 1; } ;;
esac
install -d -o root -g root -m 0711 "$base" "$base/database"
install -d -o redletter-admin -g redletter-model -m 2750 "$base/models"
# Existing volumes were written by the former shared UID. Preserve their files
# while granting the dedicated media writers access to their directories.
install -d -o root -g redletter-media -m 2775 /var/lib/red-letter/media
find /var/lib/red-letter/media -type d -exec chgrp redletter-media {} + -exec chmod g+rwx,g+s {} +
# Create once on the persistent credential volume. Never print file contents.
python3 - "$base/database" <<'PY'
import os, secrets, sys
base = sys.argv[1]
for role in ("worker", "scheduler", "admin"):
    path = os.path.join(base, role)
    try:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o400)
    except FileExistsError:
        continue
    with os.fdopen(fd, "w") as f:
        f.write(secrets.token_hex(32) + "\n")
        f.flush()
        os.fsync(f.fileno())
PY
store_existing_password() {
  local file=$1 value=$2 group=$3
  if [[ -f "$base/database/$file" ]]; then
    [[ $(<"$base/database/$file") == "$value" ]] || {
      echo "Stored $file credential differs from configured credential; use the coordinated rotation procedure." >&2
      exit 1
    }
  else
    (umask 077; printf '%s\n' "$value" > "$base/database/$file")
  fi
  chown root:"$group" "$base/database/$file"
  chmod 0440 "$base/database/$file"
}
store_existing_password reader "${DB_READER_PASSWORD:?}" redletter-reader
store_existing_password publisher "${DB_PUBLISHER_PASSWORD:?}" redletter-publisher
store_existing_password publisher-token "${PUBLISHER_TOKEN:?}" redletter-publisher
for role in worker scheduler admin; do
  chown root:"redletter-$role" "$base/database/$role"
  chmod 0440 "$base/database/$role"
done
IFS= read -r DB_WORKER_PASSWORD < "$base/database/worker"
IFS= read -r DB_SCHEDULER_PASSWORD < "$base/database/scheduler"
IFS= read -r DB_ADMIN_PASSWORD < "$base/database/admin"
export DB_WORKER_PASSWORD DB_SCHEDULER_PASSWORD DB_ADMIN_PASSWORD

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
(
  pg_password=$POSTGRES_PASSWORD
  pg_data=$PGDATA
  for name in $(compgen -e); do
    case "$name" in PATH) ;; *) unset "$name" 2>/dev/null || true ;; esac
  done
  export POSTGRES_PASSWORD="$pg_password" PGDATA="$pg_data" POSTGRES_DB=red_letter
  unset pg_password pg_data
  exec docker-entrypoint.sh postgres -c listen_addresses=127.0.0.1 \
    -c hba_file=/usr/local/lib/red-letter/pg_hba.conf -c password_encryption=scram-sha-256
) &
db_pid=$!
for i in {1..90}; do
  if pg_isready -h 127.0.0.1 -U postgres -d red_letter -q; then break; fi
  kill -0 "$db_pid"
  sleep 1
done
export DATABASE_URL="postgresql://red_letter_owner:$DB_OWNER_PASSWORD@127.0.0.1/red_letter"
RED_LETTER_CREDENTIAL_STORE="$base/models" \
  BOOTSTRAP_DATABASE_URL="postgresql://postgres:$POSTGRES_PASSWORD@127.0.0.1/red_letter" red-letter migrate
RED_LETTER_CREDENTIAL_STORE="$base/models" red-letter secret-store-migrate
unset DATABASE_URL POSTGRES_PASSWORD DB_OWNER_PASSWORD DB_READER_PASSWORD DB_PUBLISHER_PASSWORD \
  DB_WORKER_PASSWORD DB_SCHEDULER_PASSWORD DB_ADMIN_PASSWORD PUBLISHER_TOKEN
source /usr/local/lib/red-letter/service-env.sh
launch() {
  local user=$1 role=$2
  gosu "$user" env -i "${common_env[@]}" /usr/local/bin/red-letter-service "$role" &
  children+=($!)
}
launch redletter-reader reader
launch redletter-publisher publisher
launch redletter-worker worker
launch redletter-scheduler scheduler
web_reader=http://127.0.0.1:8080
if [[ ${RED_LETTER_PREVIEW_ENABLED:-false} == true ]]; then
  launch redletter-publisher preview
  web_reader=http://127.0.0.1:8082
fi
cd /web
gosu redletter-web env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/nonexistent NODE_ENV=production PORT=3000 \
  HOSTNAME=0.0.0.0 READER_API_URL="$web_reader" READER_MEDIA_ORIGIN="$RED_LETTER_MEDIA_BASE_URL" node server.js &
children+=($!)
wait -n
exit 1
