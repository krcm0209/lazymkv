#!/usr/bin/env bash
# The release gate over the tool manifest (notes call 4, T6-R6, T6-R11; design parts 11.3 and 11.5).
#
#   gate.sh status
#     Prints three lines, one for each part a release ships, "ffmpeg: ...", "menu-runtime: ..." and
#     "menu-launch: ...", each "verified" or "unverified: <reason>". The reason is one of "no build is recorded",
#     "the build was never verified on the target machine", "the build's inputs changed after it was verified" or
#     "the recorded programs changed after they were verified", checked in that order, so changed inputs are reported
#     before changed programs. A part's verified is the record of the check on the target machine. Exits 0 whatever
#     the lines say: the caller decides what an unverified build means. A broken manifest (below) prints no line.
#     ffmpeg is verified when ffmpeg.built records both programs' SHA-256 (Secure Hash Algorithm 256) values and
#     ffmpeg.built.verified holds the inputs digest and the two programs' values that check saw ({ "date",
#     "inputs_sha256", "ffmpeg_exe_sha256", "ffprobe_exe_sha256" }), with inputs_sha256 equal to INPUTS_SHA256 and the
#     two programs' values equal to the two recorded in ffmpeg.built.
#     menu-runtime is verified when menu_runtime.built.files records the SHA-256 of its three files and
#     menu_runtime.built.verified holds { "date", "inputs_sha256", "files" }, with inputs_sha256 equal to
#     MENU_RUNTIME_INPUTS_SHA256 and files the same three names with the same values. The names are menu-drive.exe,
#     java/libbluray-j2se-<version>.jar and java/libbluray-awt-j2se-<version>.jar, the version being
#     menu_runtime.libbluray.version.
#     menu-launch, the launcher, is verified when menu_launch.verified holds { "date", "inputs_sha256" }, with
#     inputs_sha256 equal to MENU_LAUNCH_INPUTS_SHA256. No hash of its file is recorded, so only "the build was never
#     verified on the target machine" and "the build's inputs changed after it was verified" can come for it.
#   gate.sh hashes <ffmpeg.exe> <ffprobe.exe>
#     Exits 0 when both files' SHA-256 values equal the manifest's. While the manifest records neither value, it
#     prints the two files' values and "not recorded yet" and exits 0, so the first build's values can be recorded.
#     Else it prints, for each program, the file's value and the manifest's, and exits 1 (release step 3).
#   gate.sh publish <ref> <version>
#     Exits 0 only when <ref> is refs/tags/v<version>, <version> is not 0.0.0, all three parts are verified and the
#     sources of the libraries inside mkvmerge.exe are listed; else prints "refused: <reason>" and exits 1 (T6-R11, D1).
#     For a part it names the first that is not verified, in status's order: "refused: menu-runtime: unverified:
#     <reason>". A manifest broken in one of the three parts is exit 2 even when an earlier part is unverified.
#     The list is mkvtoolnix.library_sources. It is looked at only after the three parts passed, so what is wrong with
#     it is not reported while a part is unverified. While it is null or empty, the reason is "the sources of the
#     libraries inside mkvmerge.exe are not listed". The manifest is broken (exit 2) when the key is missing, when it
#     holds neither null nor a list, or when an entry lacks a name (a string with a character that is no white space), a
#     url (https:// and more, with no white space) or a sha256 of 64 lower-case hex digits. status and the two hash
#     commands say nothing about it.
#     This is one half of the lock: the gate sees that the sources are listed, not that a release attaches them. The
#     assembly, assemble.ps1, holds the other half. It attaches the archive of what is listed, after holding every
#     listed file in it to the manifest, and it fails on a list that is missing or empty, so no package is made without
#     the sources.
#   gate.sh menu-runtime-hashes <dir>
#     Checks the menu runtime's built files against the manifest. menu_runtime.built.files must name exactly the three
#     files above, each a path relative to <dir> (java/... for the two Java archives); they are read in the manifest's
#     order. While every recorded value is null it prints "<name> <sha256>" for each file and "not recorded yet" and
#     exits 0, so the first build's values can be recorded. When every value equals its file's it prints nothing and
#     exits 0. Else it prints, on stderr, for every name, the file's value and the manifest's, and exits 1; one value
#     recorded and another null is a mismatch.
#
# MANIFEST names the manifest (default packaging/tools.json). INPUTS_SHA256, MENU_RUNTIME_INPUTS_SHA256 and
# MENU_LAUNCH_INPUTS_SHA256 are the digests of the three parts' build inputs (defaults: what inputs-digest.sh of
# packaging/ffmpeg, packaging/menu-runtime and packaging/menu-launch prints, the first two for MANIFEST, the third for
# this checkout). The gate runs those scripts with ROOT and SOURCES empty, so the digests it computes are always of
# the checkout it is in. Every jq output goes through tr -d '\r', since jq on Windows (Git Bash) ends its lines with
# CRLF (T6-R6). Works with GNU sha256sum or with shasum -a 256.
# A broken manifest or a missing file is an error: exit 2 with what is wrong. status and publish read all three parts:
# for them a manifest is broken when it lacks ffmpeg.built, menu_runtime.built.files or menu_launch, so no part can be
# skipped by leaving it out; when a recorded SHA-256 value is neither null nor 64 lower-case hex digits; when
# menu_runtime's version is not digits and dots, or built.files or built.verified.files does not name exactly the three
# files; and when a verified that is not null lacks one of the fields above or holds one of the wrong form (the date is
# YYYY-MM-DD). ffmpeg.built.verified and menu_runtime.built.verified are read only once that part's build is recorded.
# hashes and menu-runtime-hashes read only their own values (ffmpeg.built's two hashes; menu_runtime's built.files and
# libbluray.version), so what is wrong elsewhere in the manifest does not stop them.
# Usage: bash packaging/release/gate.sh status | hashes <ffmpeg.exe> <ffprobe.exe> | publish <ref> <version>
#        | menu-runtime-hashes <dir>
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
manifest="${MANIFEST:-$here/../tools.json}"

