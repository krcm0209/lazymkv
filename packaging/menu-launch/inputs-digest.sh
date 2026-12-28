#!/usr/bin/env bash
# Prints the digest of the launcher's build inputs (crates/menu-launch, the program that starts the menu driver inside
# its containment) as 64 lower-case hex digits and a newline: the SHA-256 (Secure Hash Algorithm 256) of these items,
# in this order, each written as its name and a line feed, its length in bytes as decimal digits and a line feed, then
# its bytes:
#   rust-toolchain.toml
#   .cargo/config.toml
#   Cargo.lock#lazymkv-menu-launch   the lock's [[package]] entry of lazymkv-menu-launch, without its
#                                    version = "..." line
#   Cargo.lock#windows-sys           the entry of windows-sys at the version the launcher's entry depends on (the lock
#                                    may hold several; "windows-sys 0.61.2" names one, a bare "windows-sys" is read
#                                    only when the lock holds exactly one)
#   Cargo.lock#windows-link          the entry of windows-link (the lock must hold exactly one)
#   Cargo.toml#workspace.package     the root Cargo.toml's [workspace.package] section, from its header to the next
#                                    header, without its version = "..." line (the launcher inherits edition, version
#                                    and publish from it; the lock does not record the edition)
#   Cargo.toml#workspace.windows-sys the one line of [workspace.dependencies] whose key is windows-sys (a table
#                                    spread over several lines is a failure: the script reads one line)
#   Cargo.toml#profile.release       every section of the root Cargo.toml whose header starts [profile.release, each
#                                    from its header to the next header, in file order; none at all is an item of
#                                    length 0, so that adding the first section moves the digest
#   crates/menu-launch/Cargo.toml
#   packaging/menu-launch/build.sh   the script that builds the shipped launcher (a flag added there changes it)
#   crates/menu-launch/src/...       every file under src/, in sub-folders too, named relative to ROOT with / and
#                                    sorted bytewise (LC_ALL=C sort)
# So a change to any one of them changes the digest, which un-verifies a recorded build; since each item carries its
# name and length, bytes moved from one item into the next change it too. The two version lines are left out so that a
# release's version bump does not ask for a new proof (ruling MR4-R5); for that to be true no source may read the
# version, so a file under src/ that holds the text CARGO_PKG_VERSION is a failure. Nothing else is an input: not the
# tests under crates/menu-launch/tests/, not another crate, not another package's lock entry, not a [profile.dev...]
# section.
# crates/menu-launch/build.rs is refused (cargo would run it unseen and the list has no place for it), and so are a
# .cargo/config and a rust-toolchain without .toml (cargo and rustup read each of them in place of the .toml file that
# is an input), and a symbolic link or anything but a regular file or a folder under src/ (cargo would compile what a
# link points to).
# The dependencies are followed one way only: the launcher's on windows-sys, windows-sys's on windows-link, and
# windows-link has none. A lock entry of the three that names anything more is refused, since a new version of that
# package would not move the digest. So is a [patch...] or [replace] section of the root Cargo.toml, with which cargo
# takes a dependency from another source. Whoever adds one adds it to this list first.
# A missing input, a lock entry that is not found (or found twice), a windows-sys version that cannot be decided and a
# src/ with no file are failures, never an empty item. Inside a git work tree (and with git on PATH) a file under src/
# that is untracked or ignored is a failure too, naming it, so that a stray file cannot slip into a digest unseen;
# the check is skipped only when ROOT has no .git entry or git is not installed, and a .git that git cannot read fails.
# The digest must be the same on Linux, macOS and Windows (Git Bash): .gitattributes keeps these inputs at LF on every
# checkout, so the files' bytes are hashed as they are and are never converted; what the tools print (wc's length, the
# hash line) goes through tr -d '\r', since a tool on Windows may end its lines with CRLF. The awk programs drop a
# trailing carriage return from a line only to match it, and print the line as it is.
# ROOT names the tree (default: the repository's root, found from this script's own folder), which exists so that the
# self-test can use made-up trees. Works with GNU sha256sum or with shasum -a 256.
# Exit 0 with the digest printed, 1 on any failure (with what failed on stderr, nothing on stdout), 2 on a usage error.
# Usage: bash packaging/menu-launch/inputs-digest.sh
set -euo pipefail
[ "$#" -eq 0 ] || { echo "usage: bash packaging/menu-launch/inputs-digest.sh" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="${ROOT:-$here/../..}"

fail() { echo "inputs-digest: $*" >&2; exit 1; }

[ -d "$root" ] || fail "the tree $root is not a folder"
root="$(cd "$root" && pwd)"

if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum; }
elif command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256; }
else
  fail "neither sha256sum nor shasum is on PATH"
