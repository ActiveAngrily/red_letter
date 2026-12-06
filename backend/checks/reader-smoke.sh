#!/usr/bin/env bash
# Verify the public reader from outside the Compose network. Requires curl and jq.
set -euo pipefail

real=false
if [[ ${1:-} == --real ]]; then
  real=true
  shift
fi
if (( $# > 1 )); then
  echo "Usage: $0 [--real] [http://127.0.0.1:8080]" >&2
  exit 2
fi
base=${1:-http://127.0.0.1:8080}
base=${base%/}
response_file=$(mktemp)
trap 'rm -f "$response_file"' EXIT

fail() {
  echo "Reader smoke failed: $*" >&2
  exit 1
}

request() {
  local path=$1 expected=${2:-200} status
  status=$(curl -sS --max-time 15 -o "$response_file" -w '%{http_code}' "$base$path")
  if [[ $status != "$expected" ]]; then
    fail "$path returned HTTP $status (expected $expected)"
  fi
  cat "$response_file"
}

check_json() {
  local description=$1 body=$2 expression=$3
  shift 3
  if ! jq -e "$@" "$expression" >/dev/null <<< "$body"; then
    fail "$description"
  fi
}

check_source='
  def source:
    (.publisher | type == "string" and length > 0)
    and (.url | type == "string" and test("^https?://[^/[:space:]]+"));
'
non_fixture='
  def non_fixture:
    (.id | startswith("demo-") | not)
    and all(.sources[]; (.id != "demo-source")
      and (.url | test("^https?://(www\\.)?example\\.(org|com|net)([/:]|$)"; "i") | not));
'

ready=$(request /ready)
check_json "readiness reports ready" "$ready" '.status == "ready"'
edition=$(request /v1/editions/current)
check_json "current edition needs a lead and all section arrays" "$edition" '
  . as $edition | (.id | type == "string" and length > 0)
  and (.scheduledAt | type == "string" and test("T(00|12):00:00Z$"))
  and (.publishedAt | type == "string" and length > 0)
  and (.isDelayed | type == "boolean")
  and (.groupsBySection.frontpage | type == "array" and length > 0)
  and all(["frontpage","world","india","politics","business","tech","sports","culture"][];
    . as $key | $edition.groupsBySection[$key] | type == "array")
'
edition_id=$(jq -r '.id' <<< "$edition")

for section in world india politics business tech sports culture; do
  section_view=$(request "/v1/sections/$section")
  check_json "$section metadata differs from the current edition" "$section_view" '
    .id == $edition_id and .section == $section
  ' --arg edition_id "$edition_id" --arg section "$section"
  expected_groups=$(jq -cS --arg section "$section" '.groupsBySection[$section]' <<< "$edition")
  section_groups=$(jq -cS '.groups' <<< "$section_view")
  [[ $section_groups == "$expected_groups" ]] || fail "$section layout differs from the current edition"
done

article_ids=$(jq -r '[.groupsBySection[][] | .articles[].id] | unique[]' <<< "$edition")
article_count=0
live_ids=
while IFS= read -r article_id; do
  [[ $article_id =~ ^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$ ]] || fail 'edition contains an invalid article ID'
  article=$(request "/v1/articles/$article_id")
  check_json "article $article_id has incomplete details or sources" "$article" "$check_source"'
    .id == $article_id and (.headline | type == "string" and length > 0)
    and (.bodyMarkdown | type == "string" and length > 0)
    and (.sources | type == "array" and length > 0 and all(.[]; source))
  ' --arg article_id "$article_id"
  if $real; then
    check_json "article $article_id uses fictional data" "$article" "$non_fixture non_fixture"
  fi
  live_id=$(jq -r '.relatedLiveId // empty' <<< "$article")
  [[ -z $live_id ]] || live_ids+="${live_id}"$'\n'
  article_count=$((article_count + 1))
done <<< "$article_ids"

briefing_status=$(curl -sS --max-time 15 -o "$response_file" -w '%{http_code}' "$base/v1/catch-up")
case "$briefing_status" in
  204) ;;
  200)
    briefing=$(cat "$response_file")
    check_json "catch-up contains one to five items" "$briefing" '
      (.items | type == "array" and length >= 1 and length <= 5)
      and all(.items[]; (.headline | type == "string" and length > 0)
        and (.summary | type == "string" and length > 0))
    '
    article_targets=$(jq -r '.items[].target | select(.kind == "article") | .id' <<< "$briefing")
    if [[ -n $article_targets ]]; then
      while IFS= read -r article_id; do
        [[ $article_id =~ ^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$ ]] || fail 'catch-up contains an invalid article ID'
        article=$(request "/v1/articles/$article_id")
        check_json "catch-up article $article_id has provenance" "$article" "$check_source $non_fixture"'
          .id == $article_id and (.sources | type == "array" and length > 0 and all(.[]; source))
          and (if $real then non_fixture else true end)
        ' --arg article_id "$article_id" --argjson real "$real"
      done <<< "$article_targets"
    fi
    target_live_ids=$(jq -r '.items[].target | select(.kind == "live") | .id' <<< "$briefing")
    [[ -z $target_live_ids ]] || live_ids+="${target_live_ids}"$'\n'
    ;;
  *) fail "catch-up returned HTTP $briefing_status (expected 200 or 204)" ;;
esac

live_count=0
if [[ -n $live_ids ]]; then
  while IFS= read -r live_id; do
    [[ -n $live_id ]] || continue
    [[ $live_id =~ ^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$ ]] || fail 'reader contains an invalid live ID'
    live=$(request "/v1/live/$live_id")
    check_json "live event $live_id has a sourced timeline" "$live" "$check_source"'
      .id == $live_id and (.status == "active" or .status == "ended")
      and (.updates | type == "array" and length > 0)
      and all(.updates[]; (.sources | type == "array" and length > 0 and all(.[]; source)))
    ' --arg live_id "$live_id"
    live_count=$((live_count + 1))
  done <<< "$(sort -u <<< "$live_ids")"
fi

echo "Reader smoke passed for $edition_id ($article_count articles, $live_count live events, catch-up HTTP $briefing_status)."
