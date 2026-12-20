#!/usr/bin/env bash
# The menu runtime's self-test: checks the menu_runtime block of the tool manifest, the pins from which CI builds
# the menu driver and the two Java archives of libbluray. The block must name each source's version, address and
# SHA-256 (Secure Hash Algorithm 256) value consistently, pin the build machine and its packages, and record the
# built files either all or not at all. The four cross-compiler packages (the C compiler, the linker tools and the
# two Windows header and runtime packages) must be pinned to exactly the versions the FFmpeg build pins, so that
# both builds use one compiler; the self-test fails when the two blocks disagree on any of them or when the FFmpeg
# block does not pin one of them.
# Each case is one jq program over the manifest that prints nothing when the case holds and one line naming what is
# wrong, with the value found, when it does not. The next seven cases run inputs-digest.sh over a temporary folder
# of five made-up files and a copy of the manifest: the digest is stable, moves when any of the five files or the
# apt pins change, stays put when the recorded built hashes or the FFmpeg version change, and the script fails when a
# file or a pinned value is missing. The last six cases run RepackJar.java, the program that repacks a Java archive
# so that its bytes depend on its entries and one date alone: two archives made from the same files in another order
# and at other times repack to the same bytes, a date two seconds later gives other bytes, the entries come out in the
# fixed order, every file's bytes are kept, and an archive without a manifest or an output file that exists already
# is refused with the output file absent or untouched. Those six cases need a Java of version 11 or later: JAVA_HOME
# must name one that has bin/java and bin/jar, and the self-test fails with one line saying so when it does not (it
# looks for no Java elsewhere). The self-test stops at the first failing case. Besides bash and jq it needs a
# SHA-256 tool (sha256sum or shasum), which the digest script uses, and unzip, cmp and sort.
# MANIFEST names the manifest (default packaging/tools.json, found from this script's own folder).
# Prints "menu-runtime self-test: 18 passed" and exits 0 when every case passes; else prints
# "menu-runtime self-test: case <n> failed: <what is wrong>" on stderr and exits 1.
# Usage: bash packaging/menu-runtime/selftest.sh
set -euo pipefail
[ "$#" -eq 0 ] || { echo "usage: bash packaging/menu-runtime/selftest.sh" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
manifest="${MANIFEST:-$here/../tools.json}"

command -v jq >/dev/null 2>&1 || { echo "menu-runtime self-test: jq is not on PATH" >&2; exit 2; }
[ -f "$manifest" ] || { echo "menu-runtime self-test: the manifest $manifest is not a file" >&2; exit 2; }

passed=0
# check <jq program>: the program prints nothing when the case holds, else one line saying what is wrong. The programs
# below are in single quotes on purpose: their $names are jq's, not the shell's, so each call tells shellcheck so.
check() {
  local problem
  # A missing menu_runtime block makes the programs below fail with a null error; say that plainly.
  if ! jq -e '.menu_runtime | type == "object"' "$manifest" >/dev/null 2>&1; then
    problem="the manifest has no menu_runtime block"
  else
    # jq's own message, if any, stays above the line below.
    problem="$(jq -r "$1" "$manifest" | tr -d '\r')" || {
      echo "menu-runtime self-test: case $((passed + 1)) failed: jq could not run this case's program" >&2
      exit 1
    }
  fi
  if [ -n "$problem" ]; then
    echo "menu-runtime self-test: case $((passed + 1)) failed: $problem" >&2
    exit 1
  fi
  passed=$((passed + 1))
}

# 1. Each source's address ends with its name and version; each SHA-256 value is 64 lower-case hex digits.
# shellcheck disable=SC2016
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

# 2. The runner is the label ubuntu-24.04; every package entry is name=version and no package is listed twice.
# shellcheck disable=SC2016
check '
  .menu_runtime as $m
  | ( if $m.runner == "ubuntu-24.04" then empty else "runner is \($m.runner | tojson), not \"ubuntu-24.04\"" end ),
    ( $m.apt[] | select((type == "string" and test("^[^=[:space:]]+=[^=[:space:]]+$")) | not)
      | "the apt entry \(tojson) is not of the form name=version" ),
    ( [$m.apt[] | strings | split("=")[0]] | group_by(.)[] | select(length > 1)
      | "the apt package \(.[0]) is listed \(length) times" )'

# 3. The four cross-compiler pins are the FFmpeg build's own, string for string, and ffmpeg.apt pins each of them.
# shellcheck disable=SC2016
check '
  .ffmpeg.apt as $f | .menu_runtime.apt as $m
  | ["gcc-mingw-w64-x86-64-win32", "binutils-mingw-w64-x86-64", "mingw-w64-x86-64-dev", "mingw-w64-common"][] as $n
  | ([$f[] | select(startswith($n + "="))] | first) as $want
  | ([$m[] | select(startswith($n + "="))] | first) as $got
  | if $want == null then "ffmpeg.apt has no \($n) pin"
    elif $got != $want
    then "the cross-compiler pin for \($n) is \($got | tojson) in menu_runtime.apt but \($want | tojson) in ffmpeg.apt"
    else empty end'

# 4. The two OpenJDK packages are pinned to the same version.
# shellcheck disable=SC2016
check '
  [.menu_runtime.apt[] | select(startswith("openjdk-17-jdk-headless=") or startswith("openjdk-17-jre-headless="))]
  | if length != 2 then "expected the entries openjdk-17-jdk-headless and openjdk-17-jre-headless, found \(tojson)"
    elif (map(split("=")[1]) | unique | length) != 1 then "the openjdk-17 entries differ in version: \(tojson)"
    else empty end'

# 5. built.files names exactly the three built files, each null or a SHA-256 value, and all three null or none.
# shellcheck disable=SC2016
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

# The repack cases. They need a Java of version 11 or later, named by JAVA_HOME; without one they fail here. The
# variables through which the java launcher takes options from outside are unset: with one set, java prints a line
# "Picked up ..." on standard error before anything else, which would move the version line and add a line to every
# refusal.
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS JDK_JAVA_OPTIONS
java_ok=1
if [ -z "${JAVA_HOME:-}" ]; then
  java_ok=0; java_found="JAVA_HOME is not set"
elif [ ! -x "$JAVA_HOME/bin/java" ] || [ ! -x "$JAVA_HOME/bin/jar" ]; then
  java_ok=0; java_found="JAVA_HOME is $JAVA_HOME, which has no bin/java and bin/jar"
else
  # The version is read from the line that holds ' version "', wherever it is.
  java_says="$("$JAVA_HOME/bin/java" -version 2>&1)" || java_says=
  java_major="$(printf '%s\n' "$java_says" \
    | sed -n '/ version "/{s/^[^"]*"\([0-9]*\)[^0-9].*$/\1/p;s/^[^"]*"\([0-9]*\)"$/\1/p;}')"
  case "$java_major" in
    ''|*[!0-9]*) java_ok=0; java_found="the version of $JAVA_HOME/bin/java could not be read" ;;
    *) if [ "$java_major" -lt 11 ]; then java_ok=0; java_found="$JAVA_HOME/bin/java is version $java_major"; fi ;;
  esac
fi
[ "$java_ok" -eq 1 ] || fail_case "the repack cases need JAVA_HOME to name a Java of version 11 or later with bin/java and bin/jar, but $java_found"
java="$JAVA_HOME/bin/java"
jar="$JAVA_HOME/bin/jar"
repack="$here/RepackJar.java"
epoch=1700000000

# The archive's folder: a manifest outside the tree, and a tree of three files in two folders.
jt="$work/jtree"
rm -rf "$jt"
mkdir -p "$jt/a" "$jt/b"
printf 'Manifest-Version: 1.0\nCreated-By: self-test\n' > "$work/manifest.txt"
printf 'first file\n' > "$jt/a/one.txt"
printf 'second file, a little longer than the first\n' > "$jt/a/two.txt"
printf '\000\001\002 three bytes and more\377\n' > "$jt/b/three.bin"
touch -t 202001010101 "$jt" "$jt/a" "$jt/b" "$jt/a/one.txt" "$jt/a/two.txt" "$jt/b/three.bin"
"$jar" --create --file "$work/in1.jar" --manifest "$work/manifest.txt" -C "$jt" a -C "$jt" b
# The second archive: every file and folder at another time, and the folders named in the other order.
touch -t 202106151230 "$jt" "$jt/a" "$jt/b" "$jt/a/one.txt" "$jt/a/two.txt" "$jt/b/three.bin"
"$jar" --create --file "$work/in2.jar" --manifest "$work/manifest.txt" -C "$jt" b -C "$jt" a

# run_repack <in> <out> <epoch>: runs the program; its stdout and stderr are in $repack_out and $repack_err, its exit
# status in $repack_status.
run_repack() {
  repack_status=0
  "$java" "$repack" "$1" "$2" "$3" >"$work/rout" 2>"$work/rerr" || repack_status=$?
  repack_out="$(tr -d '\r' < "$work/rout")"
  repack_err="$(tr -d '\r' < "$work/rerr")"
}

# repack_ok <in> <out> <epoch>: requires exit 0 and the line "repacked <n> entries" on stdout.
repack_ok() {
  run_repack "$@"
  [ "$repack_status" -eq 0 ] || fail_case "RepackJar.java exited $repack_status for $1: $repack_err"
  case "$repack_out" in
    "repacked "*" entries") ;;
    *) fail_case "RepackJar.java printed '$repack_out', not 'repacked <n> entries'" ;;
  esac
}

