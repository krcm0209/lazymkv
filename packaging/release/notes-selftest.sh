#!/usr/bin/env bash
# The self-test of packaging/release/notes.sh, which takes one version's text out of the changelog for the draft
# release. It runs the script over made-up changelogs written into a temporary folder and stops at the first case whose
# output (stdout and stderr together) or exit status differs from the expected one, printing both.
# The last case is about this checkout: once the root Cargo.toml's version is no longer 0.0.0, CHANGELOG.md must have
# that version's text. So a pull request that raises the version without it fails, and not only the tag after it.
# Prints "notes self-test: <n> passed" and exits 0 when every case passes; exits 1 at the first failure.
# Usage: bash packaging/release/notes-selftest.sh
set -euo pipefail
[ "$#" -eq 0 ] || { echo "usage: bash packaging/release/notes-selftest.sh" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$here/../.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

passed=0
# check <what the case shows> <expected output> <expected exit> <the script's arguments...>
check() {
  local what="$1" want_out="$2" want_status="$3" out status=0
  shift 3
  # The x keeps line feeds at the output's end, which $(...) would drop.
  out="$(bash "$here/notes.sh" "$@" 2>&1; status=$?; printf x; exit "$status")" || status=$?
  out="${out%x}"
  if [ "$out" != "$want_out" ] || [ "$status" -ne "$want_status" ]; then
    printf 'notes self-test: FAILED: %s\nexpected exit %s and:\n%s\ngot exit %s and:\n%s\n' \
      "$what" "$want_status" "$want_out" "$status" "$out" >&2
    exit 1
  fi
  passed=$((passed + 1))
}

log="$work/changelog.md"
cat > "$log" <<'EOF'
# Changelog

What changed.

## Not released yet

- Something new.

## 0x3x0

- A heading that only a pattern would take for 0.3.0.

## 0.2.0


- A second thing.

### Known limits

- One limit.


## 0.1.0-beta

- A trial.

## 0.1.0

- The first thing.
EOF
second=$'- A second thing.\n\n### Known limits\n\n- One limit.\n'
usage=$'usage: bash packaging/release/notes.sh <changelog> <version>\n'

check "a section, without the blank lines around it and with its sub-headings" "$second" 0 "$log" 0.2.0
check "the last section, up to the file's end" $'- The first thing.\n' 0 "$log" 0.1.0
check "a version that starts like another one" $'- A trial.\n' 0 "$log" 0.1.0-beta
check "a version without a section, its dots taken as dots" "refused: $log has no section \"## 0.3.0\""$'\n' 1 "$log" 0.3.0

sed $'s/$/\r/' "$log" > "$work/crlf.md"
check "a file with Windows line ends" "$second" 0 "$work/crlf.md" 0.2.0

{ cat "$log"; printf '\n## 0.2.0\n\n- Again.\n'; } > "$work/twice.md"
check "a version with two sections" "refused: $work/twice.md has 2 sections \"## 0.2.0\""$'\n' 1 "$work/twice.md" 0.2.0

printf '# Changelog\n\n## 0.2.0\n\n \t\n\n## 0.1.0\n\n- The first thing.\n' > "$work/empty.md"
check "a section without text" "refused: $work/empty.md's section \"## 0.2.0\" is empty"$'\n' 1 "$work/empty.md" 0.2.0

# In a code block neither a comment nor a heading ends a section or starts one.
cat > "$work/code.md" <<'EOF'
## 0.2.0

```sh
## a comment
## 0.1.0
```

- After the block.

## 0.1.0

- The first thing.
EOF
code=$'```sh\n## a comment\n## 0.1.0\n```\n\n- After the block.\n'
check "a section with a code block" "$code" 0 "$work/code.md" 0.2.0
check "a version whose heading is also in a code block" $'- The first thing.\n' 0 "$work/code.md" 0.1.0

check "no such file" "notes: $work/none.md is not a file"$'\n' 2 "$work/none.md" 0.1.0
check "no version" "$usage" 2 "$log"
check "an empty version" "$usage" 2 "$log" ""

# Read as the publish job of .github/workflows/release.yml reads it.
version="$(sed -n '/^\[workspace\.package\]$/,/^\[/s/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml")"
if [ -z "$version" ]; then
  echo "notes self-test: FAILED: the root Cargo.toml's [workspace.package] gives no version" >&2
  exit 1
fi
if [ "$version" != 0.0.0 ] && ! bash "$here/notes.sh" "$root/CHANGELOG.md" "$version" > /dev/null; then
  echo "notes self-test: FAILED: Cargo.toml's version is $version, and CHANGELOG.md has no text for it" >&2
  exit 1
fi
passed=$((passed + 1))

echo "notes self-test: $passed passed"
