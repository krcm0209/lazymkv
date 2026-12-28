#!/usr/bin/env bash
# The self-test of packaging/mkvmerge/libraries.sh. It makes two archives, a made-up MKVToolNix portable archive and
# source, a recipes repository (two .mk files and a build.sh) and a made-up program in a temporary folder, and fills
# their hashes and file:// addresses into a copy of fixtures/tools.json. It needs no network. Its git calls read no
# configuration of the user's or the machine's.
# The cases: list, over fixtures/tools.json as committed, prints fixtures/SOURCES.txt byte for byte; fetch into an
# empty folder leaves the five files, keeps what is right, replaces what is not and refuses an address that serves
# other bytes or none; check agrees over the matching set and says what differs, in exact words, when the program, a
# recipe or the manifest differs; a need counts however its line is written, and check does not agree when it could not
# look (a recipe or a line of it missing, another assignment to the needs, a group that is not closed); a broken
# manifest is exit 2.
# Prints "mkvmerge self-test: <n> passed" and exits 0 when every case passes; exits 1 at the first failure, with the
# expected and the printed output.
# Needs bash, git, jq, tar with xz, curl, and sha256sum or shasum.
# Usage: bash packaging/mkvmerge/selftest.sh
set -euo pipefail
[ "$#" -eq 0 ] || { echo "usage: bash packaging/mkvmerge/selftest.sh" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script="$here/libraries.sh"
fixtures="$here/fixtures"

work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT

# The made-up repository below is committed to and fetched from without anybody's git settings.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=made-up GIT_AUTHOR_EMAIL=made-up@made.invalid
export GIT_COMMITTER_NAME=made-up GIT_COMMITTER_EMAIL=made-up@made.invalid

passed=0
fail_case() {
  echo "mkvmerge self-test: case $((passed + 1)) failed: $*" >&2
  exit 1
}
pass() { passed=$((passed + 1)); }

sha() {
  local line
  if command -v sha256sum >/dev/null 2>&1; then
    line="$(sha256sum < "$1")"
  else
    line="$(shasum -a 256 < "$1")"
  fi
  printf '%s' "${line%% *}"
}

# run <manifest> <arguments...>: sets out (stdout and stderr together, CR removed) and status.
out=""
status=0
run() {
  local manifest="$1"
  shift
  if out="$(MANIFEST="$manifest" bash "$script" "$@" 2>&1 | tr -d '\r')"; then
    status=0
  else
    status=$?
  fi
}

report() {
  {
    echo "expected exit $2 and output:"
    printf '%s\n' "$1"
    echo "got exit $status and output:"
    printf '%s\n' "$out"
  } >&2
}

# check <manifest> <expected output> <expected exit> <arguments...>
check() {
  local manifest="$1" want_out="$2" want_status="$3"
  shift 3
  run "$manifest" "$@"
  if [ "$out" != "$want_out" ] || [ "$status" -ne "$want_status" ]; then
    report "$want_out" "$want_status"
    fail_case "libraries.sh $* with ${manifest##*/}"
  fi
  pass
}

# holds <manifest> <expected line> <expected exit> <arguments...>: like check, for output that also holds what curl or
# git said, in words that differ between their versions: the expected line must be one whole line of the output.
holds() {
  local manifest="$1" want_line="$2" want_status="$3"
  shift 3
  run "$manifest" "$@"
  if [ "$status" -ne "$want_status" ] || ! grep -qxF -- "$want_line" <<< "$out"; then
    report "... $want_line ..." "$want_status"
    fail_case "libraries.sh $* with ${manifest##*/}"
  fi
  pass
}

# --- the made-up files that are served ---

served="$work/served"
mkdir -p "$served" "$work/tree/made-a-1.0" "$work/tree/made-b-2.0" "$work/tree/mkvtoolnix-9.9/lib/made-own"
printf 'made-a, a made-up licence\n' > "$work/tree/made-a-1.0/LICENSE"
printf 'made-b, a made-up licence\n' > "$work/tree/made-b-2.0/LICENSE"
printf 'made-own, a made-up licence\n' > "$work/tree/mkvtoolnix-9.9/lib/made-own/LICENSE"
a_file="made-a-1.0.tar.gz"
b_file="made-b-2.0.tar.gz"
portable_file="made-mkvtoolnix-64-bit-9.9.7z"
source_file="made-mkvtoolnix-9.9.tar.xz"
tar -czf "$served/$a_file" -C "$work/tree" made-a-1.0
tar -czf "$served/$b_file" -C "$work/tree" made-b-2.0
tar -cJf "$served/$source_file" -C "$work/tree" mkvtoolnix-9.9
printf 'lazymkv mkvmerge self-test: a made-up portable archive\n' > "$served/$portable_file"
a_sha="$(sha "$served/$a_file")"
b_sha="$(sha "$served/$b_file")"

# make_recipes <made-a's needs> <made-b's line of needs> <build.sh's lines>: makes the recipes repository anew and
# sets commit, tar_name and tar_sha to what git archive makes of its one commit.
commit=""
tar_name=""
tar_sha=""
repo="$work/mxe"
make_recipes() {
  local a_needs="$1" b_line="$2" build_lines="$3"
  rm -rf "${repo:?}"
  mkdir -p "$repo/src"
  git init -q "$repo"
  cat > "$repo/src/made-a.mk" <<EOF
PKG             := made-a
\$(PKG)_VERSION  := 1.0
\$(PKG)_CHECKSUM := $a_sha
\$(PKG)_DEPS     := $a_needs
\$(PKG)_DEPS_\$(BUILD) := made-native
\$(PKG)_OO_DEPS_\$(BUILD) := made-order
# \$(PKG)_DEPS += made-comment
\$(PKG)_DEPS     += made-b # not made-comment
\$(PKG)_SAYS    := \$(\$(PKG)_DEPS)
EOF
  cat > "$repo/src/made-b.mk" <<EOF
PKG             := made-b
\$(PKG)_VERSION  := 2.0
\$(PKG)_CHECKSUM := $b_sha
$b_line
EOF
  cat > "$repo/build.sh" <<EOF
#!/bin/zsh
cat > settings.mk <<END
$build_lines
LOCAL_PKG_LIST=\\\$(MKVTOOLNIX_DEPENDENCIES)
END
EOF
  git -C "$repo" add -A
  git -C "$repo" commit -q -m recipes
  commit="$(git -C "$repo" rev-parse HEAD)"
  tar_name="mxe-${commit:0:9}.tar"
  git -C "$repo" archive --format=tar --prefix="mxe-${commit:0:9}/" "$commit" > "$work/$tar_name"
  tar_sha="$(sha "$work/$tar_name")"
}

# made-a's needs: made-b and made-d, over two lines, with everything that is no need of the program around them: the
# compiler, a tool of the build machine and what only a shared build needs.
a_needs="cc made-b \$(BUILD)~made-tool \\
                   made-d \$(if \$(findstring shared,\$(MXE_TARGETS)), made-shared)"
b_needs="\$(PKG)_DEPS     := cc"
build_first="MKVTOOLNIX_DEPENDENCIES=made-a made-b"
build_more="MKVTOOLNIX_DEPENDENCIES+=made-d"
build_lines="$build_first
$build_more"

# fill <manifest to write>: fixtures/tools.json with the served files' addresses and hashes and the recipes'.
fill() {
  jq --arg served "file://$served" --arg repo "file://$repo" --arg commit "$commit" --arg tar "$tar_sha" \
    --arg a "$a_sha" --arg b "$b_sha" --arg portable "$(sha "$served/$portable_file")" \
    --arg source "$(sha "$served/$source_file")" '
    .mkvtoolnix |= (
      .portable = { url: "\($served)/made-mkvtoolnix-64-bit-9.9.7z", sha256: $portable }
      | .source = { url: "\($served)/made-mkvtoolnix-9.9.tar.xz", sha256: $source }
      | .recipes |= (.url = $repo | .commit = $commit | .sha256 = $tar)
      | .library_sources[0] |= (.url = "\($served)/made-a-1.0.tar.gz" | .sha256 = $a)
      | .library_sources[1] |= (.url = "\($served)/made-b-2.0.tar.gz" | .sha256 = $b))' \
    "$fixtures/tools.json" > "$1"
}

# changed <jq filter>: a copy of the matching manifest with one change; sets made to its path.
changes=0
made=""
changed() {
  changes=$((changes + 1))
  made="$work/changed-$changes.json"
  jq "$1" "$manifest" > "$made"
}

# --- case 1: list, over the fixture as committed ---

MANIFEST="$fixtures/tools.json" bash "$script" list > "$work/list" || fail_case "list over the fixture failed"
cmp -s "$work/list" "$fixtures/SOURCES.txt" || {
  diff "$fixtures/SOURCES.txt" "$work/list" >&2 || true
  fail_case "list over the fixture is not fixtures/SOURCES.txt"
}
pass

make_recipes "$a_needs" "$b_needs" "$build_lines"
manifest="$work/tools.json"
fill "$manifest"
first_tar="$tar_name"
first_commit="$commit"
first_tar_sha="$tar_sha"

# --- cases 2 and 3: fetch ---

dl="$work/dl"
# The five files and nothing else, each with its bytes.
five_files() {
  local listed wanted name
  listed="$(cd "$dl" && LC_ALL=C ls -A)"
  wanted="$(printf '%s\n' "$a_file" "$b_file" "$portable_file" "$source_file" "$first_tar" | LC_ALL=C sort)"
  [ "$listed" = "$wanted" ] || fail_case "fetch left these files: $listed"
  for name in "$a_file" "$b_file" "$portable_file" "$source_file"; do
    cmp -s "$dl/$name" "$served/$name" || fail_case "$name is not what is served"
  done
  [ "$(sha "$dl/$first_tar")" = "$first_tar_sha" ] || fail_case "$first_tar is not git's archive"
}

check "$manifest" "" 0 fetch "$dl"
five_files

mv "$served" "$served.away"
mv "$repo" "$repo.away"
check "$manifest" "" 0 fetch "$dl"
mv "$served.away" "$served"
mv "$repo.away" "$repo"
five_files

# Wrong bytes under a right name are fetched again, the recipes too.
printf 'wrong\n' > "$dl/$a_file"
printf 'wrong\n' > "$dl/$first_tar"
check "$manifest" "" 0 fetch "$dl"
five_files

# An address that serves other bytes: exit 1, the file is named, and nothing is left under its name.
cp "$served/$b_file" "$work/b.kept"
printf 'other bytes\n' > "$served/$b_file"
other_sha="$(sha "$served/$b_file")"
printf 'wrong\n' > "$dl/$b_file"
check "$manifest" \
  "$b_file: what file://$served/$b_file serves has SHA-256 $other_sha, the manifest $b_sha" 1 fetch "$dl"
[ ! -e "$dl/$b_file" ] && [ ! -e "$dl/$b_file.part" ] || fail_case "a file with a wrong hash was left"
rm "$served/$b_file"
holds "$manifest" "$b_file: could not be fetched from file://$served/$b_file" 1 fetch "$dl"
[ ! -e "$dl/$b_file" ] && [ ! -e "$dl/$b_file.part" ] || fail_case "a file that could not be fetched was left"
cp "$work/b.kept" "$served/$b_file"
check "$manifest" "" 0 fetch "$dl"
five_files

zeros="$(printf '%064d' 0)"
changed ".mkvtoolnix.recipes.sha256 = \"$zeros\""
rm "$dl/$first_tar"
check "$made" "$first_tar: what git archive makes of $first_commit has SHA-256 $first_tar_sha, the manifest $zeros" 1 \
  fetch "$dl"
[ ! -e "$dl/$first_tar" ] && [ ! -e "$dl/$first_tar.part" ] || fail_case "recipes with a wrong hash were left"
changed ".mkvtoolnix.recipes.url = \"file://$work/no-repository\""
holds "$made" "$first_tar: git could not fetch $first_commit from file://$work/no-repository" 1 fetch "$dl"
[ ! -e "$dl/$first_tar" ] && [ ! -e "$dl/$first_tar.part" ] || fail_case "recipes that were not fetched were left"
check "$manifest" "" 0 fetch "$dl"
five_files

# --- case 4: check over the matching set ---

# program <file> <recipe folders' name, or nothing> <marks...>: a made-up program with NUL bytes between its texts.
program() {
  local file="$1" folder="$2" mark
  shift 2
  printf 'MZ\000\000' > "$file"
  [ -z "$folder" ] || printf '/opt/mxe/%s/x86_64-w64-mingw32.static/include/made.hpp\000' "$folder" >> "$file"
  for mark in "$@"; do
    printf '%s\000' "$mark" >> "$file"
  done
}
mark_a="made-a 1.0 says hello"
mark_a2="-made-a: 100% [sure]"
mark_b="made-b 2.0's own words"
folder=usr-master-made-1
exe="$work/mkvmerge.exe"
program "$exe" "$folder" "$mark_a" "$mark_a2" "$mark_b"
agree="mkvmerge.exe and the recipes agree with the list: 2 libraries"
check "$manifest" "$agree" 0 check "$dl" "$exe"

# A library with no mark and a reason for that.
changed '.mkvtoolnix.library_sources[1] |= (.marks = [] | .why = "it has no words of its own")'
check "$made" "$agree" 0 check "$dl" "$exe"

# The recipes are read only when their hash is right.
changed ".mkvtoolnix.recipes.sha256 = \"$zeros\""
check "$made" "$first_tar: has SHA-256 $first_tar_sha, the manifest $zeros" 1 check "$dl" "$exe"
check "$manifest" "libraries: $work/no-program is not a file" 2 check "$dl" "$work/no-program"
check "$manifest" "libraries: $work/$first_tar.none/$first_tar is not a file" 2 check "$work/$first_tar.none" "$exe"

# --- case 5: the program names other recipe folders ---

program "$work/other.exe" usr-master-other "$mark_a" "$mark_a2" "$mark_b"
check "$manifest" "mkvmerge.exe names the recipe folders usr-master-other, not $folder" 1 check "$dl" "$work/other.exe"
program "$work/both.exe" "$folder" "$mark_a" "$mark_a2" "$mark_b" "/opt/mxe/usr-master-other/include"
check "$manifest" "mkvmerge.exe names the recipe folders $folder, usr-master-other, not $folder" 1 \
  check "$dl" "$work/both.exe"
program "$work/nameless.exe" "" "$mark_a" "$mark_a2" "$mark_b"
check "$manifest" "mkvmerge.exe names the recipe folders none, not $folder" 1 check "$dl" "$work/nameless.exe"

# --- case 6: a recipe's version or hash differs ---

changed '.mkvtoolnix.library_sources[0].version = "1.1"'
check "$made" "made-a: the recipe says 1.0 $a_sha, the manifest 1.1 $a_sha" 1 check "$dl" "$exe"
changed ".mkvtoolnix.library_sources[1].sha256 = \"$zeros\""
check "$made" "made-b: the recipe says 2.0 $b_sha, the manifest 2.0 $zeros" 1 check "$dl" "$exe"

# --- case 7: the marks ---

program "$work/unmarked.exe" "$folder" "$mark_a" "$mark_b"
check "$manifest" "mkvmerge.exe does not hold made-a's mark \"$mark_a2\"" 1 check "$dl" "$work/unmarked.exe"
program "$work/more.exe" "$folder" "$mark_a" "$mark_a2" "$mark_b" "made-d was here"
check "$manifest" "mkvmerge.exe holds \"made-d was here\", and made-d is in not_inside" 1 check "$dl" "$work/more.exe"

# --- case 8: the needs ---

# other_recipes <made-a's needs> <made-b's line of needs> <build.sh's lines>: the recipes anew, their manifest in
# $work/variant.json and their archive in the folder $work/variant.
variant="$work/variant"
other_recipes() {
  make_recipes "$1" "$2" "$3"
  rm -rf "${variant:?}"
  mkdir -p "$variant"
  cp "$work/$tar_name" "$variant/"
  fill "$work/variant.json"
}
unlisted="which is neither in library_sources nor in not_inside"
# differs <expected output> <made-a's needs> <made-b's line of needs> <build.sh's lines>
differs() {
  other_recipes "$2" "$3" "$4"
  check "$work/variant.json" "$1" 1 check "$variant" "$exe"
}
differs "made-a needs made-c, $unlisted" "made-c $a_needs" "$b_needs" "$build_lines"
differs "mkvmerge needs made-c, $unlisted" "$a_needs" "$b_needs" "$build_first made-c
$build_more"
differs "mkvmerge needs made-c, $unlisted" "$a_needs" "$b_needs" "$build_first
$build_more made-c"

changed '.mkvtoolnix.not_inside += [{ name: "made-e", why: "a name only", marks: [], instead: "made-f" }]'
check "$made" "made-e stands for made-f, which library_sources does not list" 1 check "$dl" "$exe"
changed '.mkvtoolnix.not_inside += [{ name: "made-e", why: "a name only", marks: [], instead: "made-b" }]'
check "$made" "$agree" 0 check "$dl" "$exe"

# What check cannot read is never taken for agreement.
differs "made-b: src/made-b.mk has no \$(PKG)_DEPS line" "$a_needs" "# nothing" "$build_lines"
differs "mkvmerge: build.sh has no MKVTOOLNIX_DEPENDENCIES line" "$a_needs" "$b_needs" "# nothing"
# A need counts wherever make would take it from. shared is what only a shared build needs.
shared="\$(if \$(findstring shared,\$(MXE_TARGETS)), made-shared)"
of_b="made-b needs made-c, $unlisted"
# A later line, after one that ends in a group.
differs "$of_b" "$a_needs" "\$(PKG)_DEPS     := cc $shared
\$(PKG)_DEPS     += made-c" "$build_lines"
# A word after a group.
differs "$of_b" "$a_needs" "\$(PKG)_DEPS     := cc $shared made-c" "$build_lines"
differs "mkvmerge needs made-c, $unlisted" "$a_needs" "$b_needs" "$build_lines
MKVTOOLNIX_DEPENDENCIES+=\$(if x,y) made-c"
# Indented lines, and every way of assigning.
differs "$of_b" "$a_needs" "$b_needs
ifeq (1,1)
  \$(PKG)_DEPS += made-c
endif" "$build_lines"
differs "$of_b" "$a_needs" "\$(PKG)_DEPS = cc made-c" "$build_lines"
differs "$of_b" "$a_needs" "\$(PKG)_DEPS ?= cc made-c" "$build_lines"
differs "mkvmerge needs made-c, $unlisted" "$a_needs" "$b_needs" "$build_lines
  MKVTOOLNIX_DEPENDENCIES+=made-c"
differs "mkvmerge needs made-c, $unlisted" "$a_needs" "$b_needs" "$build_lines
MKVTOOLNIX_DEPENDENCIES := made-c"
differs "mkvmerge needs made-c, $unlisted" "$a_needs" "$b_needs" "$build_lines
MKVTOOLNIX_DEPENDENCIES ?= made-c"
# Any other assignment to the needs is not read, and says so.
unread="made-b: src/made-b.mk has a line on its needs that is not read:"
differs "$unread \$(PKG)_DEPS_\$(TARGET) := made-c" "$a_needs" "$b_needs
\$(PKG)_DEPS_\$(TARGET) := made-c" "$build_lines"
differs "$unread override \$(PKG)_DEPS += made-c" "$a_needs" "$b_needs
  override \$(PKG)_DEPS += made-c" "$build_lines"
differs "$unread define \$(PKG)_DEPS" "$a_needs" "$b_needs
define \$(PKG)_DEPS
made-c
endef" "$build_lines"
# Nor is a group that is not closed.
differs "made-b: src/made-b.mk has a \$( that is not closed: \$(PKG)_DEPS     := cc \$(if x, made-c" \
  "$a_needs" "\$(PKG)_DEPS     := cc \$(if x, made-c" "$build_lines"
differs "mkvmerge: build.sh has a \$( that is not closed: MKVTOOLNIX_DEPENDENCIES+=\$(if x made-c" \
  "$a_needs" "$b_needs" "$build_lines
MKVTOOLNIX_DEPENDENCIES+=\$(if x made-c"

make_recipes "$a_needs" "$b_needs" "$build_lines"
fill "$manifest"
rm -rf "${dl:?}"
first_tar="$tar_name"
MANIFEST="$manifest" bash "$script" fetch "$dl" || fail_case "fetch failed"
changed '.mkvtoolnix.library_sources[1].recipe = "src/made-z.mk"'
check "$made" "made-b: the recipes hold no src/made-z.mk" 1 check "$dl" "$exe"

# --- case 9: two problems at once ---

program "$work/two.exe" usr-master-other "$mark_a" "$mark_a2"
check "$manifest" "mkvmerge.exe names the recipe folders usr-master-other, not $folder
mkvmerge.exe does not hold made-b's mark \"$mark_b\"" 1 check "$dl" "$work/two.exe"

# --- case 10: a broken manifest ---

# broken <jq filter> <what is wrong>
broken() {
  changed "$1"
  check "$made" "libraries: $2 in $made" 2 list
  check "$made" "libraries: $2 in $made" 2 check "$dl" "$exe"
}
broken 'del(.mkvtoolnix.library_sources[0].file)' "mkvtoolnix.library_sources[0] has no file"
broken '.mkvtoolnix.library_sources[1].file = .mkvtoolnix.library_sources[0].file' "two files are named $a_file"
broken '.mkvtoolnix.library_sources[0].file = "a/made-a-1.0.tar.gz"' \
  "mkvtoolnix.library_sources[0] has a file that is not a plain name"
broken 'del(.mkvtoolnix.not_inside[0].why)' "mkvtoolnix.not_inside[0] has no why"
broken '.mkvtoolnix.library_sources[1].marks = []' "mkvtoolnix.library_sources[1] has no marks and no why"
# Nothing says where a not_inside entry without marks was looked for, unless another library stands for it.
broken '.mkvtoolnix.not_inside += [{ name: "made-e", why: "nobody looked", marks: [] }]' \
  "mkvtoolnix.not_inside[1] has no marks and no instead"
broken '.mkvtoolnix.not_inside[0].name = "made-b"' "two entries are named made-b"
broken '.mkvtoolnix.library_sources += [.mkvtoolnix.library_sources[1] | .file = "made-z.tar.gz"]' \
  "two entries are named made-b"
# A file that has the name of the recipes' archive or of one of MKVToolNix's would be written over.
broken ".mkvtoolnix.library_sources[0].file = \"$portable_file\"" "two files are named $portable_file"
broken '.mkvtoolnix.library_sources[0].sha256 = "ab"' \
  "mkvtoolnix.library_sources[0] has no sha256 of 64 lower-case hex digits"
broken '.mkvtoolnix.library_sources = []' "mkvtoolnix.library_sources is not a list with entries"
broken 'del(.mkvtoolnix.recipes.commit)' "mkvtoolnix.recipes has no commit of 40 lower-case hex digits"

# A manifest that jq cannot read, and a usage error.
printf '{' > "$work/not-json"
holds "$work/not-json" "libraries: jq could not read $work/not-json" 2 list
usage="usage: bash packaging/mkvmerge/libraries.sh list | fetch <downloads> | check <downloads> <mkvmerge.exe>"
check "$manifest" "$usage" 2
check "$manifest" "$usage" 2 check "$dl"

echo "mkvmerge self-test: $passed passed"