# refused <in> <out> <what>: requires exit 1, no stdout, and exactly one stderr line that starts with "RepackJar: ".
refused() {
  run_repack "$1" "$2" "$epoch"
  [ "$repack_status" -eq 1 ] || fail_case "$3: RepackJar.java exited $repack_status, not 1: $repack_err"
  [ -z "$repack_out" ] || fail_case "$3: RepackJar.java printed '$repack_out' on stdout"
  case "$repack_err" in
    "RepackJar: "*) ;;
    *) fail_case "$3: the message '$repack_err' does not start with 'RepackJar: '" ;;
  esac
  case "$repack_err" in
    *"
"*) fail_case "$3: the message is more than one line: $repack_err" ;;
  esac
}

# 13. The two archives differ in times and entry order; repacked with the same date they are equal.
repack_ok "$work/in1.jar" "$work/r1.jar" "$epoch"
repack_ok "$work/in2.jar" "$work/r2.jar" "$epoch"
cmp -s "$work/in1.jar" "$work/in2.jar" && fail_case "the two input archives are equal, so the case proves nothing"
cmp -s "$work/r1.jar" "$work/r2.jar" || fail_case "the repacked archives differ though the date is the same ($(cmp "$work/r1.jar" "$work/r2.jar" 2>&1 | head -n 1))"
passed=$((passed + 1))

