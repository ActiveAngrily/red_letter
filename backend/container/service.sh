#!/bin/bash
set -Eeuo pipefail
role=${1:?Service required}
case "$role" in
  reader) db_role=red_letter_reader; password_file=reader; command=(reader) ;;
  publisher) db_role=red_letter_publisher; password_file=publisher; command=(publisher) ;;
  worker) db_role=red_letter_worker; password_file=worker; command=(newsroom-worker) ;;
  scheduler) db_role=red_letter_scheduler; password_file=scheduler; command=(scheduler) ;;
  admin) db_role=red_letter_admin; password_file=admin; command=(admin-api) ;;
  preview) db_role=red_letter_publisher; password_file=publisher; command=(preview-reader) ;;
  *) exit 2 ;;
esac
IFS= read -r password < "/var/lib/red-letter/credentials/database/$password_file"
export DATABASE_URL="postgresql://$db_role:$password@127.0.0.1/red_letter"
unset password
if [[ $role == publisher ]]; then
  IFS= read -r PUBLISHER_TOKEN < /var/lib/red-letter/credentials/database/publisher-token
  export PUBLISHER_TOKEN READER_URL=http://127.0.0.1:8080 PUBLISHER_URL=http://127.0.0.1:8081
fi
case "$role" in
  worker|admin)
    export RED_LETTER_CREDENTIAL_STORE=/var/lib/red-letter/credentials/models ;;
esac
exec red-letter "${command[@]}"
