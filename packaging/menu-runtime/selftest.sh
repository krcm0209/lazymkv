#!/usr/bin/env bash
# The menu runtime's self-test: checks the menu_runtime block of the tool manifest, the pins from which CI builds
# the menu driver and the two Java archives of libbluray. The block must name each source's version, address and
# SHA-256 (Secure Hash Algorithm 256) value consistently, pin the build machine and its packages, and record the
# built files either all or not at all. The four cross-compiler packages (the C compiler, the linker tools and the
# two Windows header and runtime packages) must be pinned to exactly the versions the FFmpeg build pins, so that
# both builds use one compiler; the self-test fails when the two blocks disagree on any of them.
# Each case is one jq program over the manifest that prints nothing when the case holds and one line naming what is
# wrong, with the value found, when it does not. The last seven cases run inputs-digest.sh over a temporary folder
# of five made-up files and a copy of the manifest: the digest is stable, moves when any of the five files or the
# apt pins change, stays put when the recorded built hashes or the FFmpeg version change, and the script fails when a
# file or a pinned value is missing. The self-test stops at the first failing case. It needs only bash, jq and a
# SHA-256 tool (sha256sum or shasum), the last of which the digest script uses.
# MANIFEST names the manifest (default packaging/tools.json, found from this script's own folder).
# Prints "menu-runtime self-test: 12 passed" and exits 0 when every case passes; else prints
# "menu-runtime self-test: case <n> failed: <what is wrong>" on stderr and exits 1.
# Usage: bash packaging/menu-runtime/selftest.sh
set -euo pipefail
[ "$#" -eq 0 ] || { echo "usage: bash packaging/menu-runtime/selftest.sh" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
manifest="${MANIFEST:-$here/../tools.json}"

command -v jq >/dev/null 2>&1 || { echo "menu-runtime self-test: jq is not on PATH" >&2; exit 2; }
[ -f "$manifest" ] || { echo "menu-runtime self-test: the manifest $manifest is not a file" >&2; exit 2; }

passed=0
# check <jq program>: the program prints nothing when the case holds, else one line saying what is wrong.
check() {
  local problem
  # A missing menu_runtime block makes the programs below fail with a null error; say that plainly.
  if ! jq -e '.menu_runtime | type == "object"' "$manifest" >/dev/null 2>&1; then
    problem="the manifest has no menu_runtime block"
  else
    problem="$(jq -r "$1" "$manifest" | tr -d '\r')"
  fi
  if [ -n "$problem" ]; then
    echo "menu-runtime self-test: case $((passed + 1)) failed: $problem" >&2
    exit 1
  fi
  passed=$((passed + 1))
}

# 1. Each source's address ends with its name and version; each SHA-256 value is 64 lower-case hex digits.
check '
  .menu_runtime as $m
  | ( ($m.libbluray.url | endswith("libbluray-" + $m.libbluray.version + ".tar.xz")) as $a
    | ($m.freetype.url | endswith("freetype-" + $m.freetype.version + ".tar.xz")) as $b
    | if $a | not then "libbluray.url is \($m.libbluray.url), which does not end with libbluray-\($m.libbluray.version).tar.xz"
      elif $b | not then "freetype.url is \($m.freetype.url), which does not end with freetype-\($m.freetype.version).tar.xz"
      else empty end ),
    ( ["libbluray", "freetype"][] as $k
      | $m[$k].sha256
      | select((type == "string" and test("^[0-9a-f]{64}$")) | not)
      | "\($k).sha256 is \(tojson), not 64 lower-case hex digits" )'

# 2. The runner is the one the FFmpeg build uses; every package entry is name=version and no package is listed twice.
check '
  .menu_runtime as $m
  | ( if $m.runner == "ubuntu-24.04" then empty else "runner is \($m.runner | tojson), not \"ubuntu-24.04\"" end ),
    ( $m.apt[] | select((type == "string" and test("^[^=[:space:]]+=[^=[:space:]]+$")) | not)
      | "the apt entry \(tojson) is not of the form name=version" ),
    ( [$m.apt[] | strings | split("=")[0]] | group_by(.)[] | select(length > 1)
      | "the apt package \(.[0]) is listed \(length) times" )'

# 3. The four cross-compiler pins are the FFmpeg build's own, string for string.
check '
  .ffmpeg.apt as $f | .menu_runtime.apt as $m
  | ["gcc-mingw-w64-x86-64-win32", "binutils-mingw-w64-x86-64", "mingw-w64-x86-64-dev", "mingw-w64-common"][] as $n
  | ([$f[] | select(startswith($n + "="))] | first) as $want
  | ([$m[] | select(startswith($n + "="))] | first) as $got
  | select($got != $want)
  | "the cross-compiler pin for \($n) is \($got | tojson) in menu_runtime.apt but \($want | tojson) in ffmpeg.apt"'

# 4. The two OpenJDK packages are pinned to the same version.
check '
  [.menu_runtime.apt[] | select(startswith("openjdk-17-jdk-headless=") or startswith("openjdk-17-jre-headless="))]
  | if length != 2 then "expected the entries openjdk-17-jdk-headless and openjdk-17-jre-headless, found \(tojson)"
    elif (map(split("=")[1]) | unique | length) != 1 then "the openjdk-17 entries differ in version: \(tojson)"
    else empty end'

# 5. built.files names exactly the three built files, each null or a SHA-256 value, and all three null or none.
check '
  .menu_runtime as $m
  | ["menu-drive.exe", "java/libbluray-j2se-\($m.libbluray.version).jar",
     "java/libbluray-awt-j2se-\($m.libbluray.version).jar"] as $want
  | ($m.built.files // {}) as $files
  | if ($files | keys | sort) != ($want | sort)
    then "built.files has the keys \($files | keys | tojson), expected \($want | sort | tojson)"
    elif [$files[] | select(. != null and ((type == "string" and test("^[0-9a-f]{64}$")) | not))] | length > 0
    then "built.files holds a value that is neither null nor 64 lower-case hex digits: \($files | tojson)"
    elif ([$files[] | select(. == null)] | length) as $n | $n != 0 and $n != 3
    then "built.files has \([$files[] | select(. == null)] | length) of 3 values null; all or none must be: \($files | tojson)"
    else empty end'

# The digest cases. They run inputs-digest.sh with SOURCES naming a temporary folder that holds five made-up files and
# with MANIFEST naming a copy of the manifest, so the real files are never touched. Each case that changes something
# starts from a fresh copy of the folder and of the manifest.
digest_script="$here/inputs-digest.sh"
digest_files="build.sh RepackJar.java menu-drive.c jvmprep.c jvmprep.h"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

fail_case() {
  echo "menu-runtime self-test: case $((passed + 1)) failed: $*" >&2
  exit 1
}

# fresh_inputs: makes the folder $work/src with the five files and the manifest copy $work/tools.json anew.
fresh_inputs() {
  local f
  rm -rf "$work/src"
  mkdir "$work/src"
  for f in $digest_files; do
    printf 'made-up contents of %s\n' "$f" > "$work/src/$f"
  done
  cp "$manifest" "$work/tools.json"
}

# run_digest: runs the digest script over $work/src and $work/tools.json; its output is in $digest_out and its exit
# status in $digest_status.
run_digest() {
  digest_status=0
  SOURCES="$work/src" MANIFEST="$work/tools.json" bash "$digest_script" >"$work/out" 2>&1 || digest_status=$?
  digest_out="$(tr -d '\r' < "$work/out")"
}

# edit_manifest <jq program>: rewrites the manifest copy with the program.
edit_manifest() {
  jq "$1" "$work/tools.json" > "$work/tools.new" || fail_case "jq could not apply: $1"
  mv "$work/tools.new" "$work/tools.json"
}

# digest_ok: runs the script and requires exit 0 and 64 lower-case hex digits; leaves them in $digest.
digest_ok() {
  run_digest
  [ "$digest_status" -eq 0 ] || fail_case "inputs-digest.sh exited $digest_status: $digest_out"
  case "$digest_out" in
    *[!0-9a-f]*) fail_case "inputs-digest.sh printed '$digest_out', not 64 lower-case hex digits" ;;
  esac
  [ "${#digest_out}" -eq 64 ] || fail_case "inputs-digest.sh printed '$digest_out', not 64 lower-case hex digits"
  digest="$digest_out"
}

# 6. Two runs print the same 64 lower-case hex digits.
fresh_inputs
digest_ok; first="$digest"
digest_ok
[ "$digest" = "$first" ] || fail_case "two runs printed $first and then $digest"
passed=$((passed + 1))
base="$first"

# 7. One byte appended to each of the five files in turn changes the digest each time.
for f in $digest_files; do
  fresh_inputs
  printf 'x' >> "$work/src/$f"
  digest_ok
  [ "$digest" != "$base" ] || fail_case "a byte appended to $f did not change the digest $base"
done
passed=$((passed + 1))

# 8. A changed menu_runtime.apt entry changes the digest.
fresh_inputs
edit_manifest '.menu_runtime.apt[0] += "-changed"'
digest_ok
[ "$digest" != "$base" ] || fail_case "a changed menu_runtime.apt entry did not change the digest $base"
passed=$((passed + 1))

# 9. A changed menu_runtime.built.files value does not change the digest.
fresh_inputs
edit_manifest '.menu_runtime.built.files |= with_entries(.value = "0000000000000000000000000000000000000000000000000000000000000000")'
digest_ok
[ "$digest" = "$base" ] || fail_case "a changed menu_runtime.built.files value moved the digest from $base to $digest"
passed=$((passed + 1))

# 10. A changed ffmpeg.version does not change the digest.
fresh_inputs
edit_manifest '.ffmpeg.version += "-changed"'
digest_ok
[ "$digest" = "$base" ] || fail_case "a changed ffmpeg.version moved the digest from $base to $digest"
passed=$((passed + 1))

# 11. A missing file makes the script exit 1 and name the file.
fresh_inputs
rm "$work/src/jvmprep.h"
run_digest
[ "$digest_status" -eq 1 ] || fail_case "with jvmprep.h missing the script exited $digest_status, not 1: $digest_out"
case "$digest_out" in
  *"jvmprep.h"*) ;;
  *) fail_case "with jvmprep.h missing the script's message does not name it: $digest_out" ;;
esac
passed=$((passed + 1))

# 12. A manifest without menu_runtime.freetype, or with that value null, makes the script exit 1.
fresh_inputs
edit_manifest 'del(.menu_runtime.freetype)'
run_digest
[ "$digest_status" -eq 1 ] || fail_case "without menu_runtime.freetype the script exited $digest_status, not 1: $digest_out"
fresh_inputs
edit_manifest '.menu_runtime.freetype = null'
run_digest
[ "$digest_status" -eq 1 ] || fail_case "with menu_runtime.freetype null the script exited $digest_status, not 1: $digest_out"
passed=$((passed + 1))

echo "menu-runtime self-test: $passed passed"
