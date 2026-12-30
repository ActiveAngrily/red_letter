#!/bin/bash
# Keep inference alive independently of the terminal for this Mac login.
set -eu
cd "$(dirname "$0")/../.."
models="$PWD/backend/.local-models"
python="$PWD/backend/.venv/bin/python"
test -x "$python"
test -f "$models/mini/model.onnx"
test -f "$models/editorial/model.safetensors"

start_service() {
  local label="local.redletter.staging.$1" log="$models/staging-$1.log" port="$2"
  shift 2
  if ! launchctl list "$label" >/dev/null 2>&1; then
    launchctl submit -l "$label" -o "$log" -e "$log" -- "$python" -u \
      "$PWD/backend/checks/local-models.py" "$models" "$port" "$@"
  fi
  for attempt in {1..30}; do
    if nc -z 127.0.0.1 "$port"; then return 0; fi
    sleep 1
  done
  echo "Could not start $label. See $log" >&2
  exit 1
}

start_service embeddings 18624 --embedding-only
start_service editorial 18627