fi

src=crates/menu-launch/src
for name in rust-toolchain.toml .cargo/config.toml Cargo.lock Cargo.toml crates/menu-launch/Cargo.toml \
  packaging/menu-launch/build.sh; do
  [ -f "$root/$name" ] || fail "the file $name is not a file in $root"
done
[ -d "$root/$src" ] || fail "the folder $src is not a folder in $root"

[ ! -e "$root/crates/menu-launch/build.rs" ] \
  || fail "crates/menu-launch/build.rs exists: cargo would run it unseen, and the digest has no place for it"
[ ! -e "$root/.cargo/config" ] \
  || fail ".cargo/config exists: cargo would read it in place of .cargo/config.toml, and the digest has no place for it"
[ ! -e "$root/rust-toolchain" ] \
  || fail "rust-toolchain exists: rustup would read it in place of the .toml, and the digest has no place for it"
section="$(awk '
  { line = $0; sub(/\r$/, "", line) }
  line ~ /^[ \t]*\[[ \t]*["\047]?(patch|replace)/ { print line; exit }
' "$root/Cargo.toml")" || fail "awk could not read Cargo.toml"
[ -z "$section" ] \
  || fail "Cargo.toml has $section: cargo would take a dependency from elsewhere, and the digest has no place for it"

# In a git work tree no file under src/ may be untracked or ignored (files are listed, names relative to ROOT). A tree
# with no .git entry (a made-up one) or no git on PATH is not checked; a .git that git cannot read is a failure.
if [ -e "$root/.git" ] && command -v git >/dev/null 2>&1; then
  git -C "$root" rev-parse --is-inside-work-tree >/dev/null 2>&1 \
    || fail "$root has a .git entry but git cannot read it, so the files under $src cannot be checked"
  stray="$( { git -C "$root" ls-files --others --exclude-standard -- "$src"
              git -C "$root" ls-files --others --ignored --exclude-standard -- "$src"; } | tr -d '\r')" \
    || fail "git could not list the files under $src"
  [ -z "$stray" ] || fail "untracked or ignored file(s) under $src, which would slip into the digest: $(printf '%s\n' "$stray" | tr '\n' ' ')"
fi

work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT
stream="$work/stream"
: > "$stream"

# add_item <name> <file>: appends the item to the stream: its name, its length in bytes, its bytes.
add_item() {
  local length
  # wc pads its number with spaces on some systems and may end its line with CRLF.
  length="$(wc -c < "$2" | tr -d ' \r')" || fail "cannot read the length of $1"
  case "$length" in
    '' | *[!0-9]*) fail "wc printed '$length' for $1, not a length" ;;
  esac
  { printf '%s\n%s\n' "$1" "$length"; cat "$2"; } >> "$stream" || fail "cannot read $1"
}

