#!/usr/bin/env bash
# Prints the digest of the menu runtime's build inputs as 64 lower-case hex digits and a newline: the SHA-256
# (Secure Hash Algorithm 256) of the line
#   jq -cS '[.menu_runtime.libbluray, .menu_runtime.freetype, .menu_runtime.runner, .menu_runtime.apt]'
# prints for the manifest, followed by each of build.sh, RepackJar.java, menu-drive.c, jvmprep.c and jvmprep.h, in
# that order, written as its name and a line feed, its length in bytes as decimal digits and a line feed, then its
# bytes. So the two source pins, the runner label, the apt pins, the build script, the repack program and the
# driver's code are the inputs, and a change to any one of them changes the digest, which un-verifies a recorded
# build; since each file carries its name and length, bytes moved from one file into the next change it too. The
# manifest's other parts (the built hashes, the FFmpeg block, MKVToolNix, the models) are not inputs, and neither are
# the test programs' sources under test/, which build.sh builds but which are never shipped.
# The digest must be the same on Linux, macOS and Windows (Git Bash): .gitattributes keeps packaging/** at LF on every
# checkout, and jq's output goes through tr -d '\r', since jq on Windows ends its lines with CRLF.
# MANIFEST names the manifest (default packaging/tools.json); SOURCES names the folder that holds the five files
# (default this script's own folder), which exists so that the self-test can use made-up files.
# Works with GNU sha256sum or with shasum -a 256.
# Exit 0 with the digest printed, 1 on any failure (with what failed on stderr), 2 on a usage error.
# Usage: bash packaging/menu-runtime/inputs-digest.sh
set -euo pipefail
[ "$#" -eq 0 ] || { echo "usage: bash packaging/menu-runtime/inputs-digest.sh" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
manifest="${MANIFEST:-$here/../tools.json}"
sources="${SOURCES:-$here}"

fail() { echo "inputs-digest: $*" >&2; exit 1; }

command -v jq >/dev/null 2>&1 || fail "jq is not on PATH"
[ -f "$manifest" ] || fail "the manifest $manifest is not a file"
for name in build.sh RepackJar.java menu-drive.c jvmprep.c jvmprep.h; do
  [ -f "$sources/$name" ] || fail "the file $sources/$name is not a file"
done

if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum; }
elif command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256; }
else
  fail "neither sha256sum nor shasum is on PATH"
fi

# Every input must be present and not null: a missing or null value would make jq print null and hash a manifest
# that names no build. jq's own message, for a manifest that is not JSON, stays above the line of fail.
jq -e '.menu_runtime | [.libbluray, .freetype, .runner, .apt] | all(. != null)' \
  "$manifest" >/dev/null \
  || fail "the manifest $manifest lacks one of menu_runtime.libbluray, freetype, runner or apt"

inputs="$(jq -cS '[.menu_runtime.libbluray, .menu_runtime.freetype, .menu_runtime.runner, .menu_runtime.apt]' \
  "$manifest" | tr -d '\r')" || fail "jq could not read $manifest"
# Each file's length in bytes, read before anything is hashed. wc pads its number with spaces on some systems.
lengths=()
for name in build.sh RepackJar.java menu-drive.c jvmprep.c jvmprep.h; do
  length="$(wc -c < "$sources/$name" | tr -d ' \r')" || fail "cannot read the length of $sources/$name"
  case "$length" in
    '' | *[!0-9]*) fail "wc printed '$length' for $sources/$name, not a length" ;;
  esac
  lengths+=("$length")
done
# The command substitution drops jq's newline; it is put back, so the hashed bytes are jq's line as jq prints it.
line="$( { printf '%s\n' "$inputs"
  i=0
  for name in build.sh RepackJar.java menu-drive.c jvmprep.c jvmprep.h; do
    printf '%s\n%s\n' "$name" "${lengths[$i]}"
    cat "$sources/$name" || exit 1
    i=$((i + 1))
  done
} | sha256 | tr -d '\r')" || fail "hashing failed"
digest="${line%% *}"
case "$digest" in
  *[!0-9a-f]*) fail "the hash tool printed '$line', not a digest" ;;
esac
[ "${#digest}" -eq 64 ] || fail "the hash tool printed '$line', not a 64-digit digest"
printf '%s\n' "$digest"