usage() {
  echo "usage: bash packaging/release/gate.sh status | hashes <ffmpeg.exe> <ffprobe.exe> | publish <ref> <version>" \
    "| menu-runtime-hashes <dir>" >&2
  exit 2
}
error() { echo "gate: $*" >&2; exit 2; }

command -v jq >/dev/null 2>&1 || error "jq is not on PATH"
[ -f "$manifest" ] || error "the manifest $manifest is not a file"

# Prints the jq filter's raw value from the manifest, CR removed; "null" for a null or missing value.
field() {
  local value
  value="$(jq -r "$1" "$manifest" | tr -d '\r')" || error "jq could not read $1 from $manifest"
  printf '%s' "$value"
}

is_hex64() {
  case "$1" in
    *[!0-9a-f]*) return 1 ;;
  esac
  [ "${#1}" -eq 64 ]
}

# A recorded value: null, or 64 lower-case hex digits; anything else is a broken manifest, not an unverified build.
recorded() {
  local value
  value="$(field "$1")"
  if [ "$value" != null ] && ! is_hex64 "$value"; then
    error "$1 in $manifest is '$value', neither null nor 64 lower-case hex digits"
  fi
  printf '%s' "$value"
}

# The value the block $1 (menu_runtime.built.files or menu_runtime.built.verified.files) records for the name $2:
# null, or 64 lower-case hex digits; anything else is a broken manifest. The name goes to jq as an argument, never
# into the filter's text.
menu_recorded() {
  local value
  value="$(jq -r --arg name "$2" ".$1[\$name]" "$manifest" | tr -d '\r')" ||
    error "jq could not read $1[\"$2\"] from $manifest"
  if [ "$value" != null ] && ! is_hex64 "$value"; then
    error "$1[\"$2\"] in $manifest is '$value', neither null nor 64 lower-case hex digits"
  fi
  printf '%s' "$value"
}

# Sets the global names to the menu runtime's three files, named from menu_runtime.libbluray.version. A manifest without
# menu_runtime.built.files is reported as that, before its version is looked at.
names=()
menu_names() {
  local version
  [ "$(field '.menu_runtime.built.files | type')" = object ] ||
    error "the manifest $manifest has no menu_runtime.built.files"
  version="$(field .menu_runtime.libbluray.version)"
  [[ "$version" =~ ^[0-9]+(\.[0-9]+)*$ ]] ||
    error "menu_runtime.libbluray.version in $manifest is '$version', not a version"
  names=(menu-drive.exe "java/libbluray-j2se-$version.jar" "java/libbluray-awt-j2se-$version.jar")
}

