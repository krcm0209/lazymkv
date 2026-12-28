#!/usr/bin/env bash
# The libraries inside mkvmerge.exe, whose sources a release must attach: mkvtoolnix.library_sources in the tool
# manifest, packaging/tools.json. Beside the list stand mkvtoolnix.recipes (the author's build recipes: a branch, a
# commit of it, the repository's address and the SHA-256, Secure Hash Algorithm 256, of git's archive of that commit),
# not_inside (what the recipes name and the program does not hold under that name) and own_libraries (the libraries in
# MKVToolNix's own source).
#
#   libraries.sh list
#     Prints "<sha256>  <file>" for each entry of library_sources, in the manifest's order, then for the recipes'
#     archive, mxe-<the commit's first nine digits>.tar.
#   libraries.sh fetch <downloads>
#     Leaves in <downloads> every file that list names, and MKVToolNix's portable archive and source under the last part
#     of their addresses. A file whose hash is right is kept; any other is removed and fetched again, at most four at a
#     time. The recipes' archive is git archive's own of the one commit. A file that cannot be fetched, or whose hash is
#     not the manifest's, is named on stderr and not left in <downloads>, and the exit status is 1.
#   libraries.sh check <downloads> <mkvmerge.exe>
#     Holds the list to the recipes' archive in <downloads> and to the program, prints every difference on stderr and
#     exits 1, or prints "mkvmerge.exe and the recipes agree with the list: <n> libraries" and exits 0. It looks at:
#       the program's folder names, usr-master-..., which must be usr-<branch> alone;
#       each listed recipe's version and hash, which must be the manifest's;
#       each listed library's marks, texts that the program must hold, and each mark of not_inside, which it must not;
#       what each listed recipe needs, and what build.sh says MKVToolNix needs: library_sources or not_inside names it;
#       each "instead" of not_inside, which library_sources must list.
#     A recipe's needs are its $(PKG)_DEPS lines and build.sh's its MKVTOOLNIX_DEPENDENCIES lines: each line that
#     assigns with :=, =, += or ?=, indented or not, its continued lines joined. A comment, cc (the compiler) and each
#     $(...) group with what is glued to it (the shared build and the build machine's own tools) are left out; every
#     other word is a need. $(PKG)_DEPS_$(BUILD), the build machine's own needs, is passed over.
#     What check cannot read is a difference too: a recipe, or a line of one, that is not there, any other assignment
#     to those variables, and a "$(" that is not closed. The recipes' archive is read only when its hash is the
#     manifest's.
#
# MANIFEST names the manifest (default packaging/tools.json). A broken manifest, a missing file and a wrong call are
# exit 2, with what is wrong. Every jq output goes through tr -d '\r', since jq on Windows ends its lines with CRLF.
# Needs bash, jq, git, tar, awk, grep, curl, and sha256sum or shasum.
# Usage: bash packaging/mkvmerge/libraries.sh list | fetch <downloads> | check <downloads> <mkvmerge.exe>
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
manifest="${MANIFEST:-$here/../tools.json}"

usage() {
  echo "usage: bash packaging/mkvmerge/libraries.sh list | fetch <downloads> | check <downloads> <mkvmerge.exe>" >&2
  exit 2
}
error() { echo "libraries: $*" >&2; exit 2; }

# Prints the jq filter's raw output from the manifest, CR removed. The arguments are jq's.
query() {
  jq -r "$@" "$manifest" | tr -d '\r' || error "jq could not read $manifest"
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
  [ "${#line}" -eq 64 ] || error "the hash tool printed '$line' for $1, not a digest"
  printf '%s' "$line"
}

