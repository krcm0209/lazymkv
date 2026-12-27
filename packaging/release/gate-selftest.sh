#!/usr/bin/env bash
# The release gate's self-test (notes call 4, T6-R6, T6-R11): runs packaging/release/gate.sh over the made-up
# manifests in packaging/release/fixtures with INPUTS_SHA256 set to 64 a digits, MENU_RUNTIME_INPUTS_SHA256 to 64 e
# digits and MENU_LAUNCH_INPUTS_SHA256 to 64 f digits, and stops at the first call whose output (stdout and stderr
# together) or exit status differs from the expected one, printing both. The fixtures hold made-up hashes only.
# The ffmpeg cases use none.json, half.json, unverified.json, stale.json, verified.json and rehashed.json, in each of
# which the menu runtime and the launcher are verified, so that a case fails for FFmpeg's reason only. The hashes
# cases use two made-up programs this script writes into a temporary folder with fixed text; unverified.json records
# those two files' SHA-256 (Secure Hash Algorithm 256) values, so no fixture changes at run time. Besides the
# matching and the mismatching cases, none.json (no program hash recorded: the values are printed and the exit status
# is 0) and half.json (only one recorded: a mismatch, exit 1) are run through the hashes branch too (the review of
# pull request #21 (X12)).
# Every other fixture that is not named menu-* is verified.json with one change, and is run through status and
# publish: runtime-unverified.json, runtime-stale.json, runtime-rehashed.json and runtime-unbuilt.json give the menu
# runtime's four reasons; launch-unverified.json and launch-stale.json give the launcher's two; no-launch.json,
# no-runtime.json, runtime-two-names.json, runtime-other-version.json, runtime-verified-two.json and
# launch-wrong-form.json (a recorded digest that is not 64 hex digits) are broken manifests (exit 2).
# The menu-runtime-hashes cases use three made-up files this script writes into menu/ in the same temporary folder,
# named as the menu runtime's out folder names them: menu-recorded.json records their three values, menu-none.json
# none (the values are printed and the exit status is 0), menu-half.json only the first and menu-other.json three
# other values (both a mismatch, exit 1); no-runtime.json has no menu_runtime block at all and runtime-two-names.json
# names two files (both a broken manifest, exit 2). In the four menu-* fixtures the menu runtime and the launcher are
# not verified, and publish with menu-none.json refuses at the menu runtime, the first of the two.
# Then packaging/ffmpeg/inputs-digest.sh, packaging/menu-runtime/inputs-digest.sh and
# packaging/menu-launch/inputs-digest.sh each run twice over the real tree and must print the same 64 hex digits both
# times.
# Prints "gate self-test: 48 passed" and exits 0 when every case passes; exits 1 at the first failure.
# Usage: bash packaging/release/gate-selftest.sh
set -euo pipefail
[ "$#" -eq 0 ] || { echo "usage: bash packaging/release/gate-selftest.sh" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
gate="$here/gate.sh"
fixtures="$here/fixtures"
a64="$(printf '%064d' 0 | tr 0 a)"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# The two made-up programs; unverified.json records exactly these files' SHA-256 values.
printf 'lazymkv gate self-test: a made-up ffmpeg.exe\n' > "$work/ffmpeg.exe"
printf 'lazymkv gate self-test: a made-up ffprobe.exe\n' > "$work/ffprobe.exe"
made_up_ffmpeg=19aacc86ed74a59519d0f75c3fd96e2a19ca61b2968790c3bcb8f4acddb0f383
made_up_ffprobe=48878b3fef5c9a66a2cc19f70eb009de9eab445d2f75a7433d3a5f66e3df03e1
# The three made-up files of the menu runtime; menu-recorded.json records exactly these files' SHA-256 values.
mkdir -p "$work/menu/java"
printf 'lazymkv gate self-test: a made-up menu-drive.exe\n' > "$work/menu/menu-drive.exe"
printf 'lazymkv gate self-test: a made-up libbluray-j2se-1.5.0.jar\n' > "$work/menu/java/libbluray-j2se-1.5.0.jar"
printf 'lazymkv gate self-test: a made-up libbluray-awt-j2se-1.5.0.jar\n' \
  > "$work/menu/java/libbluray-awt-j2se-1.5.0.jar"
made_up_drive=9d0afc2766f0eae46cefa91092e5726fa22a2f09a58998dc17e65a0970c5e719
made_up_j2se=dc6a263c2b381980a3c0ae078ce36a72fd33b11b84f660f74535031c7f42d73e
made_up_awt=01ea627e0ee0ed3f2217506f2d300712a44681694eded8517964bfd3416a6bf5
c64="$(printf '%064d' 0 | tr 0 c)"
d64="$(printf '%064d' 0 | tr 0 d)"
e64="$(printf '%064d' 0 | tr 0 e)"
f64="$(printf '%064d' 0 | tr 0 f)"
n64="$(printf '%064d' 0 | tr 0 9)"

# status_is <ffmpeg's line> <the menu runtime's> <the launcher's>: what gate.sh status prints for those three.
status_is() { printf 'ffmpeg: %s\nmenu-runtime: %s\nmenu-launch: %s' "$1" "$2" "$3"; }
ok=verified
no_build="unverified: no build is recorded"
never="unverified: the build was never verified on the target machine"
stale="unverified: the build's inputs changed after it was verified"
rehashed="unverified: the recorded programs changed after they were verified"

passed=0
# check <fixture> <expected output> <expected exit> <gate arguments...>
check() {
  local fixture="$1" want_out="$2" want_status="$3" out status
  shift 3
  if out="$(MANIFEST="$fixtures/$fixture" INPUTS_SHA256="$a64" MENU_RUNTIME_INPUTS_SHA256="$e64" \
    MENU_LAUNCH_INPUTS_SHA256="$f64" bash "$gate" "$@" 2>&1 | tr -d '\r')"; then
    status=0
  else
    status=$?
  fi
  if [ "$out" != "$want_out" ] || [ "$status" -ne "$want_status" ]; then
    {
      echo "gate self-test: case $((passed + 1)) failed: gate.sh $* with $fixture"
      echo "expected exit $want_status and output:"
      printf '%s\n' "$want_out"
      echo "got exit $status and output:"
      printf '%s\n' "$out"
    } >&2
    exit 1
  fi
  passed=$((passed + 1))
}

check none.json "$(status_is "$no_build" $ok $ok)" 0 status
check half.json "$(status_is "$no_build" $ok $ok)" 0 status
check unverified.json "$(status_is "$never" $ok $ok)" 0 status
check stale.json "$(status_is "$stale" $ok $ok)" 0 status
check verified.json "$(status_is $ok $ok $ok)" 0 status
check verified.json "" 0 publish refs/tags/v1.2.3 1.2.3
check verified.json "refused: the workspace version is 0.0.0" 1 publish refs/tags/v0.0.0 0.0.0
check verified.json "refused: the tag is not v1.2.3" 1 publish refs/tags/v1.2.4 1.2.3
check verified.json "refused: the tag is not v1.2.3" 1 publish refs/heads/main 1.2.3
check unverified.json "refused: ffmpeg: unverified: the build was never verified on the target machine" 1 \
  publish refs/tags/v1.2.3 1.2.3
check stale.json "refused: ffmpeg: unverified: the build's inputs changed after it was verified" 1 \
  publish refs/tags/v1.2.3 1.2.3
check unverified.json "" 0 hashes "$work/ffmpeg.exe" "$work/ffprobe.exe"
check verified.json "$(printf '%s\n%s' \
  "ffmpeg.exe: the file's SHA-256 is $made_up_ffmpeg, the manifest records $c64" \
  "ffprobe.exe: the file's SHA-256 is $made_up_ffprobe, the manifest records $d64")" 1 \
  hashes "$work/ffmpeg.exe" "$work/ffprobe.exe"
# The review of pull request #21 (X12): a manifest that records no program hash prints the two files' values.
check none.json "$(printf '%s\n%s\n%s' "ffmpeg.exe $made_up_ffmpeg" "ffprobe.exe $made_up_ffprobe" \
  "not recorded yet")" 0 hashes "$work/ffmpeg.exe" "$work/ffprobe.exe"
# The review of pull request #21 (X12): a manifest that records only one program hash is a mismatch, not "not recorded".
check half.json "$(printf '%s\n%s' \
  "ffmpeg.exe: the file's SHA-256 is $made_up_ffmpeg, the manifest records $c64" \
  "ffprobe.exe: the file's SHA-256 is $made_up_ffprobe, the manifest records null")" 1 \
  hashes "$work/ffmpeg.exe" "$work/ffprobe.exe"
check rehashed.json "$(status_is "$rehashed" $ok $ok)" 0 status
check rehashed.json "refused: ffmpeg: unverified: the recorded programs changed after they were verified" 1 \
  publish refs/tags/v1.2.3 1.2.3

# The menu runtime's three files: none recorded, all three recorded, one recorded, three other values, no block, two
# names.
check menu-none.json "$(printf '%s\n%s\n%s\n%s' "menu-drive.exe $made_up_drive" \
  "java/libbluray-j2se-1.5.0.jar $made_up_j2se" "java/libbluray-awt-j2se-1.5.0.jar $made_up_awt" \
  "not recorded yet")" 0 menu-runtime-hashes "$work/menu"
check menu-recorded.json "" 0 menu-runtime-hashes "$work/menu"
check menu-half.json "$(printf '%s\n%s\n%s' \
  "menu-drive.exe: the file's SHA-256 is $made_up_drive, the manifest records $made_up_drive" \
  "java/libbluray-j2se-1.5.0.jar: the file's SHA-256 is $made_up_j2se, the manifest records null" \
  "java/libbluray-awt-j2se-1.5.0.jar: the file's SHA-256 is $made_up_awt, the manifest records null")" 1 \
  menu-runtime-hashes "$work/menu"
check menu-other.json "$(printf '%s\n%s\n%s' \
  "menu-drive.exe: the file's SHA-256 is $made_up_drive, the manifest records $e64" \
  "java/libbluray-j2se-1.5.0.jar: the file's SHA-256 is $made_up_j2se, the manifest records $f64" \
  "java/libbluray-awt-j2se-1.5.0.jar: the file's SHA-256 is $made_up_awt, the manifest records $n64")" 1 \
  menu-runtime-hashes "$work/menu"
check no-runtime.json "gate: the manifest $fixtures/no-runtime.json has no menu_runtime.built.files" 2 \
  menu-runtime-hashes "$work/menu"
# not_three <fixture> <files block> <libbluray version>: what the gate prints for a block that names other files.
not_three() {
  printf 'gate: %s in %s does not name exactly menu-drive.exe, %s and %s' "$2" "$fixtures/$1" \
    "java/libbluray-j2se-$3.jar" "java/libbluray-awt-j2se-$3.jar"
}
check runtime-two-names.json "$(not_three runtime-two-names.json menu_runtime.built.files 1.5.0)" 2 \
  menu-runtime-hashes "$work/menu"

# judged <fixture> <the menu runtime's line> <the launcher's> <the refusal>: status, then publish, of a manifest
# whose FFmpeg is verified.
judged() {
  check "$1" "$(status_is $ok "$2" "$3")" 0 status
  check "$1" "refused: $4" 1 publish refs/tags/v1.2.3 1.2.3
}
judged runtime-unverified.json "$never" $ok "menu-runtime: $never"
judged runtime-stale.json "$stale" $ok "menu-runtime: $stale"
judged runtime-rehashed.json "$rehashed" $ok "menu-runtime: $rehashed"
judged runtime-unbuilt.json "$no_build" $ok "menu-runtime: $no_build"
judged launch-unverified.json $ok "$never" "menu-launch: $never"
judged launch-stale.json $ok "$stale" "menu-launch: $stale"
# Both parts unverified: publish names the first.
check menu-none.json "refused: menu-runtime: $no_build" 1 publish refs/tags/v1.2.3 1.2.3

# broken <fixture> <output>: a broken manifest, for status and for publish.
broken() {
  check "$1" "$2" 2 status
  check "$1" "$2" 2 publish refs/tags/v1.2.3 1.2.3
}
broken no-launch.json "gate: the manifest $fixtures/no-launch.json has no menu_launch"
broken no-runtime.json "gate: the manifest $fixtures/no-runtime.json has no menu_runtime.built.files"
broken runtime-two-names.json "$(not_three runtime-two-names.json menu_runtime.built.files 1.5.0)"
broken runtime-other-version.json "$(not_three runtime-other-version.json menu_runtime.built.files 1.6.0)"
broken runtime-verified-two.json "$(not_three runtime-verified-two.json menu_runtime.built.verified.files 1.5.0)"
broken launch-wrong-form.json "gate: .menu_launch.verified.inputs_sha256 in $fixtures/launch-wrong-form.json is 'ab',\
 neither null nor 64 lower-case hex digits"

# Each inputs digest, FFmpeg's, the menu runtime's and the launcher's, is 64 hex digits and the same on a second run.
for digest in ffmpeg/inputs-digest.sh menu-runtime/inputs-digest.sh menu-launch/inputs-digest.sh; do
  first="$(MANIFEST="$here/../tools.json" bash "$here/../$digest")"
  second="$(MANIFEST="$here/../tools.json" bash "$here/../$digest")"
  case "$first" in
    *[!0-9a-f]*) echo "gate self-test: $digest printed '$first', not hex digits" >&2; exit 1 ;;
  esac
  if [ "${#first}" -ne 64 ]; then
    echo "gate self-test: $digest printed '$first', not 64 hex digits" >&2
    exit 1
  fi
  if [ "$first" != "$second" ]; then
    echo "gate self-test: $digest printed $first, then $second" >&2
    exit 1
  fi
done

echo "gate self-test: $passed passed"