# Fails unless the block $1 is an object that names exactly the three files in names.
three_names() {
  local same
  [ "$(field ".$1 | type")" = object ] || error "$1 in $manifest is not an object"
  same="$(jq -r --arg a "${names[0]}" --arg b "${names[1]}" --arg c "${names[2]}" \
    ".$1 | keys == ([\$a, \$b, \$c] | sort)" "$manifest" | tr -d '\r')" || error "jq could not read $1 from $manifest"
  [ "$same" = true ] ||
    error "$1 in $manifest does not name exactly ${names[0]}, ${names[1]} and ${names[2]}"
}

file_sha256() {
  local line
  [ -f "$1" ] || error "$1 is not a file"
  if command -v sha256sum >/dev/null 2>&1; then
    line="$(sha256sum < "$1" | tr -d '\r')" || error "sha256sum failed on $1"
  elif command -v shasum >/dev/null 2>&1; then
    line="$(shasum -a 256 < "$1" | tr -d '\r')" || error "shasum failed on $1"
  else
    error "neither sha256sum nor shasum is on PATH"
  fi
  line="${line%% *}"
  is_hex64 "$line" || error "the hash tool printed '$line' for $1, not a digest"
  printf '%s' "$line"
}

# The digest of a part's build inputs: the value of the variable $1 when it is set and not empty, else what the script
# packaging/$2/inputs-digest.sh prints.
inputs_digest() {
  local inputs="${!1:-}"
  if [ -z "$inputs" ]; then
    # ROOT and SOURCES are the scripts' own variables for their self-tests: empty, each takes this checkout.
    inputs="$(ROOT='' SOURCES='' MANIFEST="$manifest" bash "$here/../$2/inputs-digest.sh")" ||
      error "$2/inputs-digest.sh failed"
  fi
  is_hex64 "$inputs" || error "$1 is '$inputs', not 64 lower-case hex digits"
  printf '%s' "$inputs"
}

# Each judge_ function sets the global reason to the empty string when its part is verified, else to why not.
reason=""
never_verified="the build was never verified on the target machine"
inputs_changed="the build's inputs changed after it was verified"
programs_changed="the recorded programs changed after they were verified"

judge_ffmpeg() {
  local ffmpeg_sha ffprobe_sha verified inputs
  [ "$(field '.ffmpeg.built | type')" = object ] || error "the manifest $manifest has no ffmpeg.built"
  ffmpeg_sha="$(recorded .ffmpeg.built.ffmpeg_exe_sha256)"
  ffprobe_sha="$(recorded .ffmpeg.built.ffprobe_exe_sha256)"
  verified="$(field '.ffmpeg.built.verified')"
  inputs="$(inputs_digest INPUTS_SHA256 ffmpeg)"
  if [ "$ffmpeg_sha" = null ] || [ "$ffprobe_sha" = null ]; then
    reason="no build is recorded"
  elif [ "$verified" = null ]; then
    reason="$never_verified"
  else
    local verified_ffmpeg verified_ffprobe
    verified_inputs_of ffmpeg.built.verified
    verified_ffmpeg="$(recorded .ffmpeg.built.verified.ffmpeg_exe_sha256)"
    [ "$verified_ffmpeg" != null ] || error "ffmpeg.built.verified in $manifest is set but holds no ffmpeg_exe_sha256"
    verified_ffprobe="$(recorded .ffmpeg.built.verified.ffprobe_exe_sha256)"
    [ "$verified_ffprobe" != null ] ||
      error "ffmpeg.built.verified in $manifest is set but holds no ffprobe_exe_sha256"
    if [ "$verified_inputs" != "$inputs" ]; then
      reason="$inputs_changed"
    elif [ "$verified_ffmpeg" != "$ffmpeg_sha" ] || [ "$verified_ffprobe" != "$ffprobe_sha" ]; then
      reason="$programs_changed"
    else
      reason=""
    fi
  fi
}