# lock_entry <name> <version or empty> <out file>: writes the lock's [[package]] entries of that name (and version)
# to the file, each from its [[package]] line up to the next header line, and fails unless there is exactly one.
lock_entry() {
  local count="$work/count" n
  awk -v want="$1" -v ver="$2" -v countfile="$count" '
    function flush() {
      if (inblk && nm == want && (ver == "" || vr == ver)) { printf "%s", buf; n++ }
      inblk = 0
    }
    { line = $0; sub(/\r$/, "", line) }
    line ~ /^\[/ { flush() }
    line == "[[package]]" { inblk = 1; buf = ""; nm = ""; vr = "" }
    inblk {
      buf = buf $0 "\n"
      if (nm == "" && line ~ /^name = "/) { nm = line; sub(/^name = "/, "", nm); sub(/".*$/, "", nm) }
      if (vr == "" && line ~ /^version = "/) { vr = line; sub(/^version = "/, "", vr); sub(/".*$/, "", vr) }
    }
    END { flush(); print n + 0 > countfile }
  ' "$root/Cargo.lock" > "$3" || fail "awk could not read Cargo.lock"
  n="$(tr -d ' \r\n' < "$count")"
  if [ "$n" = 0 ]; then
    fail "Cargo.lock has no entry named $1${2:+ at version $2}"
  elif [ "$n" != 1 ]; then
    fail "Cargo.lock has $n entries named $1${2:+ at version $2}, so which one counts cannot be decided"
  fi
}

# follows <entry file> <whose entry> <name or empty>: fails when the lock entry depends on anything but one package of
# that name (with an empty name: on anything), naming it.
follows() {
  local other
  other="$(awk -v keep="$3" '
    { line = $0; sub(/\r$/, "", line) }
    line ~ /^dependencies = \[/ { on = 1 }
    on {
      rest = line
      while (match(rest, /"[^"]*"/)) {
        dep = substr(rest, RSTART + 1, RLENGTH - 2); rest = substr(rest, RSTART + RLENGTH)
        name = dep; sub(/ .*$/, "", name)
        if (name != keep || n++) { print dep; exit }
      }
      if (line ~ /\]/) on = 0
    }
  ' "$1")" || fail "awk could not read $2"
  [ -z "$other" ] || fail "$2 depends on $other, which the digest does not follow"
}

# without_version <file>: prints the file without the lines that start version = ", a section's own version.
without_version() {
  awk '{ line = $0; sub(/\r$/, "", line) } line !~ /^version = "/ { print }' "$1"
}

add_item rust-toolchain.toml "$root/rust-toolchain.toml"
add_item .cargo/config.toml "$root/.cargo/config.toml"

lock_entry lazymkv-menu-launch "" "$work/launch.entry"
without_version "$work/launch.entry" > "$work/launch.item" || fail "awk could not read the launcher's lock entry"
add_item Cargo.lock#lazymkv-menu-launch "$work/launch.item"

# The version of windows-sys the launcher's entry depends on: "windows-sys 0.61.2" names it, a bare "windows-sys" does
# not (then the lock must hold only one). A dependency's second word after the version (its source) is ignored.
dep="$(awk '
  { line = $0; sub(/\r$/, "", line) }
  line ~ /^[ \t]*"windows-sys( [^"]*)?",?[ \t]*$/ {
    s = line; sub(/^[ \t]*"windows-sys/, "", s); sub(/".*$/, "", s); sub(/^ /, "", s); sub(/ .*$/, "", s)
    print "dep:" s; exit
  }
' "$work/launch.entry")" || fail "awk could not read the launcher's lock entry"
[ -n "$dep" ] || fail "the launcher's lock entry does not depend on windows-sys, so its version cannot be decided"
follows "$work/launch.entry" "the launcher's lock entry" windows-sys
lock_entry windows-sys "${dep#dep:}" "$work/sys.entry"
follows "$work/sys.entry" "the lock entry of windows-sys" windows-link
add_item Cargo.lock#windows-sys "$work/sys.entry"

lock_entry windows-link "" "$work/link.entry"
follows "$work/link.entry" "the lock entry of windows-link" ""
add_item Cargo.lock#windows-link "$work/link.entry"