# 14. A date two seconds later gives other bytes.
repack_ok "$work/in1.jar" "$work/r3.jar" "$((epoch + 2))"
cmp -s "$work/r1.jar" "$work/r3.jar" && fail_case "a date two seconds later left the archive unchanged"
passed=$((passed + 1))

# 15. The names come out as META-INF/, META-INF/MANIFEST.MF, then every other name sorted.
{
  printf 'META-INF/\nMETA-INF/MANIFEST.MF\n'
  unzip -Z1 "$work/r1.jar" | grep -v -x -e 'META-INF/' -e 'META-INF/MANIFEST.MF' | LC_ALL=C sort
} > "$work/names.want"
unzip -Z1 "$work/r1.jar" > "$work/names.got"
cmp -s "$work/names.want" "$work/names.got" || fail_case "the names are $(tr '\n' ' ' < "$work/names.got")but should be $(tr '\n' ' ' < "$work/names.want")"
passed=$((passed + 1))

# 16. Every file's bytes in the result equal the folder's, and the manifest's equal the input's.
for f in a/one.txt a/two.txt b/three.bin; do
  unzip -p "$work/r1.jar" "$f" | cmp -s - "$jt/$f" || fail_case "the bytes of $f in the result differ from the file's"
done
unzip -p "$work/in1.jar" META-INF/MANIFEST.MF > "$work/mf.want"
unzip -p "$work/r1.jar" META-INF/MANIFEST.MF | cmp -s - "$work/mf.want" || fail_case "the bytes of META-INF/MANIFEST.MF in the result differ from the input's"
passed=$((passed + 1))

# 17. An archive without a manifest is refused and no output file is left.
"$jar" --create --file "$work/nomf.jar" --no-manifest -C "$jt" a
# The listing is kept in a file first: grep -q stops reading at the first match, and under pipefail the broken pipe
# that unzip may then meet would fail the pipeline, so that the guard was skipped though the name was there.
unzip -Z1 "$work/nomf.jar" > "$work/nomf.names"
grep -q 'META-INF/MANIFEST.MF' "$work/nomf.names" && fail_case "jar --no-manifest still wrote a manifest, so the case proves nothing"
refused "$work/nomf.jar" "$work/nomf-out.jar" "an archive without a manifest"
[ ! -e "$work/nomf-out.jar" ] || fail_case "an archive without a manifest was refused but the output file exists"
passed=$((passed + 1))

# 18. An output file that exists is refused and is left as it was.
printf 'keep this\n' > "$work/keep.jar"
refused "$work/in1.jar" "$work/keep.jar" "an output file that exists"
[ "$(cat "$work/keep.jar")" = "keep this" ] || fail_case "the existing output file was changed to '$(cat "$work/keep.jar")'"
passed=$((passed + 1))

echo "menu-runtime self-test: $passed passed"