# Sets the global verified_inputs to the inputs digest recorded in the verified block $1, which is not null: it must be
# an object with a date and an inputs_sha256. It sets a global and is not called in $(...), where set -e does not hold
# and a broken value would be reported and then passed over.
verified_inputs=""
verified_inputs_of() {
  local date
  [ "$(field ".$1 | type")" = object ] || error "$1 in $manifest is neither null nor an object"
  date="$(field ".$1.date")"
  [ "$date" != null ] || error "$1 in $manifest is set but holds no date"
  [[ "$date" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || error "$1.date in $manifest is '$date', not YYYY-MM-DD"
  verified_inputs="$(recorded ".$1.inputs_sha256")"
  [ "$verified_inputs" != null ] || error "$1 in $manifest is set but holds no inputs_sha256"
}

judge_menu_runtime() {
  local name value inputs unbuilt=0 changed=0
  local values=()
  menu_names
  three_names menu_runtime.built.files
  for name in "${names[@]}"; do
    value="$(menu_recorded menu_runtime.built.files "$name")"
    values+=("$value")
    [ "$value" != null ] || unbuilt=1
  done
  inputs="$(inputs_digest MENU_RUNTIME_INPUTS_SHA256 menu-runtime)"
  if [ "$unbuilt" -eq 1 ]; then
    reason="no build is recorded"
  elif [ "$(field .menu_runtime.built.verified)" = null ]; then
    reason="$never_verified"
  else
    verified_inputs_of menu_runtime.built.verified
    three_names menu_runtime.built.verified.files
    local i=0
    for name in "${names[@]}"; do
      value="$(menu_recorded menu_runtime.built.verified.files "$name")"
      [ "$value" != null ] || error "menu_runtime.built.verified.files in $manifest holds no value for $name"
      [ "$value" = "${values[$i]}" ] || changed=1
      i=$((i + 1))
    done
    if [ "$verified_inputs" != "$inputs" ]; then
      reason="$inputs_changed"
    elif [ "$changed" -eq 1 ]; then
      reason="$programs_changed"
    else
      reason=""
    fi
  fi
}

judge_menu_launch() {
  local inputs
  [ "$(field '.menu_launch | type')" = object ] || error "the manifest $manifest has no menu_launch"
  inputs="$(inputs_digest MENU_LAUNCH_INPUTS_SHA256 menu-launch)"
  if [ "$(field .menu_launch.verified)" = null ]; then
    reason="$never_verified"
  else
    verified_inputs_of menu_launch.verified
    if [ "$verified_inputs" != "$inputs" ]; then
      reason="$inputs_changed"
    else
      reason=""
    fi
  fi
}

# judge <part>: judges ffmpeg, menu-runtime or menu-launch and leaves the reason.
judge() {
  case "$1" in
    ffmpeg) judge_ffmpeg ;;
    menu-runtime) judge_menu_runtime ;;
    menu-launch) judge_menu_launch ;;
    *) error "no part is named $1" ;;
  esac
}

# Returns when mkvtoolnix.library_sources lists at least one source, each with a name, an https:// url and a sha256;
# refuses (exit 1) while it is null or empty; else the manifest is broken. Only publish asks it. That the listed sources
# are attached is the assembly's half (assemble.ps1). jq's length is used for the digest, since $ in its patterns also
# matches before a last newline.
library_sources_listed() {
  local state
  state="$(jq -r '
    def hex64: type == "string" and length == 64 and (test("[^0-9a-f]") | not);
    def source: type == "object"
      and (.name | type == "string" and test("[^[:space:]]"))
      and (.url | type == "string" and test("^https://[^[:space:]]+") and (test("[[:space:]]") | not))
      and (.sha256 | hex64);
    if (.mkvtoolnix | type) != "object" or (.mkvtoolnix | has("library_sources") | not) then "missing"
    else .mkvtoolnix.library_sources
      | if . == null or . == [] then "unlisted"
        elif type != "array" then "no-list"
        else [to_entries[] | select(.value | source | not) | .key]
          | if length == 0 then "listed" else "entry \(.[0])" end
        end
    end' "$manifest" | tr -d '\r')" || error "jq could not read mkvtoolnix.library_sources from $manifest"
  case "$state" in
    listed) return 0 ;;
    unlisted)
      echo "refused: the sources of the libraries inside mkvmerge.exe are not listed" >&2
      exit 1
      ;;
    missing) error "the manifest $manifest has no mkvtoolnix.library_sources" ;;
    no-list) error "mkvtoolnix.library_sources in $manifest is neither null nor a list" ;;
    "entry "*) error "mkvtoolnix.library_sources[${state#entry }] in $manifest lacks a name, an https:// url or a" \
      "sha256 of 64 lower-case hex digits" ;;
    *) error "jq printed '$state' for mkvtoolnix.library_sources in $manifest" ;;
  esac
}