# The root Cargo.toml's [workspace.package] section, header to the next header; it must exist.
awk '
  { line = $0; sub(/\r$/, "", line) }
  line ~ /^\[/ { on = (line ~ /^\[workspace\.package\][ \t]*(#.*)?$/); if (on) found = 1 }
  on { print }
  END { if (!found) exit 3 }
' "$root/Cargo.toml" > "$work/workspace.package" || fail "Cargo.toml has no [workspace.package] section"
without_version "$work/workspace.package" > "$work/package.item" || fail "awk could not read [workspace.package]"
add_item Cargo.toml#workspace.package "$work/package.item"

# The line of [workspace.dependencies] whose key is exactly windows-sys; exactly one, on one line.
awk '
  { line = $0; sub(/\r$/, "", line) }
  line ~ /^\[/ { on = (line ~ /^\[workspace\.dependencies\][ \t]*(#.*)?$/) }
  on && line ~ /^windows-sys[ \t]*=/ {
    v = line; sub(/^[^=]*=[ \t]*/, "", v)
    if ((v ~ /^\{/ && v !~ /\}/) || (v ~ /^\[/ && v !~ /\]/) || v ~ /"""/) bad = 1
    print $0; n++
  }
  END { if (n != 1) exit 3; if (bad) exit 4 }
' "$root/Cargo.toml" > "$work/workspace.sys" && sys_status=0 || sys_status=$?
case "$sys_status" in
  0) ;;
  4) fail "the windows-sys line of [workspace.dependencies] in Cargo.toml goes on over several lines; the script reads one" ;;
  *) fail "Cargo.toml has no single windows-sys line in [workspace.dependencies]" ;;
esac
add_item Cargo.toml#workspace.windows-sys "$work/workspace.sys"

# Every section of the root Cargo.toml whose header is [profile.release] or [profile.release.<something>]. A line that
# starts with [ ends a section; no array of the root Cargo.toml has a line that does.
awk '
  { line = $0; sub(/\r$/, "", line) }
  line ~ /^\[/ { on = (line ~ /^\[profile\.release[].]/) }
  on { print }
' "$root/Cargo.toml" > "$work/release.sections" || fail "awk could not read Cargo.toml"
add_item Cargo.toml#profile.release "$work/release.sections"

add_item crates/menu-launch/Cargo.toml "$root/crates/menu-launch/Cargo.toml"
add_item packaging/menu-launch/build.sh "$root/packaging/menu-launch/build.sh"

odd="$(cd "$root" && find "$src" ! -type f ! -type d | LC_ALL=C sort | tr -d '\r')" || fail "cannot list $src"
[ -z "$odd" ] || fail "under $src a symbolic link or another entry that is not a regular file or a folder: $(printf '%s\n' "$odd" | tr '\n' ' ')"
files="$(cd "$root" && find "$src" -type f | LC_ALL=C sort | tr -d '\r')" || fail "cannot list the files under $src"
[ -n "$files" ] || fail "the folder $src holds no file"
# grep exits 1 when no file holds the text; anything above that is its own failure.
reads="$(cd "$root" && grep -r -l -F CARGO_PKG_VERSION "$src")" && grep_status=0 || grep_status=$?
[ "$grep_status" -le 1 ] || fail "grep could not read the files under $src"
reads="$(printf '%s\n' "$reads" | tr -d '\r' | tr '\n' ' ')"
[ "$grep_status" -eq 1 ] \
  || fail "a version bump would change the program and not the digest: CARGO_PKG_VERSION is read in $reads"
while IFS= read -r name; do
  add_item "$name" "$root/$name"
done <<EOF
$files
EOF

line="$(sha256 < "$stream" | tr -d '\r')" || fail "hashing failed"
digest="${line%% *}"
case "$digest" in
  *[!0-9a-f]*) fail "the hash tool printed '$line', not a digest" ;;
esac
[ "${#digest}" -eq 64 ] || fail "the hash tool printed '$line', not a 64-digit digest"
printf '%s\n' "$digest"
