#!/usr/bin/env bash
# Runs bin/curl as the two build scripts call it, against made-up files. Needs no network: the address that nothing
# answers is never asked, and the others are file addresses.
# Usage: bash .github/actions/kept-downloads/selftest.sh
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failed=0
fail() { echo "kept downloads self-test: $1" >&2; failed=1; }
digest() { sha256sum "$1" | cut -d ' ' -f 1; }
# get <address>: the call of the two scripts, into $work/out.
get() {
  rm -f "$work/out"
  PATH="$here/bin:$PATH" MANIFEST="$work/tools.json" LAZYMKV_DOWNLOADS="$work/kept" \
    curl --fail --location --silent --show-error --retry 3 --output "$work/out" "$1" > "$work/log" 2>&1
}

mkdir "$work/kept"
echo 'the pinned file' > "$work/good"
echo 'a file of another address' > "$work/other"
sha256="$(digest "$work/good")"
dead=http://127.0.0.1:9/good.tar.xz
live="file://$work/good"
jq -n --arg dead "$dead" --arg live "$live" --arg sha256 "$sha256" --arg other "$(digest "$work/other")" \
  '{ a: { source: { url: $dead, sha256: $sha256 } }, b: [{ url: $live, sha256: $sha256 }],
     c: { url: "x:", sha256: $other } }' \
  > "$work/tools.json"

cp "$work/good" "$work/kept/$sha256"
get "$dead" || fail "a dead address with a kept copy failed: $(cat "$work/log")"
cmp -s "$work/good" "$work/out" || fail "the kept copy was not handed over"
grep -qF "taking the kept copy of $dead" "$work/log" || fail "the log does not name the kept copy"

echo 'spoiled' > "$work/kept/$sha256"
get "$live" || fail "a spoiled copy stopped the download: $(cat "$work/log")"
cmp -s "$work/good" "$work/out" || fail "a spoiled copy was handed over"
grep -qF 'has other bytes' "$work/log" || fail "the log does not say that the copy is spoiled"

rm "$work/kept/$sha256"
get "$live" || fail "no copy stopped the download: $(cat "$work/log")"
cmp -s "$work/good" "$work/out" || fail "without a copy the address was not asked"

get "file://$work/other" || fail "an address outside the manifest failed: $(cat "$work/log")"
cmp -s "$work/other" "$work/out" || fail "an address outside the manifest gave another file"

[ "$failed" -eq 0 ] || exit 1
echo "kept downloads self-test: passed"