# Judges the parts in order into reasons, one for each. All are judged before anything is printed, so a broken
# manifest is reported as such and nothing else.
parts=(ffmpeg menu-runtime menu-launch)
reasons=()
judge_all() {
  local part
  for part in "${parts[@]}"; do
    judge "$part"
    reasons+=("$reason")
  done
}

[ "$#" -ge 1 ] || usage
case "$1" in
  status)
    [ "$#" -eq 1 ] || usage
    judge_all
    for i in "${!parts[@]}"; do
      if [ -z "${reasons[$i]}" ]; then
        echo "${parts[$i]}: verified"
      else
        echo "${parts[$i]}: unverified: ${reasons[$i]}"
      fi
    done
    ;;
  hashes)
    [ "$#" -eq 3 ] || usage
    built_ffmpeg="$(file_sha256 "$2")"
    built_ffprobe="$(file_sha256 "$3")"
    want_ffmpeg="$(recorded .ffmpeg.built.ffmpeg_exe_sha256)"
    want_ffprobe="$(recorded .ffmpeg.built.ffprobe_exe_sha256)"
    if [ "$want_ffmpeg" = null ] && [ "$want_ffprobe" = null ]; then
      echo "ffmpeg.exe $built_ffmpeg"
      echo "ffprobe.exe $built_ffprobe"
      echo "not recorded yet"
    elif [ "$built_ffmpeg" != "$want_ffmpeg" ] || [ "$built_ffprobe" != "$want_ffprobe" ]; then
      echo "ffmpeg.exe: the file's SHA-256 is $built_ffmpeg, the manifest records $want_ffmpeg" >&2
      echo "ffprobe.exe: the file's SHA-256 is $built_ffprobe, the manifest records $want_ffprobe" >&2
      exit 1
    fi
    ;;
  publish)
    [ "$#" -eq 3 ] || usage
    ref="$2"
    version="$3"
    [ -n "$version" ] || error "the version is empty"
    if [ "$version" = 0.0.0 ]; then
      echo "refused: the workspace version is 0.0.0" >&2
      exit 1
    fi
    if [ "$ref" != "refs/tags/v$version" ]; then
      echo "refused: the tag is not v$version" >&2
      exit 1
    fi
    judge_all
    for i in "${!parts[@]}"; do
      if [ -n "${reasons[$i]}" ]; then
        echo "refused: ${parts[$i]}: unverified: ${reasons[$i]}" >&2
        exit 1
      fi
    done
    library_sources_listed
    ;;
  menu-runtime-hashes)
    [ "$#" -eq 2 ] || usage
    dir="$2"
    [ -d "$dir" ] || error "$dir is not a folder"
    menu_names
    three_names menu_runtime.built.files
    ordered="$(field '.menu_runtime.built.files | keys_unsorted[]')"
    found=()
    wanted=()
    all_null=1
    all_equal=1
    while IFS= read -r name; do
      built="$(file_sha256 "$dir/$name")"
      want="$(menu_recorded menu_runtime.built.files "$name")"
      found+=("$built")
      wanted+=("$want")
      [ "$want" = null ] || all_null=0
      [ "$want" = "$built" ] || all_equal=0
    done <<< "$ordered"
    if [ "$all_null" -eq 1 ]; then
      i=0
      while IFS= read -r name; do
        echo "$name ${found[$i]}"
        i=$((i + 1))
      done <<< "$ordered"
      echo "not recorded yet"
    elif [ "$all_equal" -eq 0 ]; then
      i=0
      while IFS= read -r name; do
        echo "$name: the file's SHA-256 is ${found[$i]}, the manifest records ${wanted[$i]}" >&2
        i=$((i + 1))
      done <<< "$ordered"
      exit 1
    fi
    ;;
  *)
    usage
    ;;
esac
