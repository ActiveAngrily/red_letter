#!/bin/bash
set -Eeuo pipefail
# Invoked only by the fixed, root-only Docker exec gateway.
[[ $(id -u) == 0 ]] || exit 1
: "${RED_LETTER_ADMIN_ACTOR:?Authenticated actor required}"
source /usr/local/lib/red-letter/service-env.sh
exec gosu redletter-admin env -i "${common_env[@]}" \
  "RED_LETTER_ADMIN_ACTOR=$RED_LETTER_ADMIN_ACTOR" \
  "RED_LETTER_ADMIN_REQUIRE_TOKEN=${RED_LETTER_ADMIN_REQUIRE_TOKEN:-0}" \
  /usr/local/bin/red-letter-service admin