# Exits 2 with the first thing that is wrong with the manifest. Every value that goes into a line, a file name or a
# command is held to its form here, so nothing later has to.
check_manifest() {
  local wrong
  # The $ names in the filter are jq's.
  # shellcheck disable=SC2016
  wrong="$(query '
    def word: type == "string" and length > 0 and (test("[[:space:][:cntrl:]]") | not);
    def plain: word and (contains("/") | not) and (startswith("-") | not) and . != "." and . != "..";
    def hex($n): type == "string" and length == $n and (test("[^0-9a-f]") | not);
    def sentence: type == "string" and test("[^[:space:]]") and (test("[\r\n]") | not);
    def marks: type == "array" and all(.[]; type == "string" and length > 0 and (test("[\r\n]") | not));
    def lacks($at; $key; ok): if (.[$key] | ok) then empty else "\($at) has no \($key)" end;
    def pinned($at):
      if type != "object" then "\($at) is not an object"
      else
        lacks($at; "url"; word),
        if (.sha256 | hex(64)) then empty else "\($at) has no sha256 of 64 lower-case hex digits" end
      end;
    def whole($at):
      pinned($at),
      if (.url | split("/") | last // "" | plain) then empty else "\($at).url does not end in a file name" end;
    def recipes($at):
      if type != "object" then "\($at) is not an object"
      else
        lacks($at; "branch"; word),
        if (.commit | hex(40)) then empty else "\($at) has no commit of 40 lower-case hex digits" end,
        pinned($at)
      end;
    def library($at):
      if type != "object" then "\($at) is not an object"
      else
        lacks($at; "name"; word),
        lacks($at; "version"; word),
        lacks($at; "recipe"; word),
        lacks($at; "file"; word),
        if (.file | plain) then empty else "\($at) has a file that is not a plain name" end,
        pinned($at),
        if (.marks | marks | not) then "\($at) has no list of marks"
        elif .marks == [] and (.why | sentence | not) then "\($at) has no marks and no why"
        else empty end
      end;
    def other($at):
      if type != "object" then "\($at) is not an object"
      else
        lacks($at; "name"; word),
        lacks($at; "why"; sentence),
        if (.marks | marks | not) then "\($at) has no list of marks"
        elif .marks == [] and (has("instead") | not) then "\($at) has no marks and no instead"
        else empty end,
        if has("instead") and (.instead | word | not) then "\($at) has an instead that is not a name" else empty end
      end;
    def problems:
      if (.mkvtoolnix | type) != "object" then "there is no mkvtoolnix"
      else .mkvtoolnix
        | lacks("mkvtoolnix"; "version"; word),
          (.portable | whole("mkvtoolnix.portable")),
          (.source | whole("mkvtoolnix.source")),
          (.recipes | recipes("mkvtoolnix.recipes")),
          if (.library_sources | type) != "array" or .library_sources == []
          then "mkvtoolnix.library_sources is not a list with entries"
          else .library_sources | to_entries[]
            | "mkvtoolnix.library_sources[\(.key)]" as $at | .value | library($at)
          end,
          if (.not_inside | type) != "array" then "mkvtoolnix.not_inside is not a list"
          else .not_inside | to_entries[] | "mkvtoolnix.not_inside[\(.key)]" as $at | .value | other($at)
          end,
          ([.library_sources[].file, (.portable.url, .source.url | split("/") | last),
            "mxe-\(.recipes.commit[0:9]).tar"]
            | group_by(.)[] | select(length > 1) | "two files are named \(.[0])"),
          ([.library_sources[].name, .not_inside[].name]
            | group_by(.)[] | select(length > 1) | "two entries are named \(.[0])")
      end;
    first(problems) // "ok"')"
  [ "$wrong" = ok ] || error "${wrong:-there is no mkvtoolnix} in $manifest"
}

# Reads what every subcommand needs from the manifest. libraries holds one line for each entry of library_sources, its
# name, version, recipe, file, url and sha256, with a tab between two.
commit="" recipes_tar="" recipes_sha="" libraries=""
read_manifest() {
  command -v jq >/dev/null 2>&1 || error "jq is not on PATH"
  [ -f "$manifest" ] || error "the manifest $manifest is not a file"
  check_manifest
  commit="$(query .mkvtoolnix.recipes.commit)"
  recipes_tar="mxe-${commit:0:9}.tar"
  recipes_sha="$(query .mkvtoolnix.recipes.sha256)"
  libraries="$(query '.mkvtoolnix.library_sources[] | [.name, .version, .recipe, .file, .url, .sha256] | @tsv')"
}

cmd_list() {
  query '.mkvtoolnix.library_sources[] | "\(.sha256)  \(.file)"'
  echo "$recipes_sha  $recipes_tar"
}

# fetch_one <downloads> <url> <sha256> <file>: leaves <downloads>/<file> with that hash, or returns 1 and says why,
# with no file of that name left.
fetch_one() {
  local url="$2" want="$3" file="$4" path="$1/$4" got
  [ ! -f "$path" ] || [ "$(file_sha256 "$path")" != "$want" ] || return 0
  rm -f "$path" "$path.part"
  if ! curl --fail --location --silent --show-error --retry 3 --retry-all-errors --output "$path.part" -- "$url"; then
    rm -f "$path.part"
    echo "$file: could not be fetched from $url" >&2
    return 1
  fi
  got="$(file_sha256 "$path.part")"
  if [ "$got" != "$want" ]; then
    rm -f "$path.part"
    echo "$file: what $url serves has SHA-256 $got, the manifest $want" >&2
    return 1
  fi
  mv -f "$path.part" "$path"
}

# The downloads that run or have run, the first $waited of them finished, and whether one of them failed. bash 3.2 has
# no wait for any one of them, so the oldest is waited for.
pids=()
waited=0
failed=0

wait_oldest() {
  wait "${pids[$waited]}" || failed=1
  waited=$((waited + 1))
}

# start <fetch_one's arguments>: runs fetch_one beside the others, four at most.
start() {
  fetch_one "$@" < /dev/null &
  pids[${#pids[@]}]=$!
  [ $((${#pids[@]} - waited)) -lt 4 ] || wait_oldest
}

# recipes_part <git's folder> <url> <path>: leaves <path>.part, git archive's own of the one commit, or returns 1.
recipes_part() {
  local repository="$1" url="$2" path="$3"
  if ! git --git-dir="$repository" init --quiet --bare ||
    ! GIT_TERMINAL_PROMPT=0 git --git-dir="$repository" fetch --quiet --depth 1 -- "$url" "$commit"; then
    echo "$recipes_tar: git could not fetch $commit from $url" >&2
    return 1
  fi
  # The settings that would change the archive's bytes are set, whatever this machine's are.
  if ! git --git-dir="$repository" -c core.autocrlf=false -c core.eol=lf -c core.attributesFile=/dev/null \
    -c tar.umask=0002 archive --format=tar --prefix="mxe-${commit:0:9}/" "$commit" > "$path.part"; then
    echo "$recipes_tar: git could not make the archive of $commit" >&2
    return 1
  fi
}

# fetch_recipes <downloads>: leaves the recipes' archive there, or returns 1. There is no EXIT trap for git's folder:
# with one, bash 3.2 ends a script that uses an unset variable with status 0, and check must never do that.
fetch_recipes() {
  local path="$1/$recipes_tar" url got repository made=0
  [ ! -f "$path" ] || [ "$(file_sha256 "$path")" != "$recipes_sha" ] || return 0
  rm -f "$path" "$path.part"
  url="$(query .mkvtoolnix.recipes.url)"
  repository="$(mktemp -d)" || return 1
  recipes_part "$repository" "$url" "$path" || made=1
  rm -rf "$repository"
  if [ "$made" -ne 0 ]; then
    rm -f "$path.part"
    return 1
  fi
  got="$(file_sha256 "$path.part")"
  if [ "$got" != "$recipes_sha" ]; then
    rm -f "$path.part"
    echo "$recipes_tar: what git archive makes of $commit has SHA-256 $got, the manifest $recipes_sha" >&2
    return 1
  fi
  mv -f "$path.part" "$path"
}

cmd_fetch() {
  local downloads="$1" name version recipe file url sha whole
  command -v curl >/dev/null 2>&1 || error "curl is not on PATH"
  command -v git >/dev/null 2>&1 || error "git is not on PATH"
  mkdir -p -- "$downloads"
  while IFS=$'\t' read -r name version recipe file url sha; do
    start "$downloads" "$url" "$sha" "$file"
  done <<< "$libraries"
  whole="$(query '.mkvtoolnix | (.portable, .source) | [.url, .sha256] | @tsv')"
  while IFS=$'\t' read -r url sha; do
    start "$downloads" "$url" "$sha" "${url##*/}"
  done <<< "$whole"
  while [ "$waited" -lt "${#pids[@]}" ]; do
    wait_oldest
  done
  fetch_recipes "$downloads" || failed=1
  [ "$failed" -eq 0 ] || exit 1
}

# What check has found to differ, and what it looks in.
differences=0
program=""
recipes_archive=""
known=""

differs() {
  echo "$*" >&2
  differences=$((differences + 1))
}

# Returns 0 when the program holds the text, 1 when not. A program that cannot be searched ends the run.
in_program() {
  local status=0
  LC_ALL=C grep -aqF -- "$1" "$program" || status=$?
  [ "$status" -le 1 ] || error "grep could not search $program"
  return "$status"
}

# Prints a file of the recipes with its continued lines joined; returns 1 when the recipes hold no such file.
recipes_file() {
  tar -xOf "$recipes_archive" "mxe-${commit:0:9}/$1" 2>/dev/null | awk '
    { sub(/\r$/, "") }
    /\\$/ { sub(/\\$/, ""); held = held $0 " "; next }
    { print held $0; held = "" }
    END { if (held != "") print held }'
}

# recipe_field <a recipe's text> <field>: what the lines "$(PKG)_<field> := ..." give, one after another; returns 1 when
# there is no such line.
recipe_field() {
  awk -v start="\$(PKG)_$2" '
    index($0, start) == 1 {
      rest = substr($0, length(start) + 1)
      if (sub(/^[ \t]*:=/, "", rest)) { value = value " " rest; found = 1 }
    }
    END { if (!found) exit 1; print value }' <<< "$1"
}

# assignments <joined text> <variable> [<a variable that is passed over>]: one line for each line of the text that
# assigns to the variable or to one whose name starts with it, comments and indentation taken off: "need <line>" when
# it assigns to the variable itself with :=, =, += or ?=, "odd <line>" for any other but the passed-over one.
assignments() {
  awk -v variable="$2" -v passed="${3:-}" '
    function assigns(name) {
      return index($0, name) == 1 && substr($0, length(name) + 1) ~ /^[ \t]*(:=|=|\+=|\?=)/
    }
    {
      # A comment runs to the end of the line, from a "#" with no backslash before it.
      if (match($0, /[^\\]#/)) $0 = substr($0, 1, RSTART)
      sub(/^[ \t]+/, "")
      if (index($0, "#") == 1) next
      if (assigns(variable)) print "need " $0
      else if (passed != "" && assigns(passed)) next
      else if (index($0, variable) == 1) print "odd " $0
      else if ($0 ~ /^((override|export)[ \t]+)*define[ \t]/ && index($0, variable)) print "odd " $0
      else {
        # An assignment further on in the line: after override or export, in $(eval ...), for one target.
        rest = $0
        while (at = index(rest, variable)) {
          rest = substr(rest, at + length(variable))
          if (rest ~ /^([A-Za-z0-9_]|\$\([A-Za-z0-9_]*\))*[ \t]*(::?:?=|\+=|\?=|!=|=)/) { print "odd " $0; break }
        }
      }
    }' <<< "$1"
}

# outside_groups <one assignment's value>: its words outside make's $(...) groups, nested ones included, one a line. A
# word with a group glued to it is left out whole. Returns 1 when a "$(" is not closed.
outside_groups() {
  awk '
    {
      word = ""; glued = 0; depth = 0
      for (i = 1; i <= length($0); i++) {
        c = substr($0, i, 1)
        if (depth > 0) { if (c == "(") depth++; else if (c == ")") depth-- }
        else if (substr($0, i, 2) == "$(") { depth = 1; glued = 1; i++ }
        else if (c == " " || c == "\t") {
          if (word != "" && !glued) print word
          word = ""; glued = 0
        } else word = word c
      }
      if (word != "" && !glued) print word
      if (depth > 0) open = 1
    }
    END { exit open }' <<< "$1"
}

# check_needs <who> <file of the recipes> <its joined text> <variable> [<a variable that is passed over>]: each word of
# each assignment to the variable must be in library_sources or in not_inside, cc apart.
check_needs() {
  local who="$1" file="$2" variable="$4" entries entry line words other found=0
  entries="$(assignments "$3" "$variable" "${5:-}")"
  while IFS= read -r entry; do
    line="${entry#* }"
    case "$entry" in
      "odd "*) differs "$who: $file has a line on its needs that is not read: $line" ;;
      "need "*)
        found=1
        if ! words="$(outside_groups "${line#*=}")"; then
          differs "$who: $file has a \$( that is not closed: $line"
          continue
        fi
        while IFS= read -r other; do
          case "$other" in
            '' | cc) continue ;;
          esac
          grep -qxF -- "$other" <<< "$known" ||
            differs "$who needs $other, which is neither in library_sources nor in not_inside"
        done <<< "$words"
        ;;
    esac
  done <<< "$entries"
  [ "$found" -eq 1 ] || differs "$who: $file has no $variable line"
}

# check_recipe <name> <version> <sha256> <recipe>
check_recipe() {
  local name="$1" version="$2" sha="$3" recipe="$4" text their_version their_sha
  if ! text="$(recipes_file "$recipe")"; then
    differs "$name: the recipes hold no $recipe"
    return 0
  fi
  if ! their_version="$(recipe_field "$text" VERSION)"; then
    differs "$name: $recipe has no \$(PKG)_VERSION line"
  elif ! their_sha="$(recipe_field "$text" CHECKSUM)"; then
    differs "$name: $recipe has no \$(PKG)_CHECKSUM line"
  else
    read -r their_version <<< "$their_version"
    read -r their_sha <<< "$their_sha"
    [ "$their_version" = "$version" ] && [ "$their_sha" = "$sha" ] ||
      differs "$name: the recipe says $their_version $their_sha, the manifest $version $sha"
  fi
  # make's own names, taken as they are.
  # shellcheck disable=SC2016
  check_needs "$name" "$recipe" "$text" '$(PKG)_DEPS' '$(PKG)_DEPS_$(BUILD)'
}

# entry_marks <library_sources or not_inside> <index>: prints that entry's marks, one a line.
entry_marks() {
  # The $ names are jq's.
  # shellcheck disable=SC2016
  query --arg list "$1" --argjson i "$2" '.mkvtoolnix[$list][$i].marks[]'
}

check_branch() {
  local branch found status=0
  branch="$(query .mkvtoolnix.recipes.branch)"
  found="$(LC_ALL=C grep -aoE 'usr-master-[A-Za-z0-9._-]+' "$program")" || status=$?
  [ "$status" -le 1 ] || error "grep could not search $program"
  found="$(printf '%s\n' "$found" | LC_ALL=C sort -u)"
  [ "$found" != "usr-$branch" ] || return 0
  found="${found//$'\n'/, }"
  differs "mkvmerge.exe names the recipe folders ${found:-none}, not usr-$branch"
}

# Every entry of library_sources, and as many as the list holds: the count that check prints is the loop's own.
looked=0
check_libraries() {
  local name version recipe file url sha marks mark listed
  while IFS=$'\t' read -r name version recipe file url sha; do
    check_recipe "$name" "$version" "$sha" "$recipe"
    marks="$(entry_marks library_sources "$looked")"
    while IFS= read -r mark; do
      [ -z "$mark" ] || in_program "$mark" || differs "mkvmerge.exe does not hold $name's mark \"$mark\""
    done <<< "$marks"
    looked=$((looked + 1))
  done <<< "$libraries"
  listed="$(query '.mkvtoolnix.library_sources | length')"
  [ "$looked" -eq "$listed" ] || error "check looked at $looked of the $listed entries of library_sources"
}

check_not_inside() {
  local others name instead marks mark i=0 listed
  listed="$(query '.mkvtoolnix.library_sources[].name')"
  others="$(query '.mkvtoolnix.not_inside[] | [.name, .instead // ""] | @tsv')"
  while IFS=$'\t' read -r name instead; do
    [ -n "$name" ] || continue
    marks="$(entry_marks not_inside "$i")"
    while IFS= read -r mark; do
      if [ -n "$mark" ] && in_program "$mark"; then
        differs "mkvmerge.exe holds \"$mark\", and $name is in not_inside"
      fi
    done <<< "$marks"
    [ -z "$instead" ] || grep -qxF -- "$instead" <<< "$listed" ||
      differs "$name stands for $instead, which library_sources does not list"
    i=$((i + 1))
  done <<< "$others"
}

# The program's own needs: build.sh's MKVTOOLNIX_DEPENDENCIES lines.
check_program_needs() {
  local text
  if ! text="$(recipes_file build.sh)"; then
    differs "mkvmerge: the recipes hold no build.sh"
  else
    check_needs mkvmerge build.sh "$text" MKVTOOLNIX_DEPENDENCIES
  fi
}

cmd_check() {
  local got
  program="$2"
  recipes_archive="$1/$recipes_tar"
  command -v tar >/dev/null 2>&1 || error "tar is not on PATH"
  [ -f "$program" ] || error "$program is not a file"
  got="$(file_sha256 "$recipes_archive")"
  if [ "$got" != "$recipes_sha" ]; then
    echo "$recipes_tar: has SHA-256 $got, the manifest $recipes_sha" >&2
    exit 1
  fi
  known="$(query '.mkvtoolnix | (.library_sources[], .not_inside[]) | .name')"
  check_branch
  check_libraries
  check_program_needs
  check_not_inside
  [ "$differences" -eq 0 ] || exit 1
  echo "mkvmerge.exe and the recipes agree with the list: $looked libraries"
}

case "${1:-}" in
  list)
    [ "$#" -eq 1 ] || usage
    read_manifest
    cmd_list
    ;;
  fetch)
    [ "$#" -eq 2 ] || usage
    read_manifest
    cmd_fetch "$2"
    ;;
  check)
    [ "$#" -eq 3 ] || usage
    read_manifest
    cmd_check "$2" "$3"
    ;;
  *)
    usage
    ;;
esac
