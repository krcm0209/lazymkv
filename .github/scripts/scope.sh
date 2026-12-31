#!/usr/bin/env bash
# Says in which jobs ci.yml tests a change, and holds the tests to it. docs/ci.md explains the rules.
#
# Usage, from the root of a checkout:
#   bash .github/scripts/scope.sh legs <event>       prints the test jobs as a JSON (JavaScript Object Notation) list
#   bash .github/scripts/scope.sh prune              deletes the files that no test reads
#   bash .github/scripts/scope.sh only <workflow>    deletes every file outside the workflow's pull request paths
#   bash .github/scripts/scope.sh selftest           checks the rules against this checkout
#
# A path that no rule names is tested on every system a pull request has, so a new file or crate needs no change here.
# Each test job runs prune before it builds, so a test that begins to need a file of the kind "unread" fails on the pull
# request that adds it. app.yml's job runs only, which does the same for its paths. The kind "text" has no such check.
set -euo pipefail

# The test jobs: the runner's system and, on Windows, which part of the tests it takes (ci.yml's test job).
linux='{"os":"ubuntu-24.04"}'
windows='{"os":"windows-latest","part":"engine"},{"os":"windows-latest","part":"rest"}'
macos='{"os":"macos-latest"}'

# The documents a test reads as text. The answer does not depend on the system, so Linux alone is enough.
text_documents=(docs/superpowers/specs/2026-10-04-lazymkv-design.md docs/phase1/rust-port-tests.md
  docs/phase5/app-status-words.md docs/phase5/app-review-words.md docs/phase5/review-words.md)

# Sets kind to what the tests of ci.yml need after a change of the path $1: unread, text or code.
set_kind() {
  local document
  for document in "${text_documents[@]}"; do
    if [ "$1" = "$document" ]; then kind=text; return; fi
  done
  case "$1" in
    docs/* | experiments/*) kind=unread ;;
    README.md | CONTRIBUTING.md | corpus/README.md | .github/dependabot.yml) kind=unread ;;
    # Workflows that check themselves when they change. Tests read ci.yml and release.yml.
    .github/workflows/app.yml | .github/workflows/ffmpeg.yml | .github/workflows/menu-launch.yml) kind=unread ;;
    .github/workflows/menu-runtime.yml | .github/scripts/app-start.ps1) kind=unread ;;
    *) kind=code ;;
  esac
}

# Prints the test jobs for the paths on standard input, each ended by a NUL.
legs_of() {
  local path legs='[]'
  while IFS= read -r -d '' path; do
    set_kind "$path"
    case "$kind" in
      code) legs="[$linux,$windows]"; break ;;
      text) legs="[$linux]" ;;
    esac
  done
  printf '%s\n' "$legs"
}

# A pull request is checked out as its merge into the base branch, so what it changes is the difference to the first
# parent. A run on main, or one started by hand, tests everything.
legs() {
  local changed
  if [ "$1" != pull_request ]; then
    printf '%s\n' "[$linux,$macos,$windows]"
    return
  fi
  git rev-parse --verify --quiet 'HEAD^2' >/dev/null || { echo "scope: HEAD is not a merge" >&2; exit 1; }
  changed="$(mktemp)"
  git diff --name-only --no-renames -z 'HEAD^1' HEAD > "$changed"
  echo "scope: the change's files:" >&2
  tr '\0' '\n' < "$changed" >&2
  legs_of < "$changed"
  rm "$changed"
}

prune() {
  local path
  git ls-files -z | while IFS= read -r -d '' path; do
    set_kind "$path"
    if [ "$kind" = unread ]; then printf '%s\0' "$path"; fi
  done | xargs -0 rm -f --
}

# Prints the paths of the workflow $1's trigger $2 (push or pull_request), one on each line. It reads a list with one
# entry on each line, as app.yml has it.
paths_of() {
  awk -v trigger="  $2:" '
    /^[^ #]/ { on = ($0 == "on:") }
    on && /^  [^ ]/ { here = ($0 == trigger) }
    on && here && /^      - / { gsub(/^      - '\''|'\''$/, ""); print }
  ' "$1"
}

# Whether the path $1 is in the list $2, whose only pattern is a folder's /** at the end.
in_paths() {
  local entry
  while IFS= read -r entry; do
    case "$entry" in
      */\*\*) case "$1" in "${entry%\*\*}"*) return 0 ;; esac ;;
      *) if [ "$1" = "$entry" ]; then return 0; fi ;;
    esac
  done <<< "$2"
  return 1
}

only() {
  local paths path
  paths="$(paths_of "$1" pull_request)"
  [ -n "$paths" ] || { echo "scope: $1 has no list of paths" >&2; exit 1; }
  git ls-files -z | while IFS= read -r -d '' path; do
    if ! in_paths "$path" "$paths"; then printf '%s\0' "$path"; fi
  done | xargs -0 rm -f --
}

# Prints the folders of the crates that the crate in $1 is built from, itself included.
crates_of() {
  local seen=" " todo="$1" next name
  while [ -n "$todo" ]; do
    next=""
    for name in $todo; do
      case "$seen" in *" $name "*) continue ;; esac
      seen="$seen$name "
      next="$next $(sed -nE 's|.*path = "\.\./([a-z-]+)".*|\1|p' "crates/$name/Cargo.toml" | tr '\n' ' ')"
    done
    todo="${next# }"
    [ -n "${todo// /}" ] || todo=""
  done
  printf '%s\n' "$seen"
}

# Prints the paths and the key of the first cache that the job `app` of the workflow $1 restores, one on each line.
cache_of() {
  awk '
    /^  [^ #]/ { job = ($0 == "  app:") }
    !job { next }
    /^      - / { here = 0 } # the next step
    /uses: actions\/cache\/restore@/ && !seen { seen = here = 1 }
    !here { next }
    taken && match($0, /[^ ]/) && RSTART > depth { print substr($0, RSTART); next }
    { taken = 0 }
    /^ +(path: [|]|key: >-)$/ { match($0, /[^ ]/); depth = RSTART; taken = 1; print substr($0, RSTART) }
  ' "$1"
}

selftest() {
  local failed=0 cases=0 want got path name app app_push manifest cache quiet
  fail() { echo "scope self-test: $1" >&2; failed=1; }
  # The test jobs of a change of the paths $2 and on must be $1.
  expect() {
    want="$1"; shift
    got="$(printf '%s\0' "$@" | legs_of)"
    cases=$((cases + 1))
    [ "$got" = "$want" ] || fail "$* gives $got, not $want"
  }
  local none='[]' text="[$linux]" both="[$linux,$windows]"
  # Each rule: a change it must let through untested, and a near one it must not.
  expect "$none" docs/ci.md
  expect "$none" docs/superpowers/specs/2026-12-15-phase-4-design.md docs/images/a.svg README.md
  expect "$text" docs/superpowers/specs/2026-10-04-lazymkv-design.md
  expect "$text" docs/ci.md docs/phase1/rust-port-tests.md README.md
  expect "$text" docs/phase5/app-status-words.md
  expect "$text" docs/phase5/app-review-words.md
  expect "$text" docs/phase5/review-words.md
  expect "$none" experiments/ocrs-trial/Cargo.toml
  expect "$none" CONTRIBUTING.md corpus/README.md .github/dependabot.yml
  expect "$both" crates/ui/README.md
  expect "$both" corpus/scenarios/disc-a-scan/scan.txt
  expect "$none" .github/workflows/app.yml .github/workflows/ffmpeg.yml .github/scripts/app-start.ps1
  expect "$none" .github/workflows/menu-launch.yml .github/workflows/menu-runtime.yml
  expect "$both" .github/workflows/ci.yml
  expect "$both" .github/workflows/release.yml
  expect "$both" .github/scripts/scope.sh
  expect "$both" docs/ci.md crates/core/src/lib.rs
  expect "$both" docs/phase1/rust-port-tests.md scripts/engine-task.ps1
  # Paths no rule names, as a pull request that adds them has them.
  expect "$both" crates/new-crate/src/lib.rs
  expect "$both" .github/workflows/new.yml
  expect "$both" new-file.txt
  expect "$both" 'corpus/a name with spaces'
  got="$(legs push)$(legs workflow_dispatch)"
  want="[$linux,$macos,$windows]"
  [ "$got" = "$want$want" ] || fail "main and a run by hand give $got"

  # A renamed document would leave its rule behind.
  for path in "${text_documents[@]}"; do
    [ -f "$path" ] || fail "$path is in the rules and not in the tree"
  done

  # Every crate is tested: ci.yml tests the root workspace, app.yml the app's.
  for manifest in crates/*/Cargo.toml; do
    path="${manifest%/Cargo.toml}"
    [ "$path" = crates/ui ] || grep -E '^members = ' Cargo.toml | grep -qF "\"$path\"" ||
      fail "$path is no member of the workspace, so no job tests it"
  done

  # app.yml runs for every crate the app is built from, and its two triggers have the same paths.
  app="$(paths_of .github/workflows/app.yml pull_request)"
  app_push="$(paths_of .github/workflows/app.yml push)"
  [ "$app" = "$app_push" ] || fail "app.yml's two lists of paths differ"
  for name in $(crates_of ui); do
    in_paths "crates/$name/src/lib.rs" "$app" || fail "the app is built from crates/$name, which app.yml's paths lack"
  done
  # release.yml's app job restores what app.yml saves, which GitHub finds only by the same paths and key. This is here
  # and not in a test, since prune deletes app.yml before the tests are built.
  cache="$(cache_of .github/workflows/app.yml)"
  case "$cache" in
    *crates/ui/target*"key: >-"*"app-"*) ;;
    *) fail "app.yml's app job has no cache that this can read" ;;
  esac
  [ "$cache" = "$(cache_of .github/workflows/release.yml)" ] ||
    fail "release.yml's app job does not restore app.yml's cache: its paths or its key differ"
  # app-start.ps1 tries the shipped app as the engine starts it. The engine's arguments are in Rust, and prune deletes
  # the script before the tests are built, so this too is here and not in a test.
  quiet="$(sed -nE 's/^pub const QUIET_APP: .* = \["([^"]*)", "([^"]*)"\];$/\1 \2/p' crates/platform/src/lib.rs)"
  [ -n "$quiet" ] || fail "crates/platform/src/lib.rs has no QUIET_APP that this can read"
  # Its lines without what they are indented by.
  start="$(sed -E 's/^[[:space:]]+//' .github/scripts/app-start.ps1)"
  for name in first further; do
    grep -qxF -- "\$$name = Start-Shipped '$quiet'" <<<"$start" ||
      fail "app-start.ps1's $name start of the shipped app does not have the arguments of QUIET_APP"
  done
  grep -qxF -- "Test-Shipped \$Shipped" <<<"$start" ||
    fail "app-start.ps1 does not try the shipped app: it never calls Test-Shipped"

  [ "$failed" -eq 0 ] || exit 1
  echo "scope self-test: $cases cases and the tree's own files passed"
}

case "$#:${1:-}" in
  2:legs) legs "$2" ;;
  1:prune) prune ;;
  2:only) only "$2" ;;
  1:selftest) selftest ;;
  *) echo "usage: bash .github/scripts/scope.sh legs <event> | prune | only <workflow> | selftest" >&2; exit 2 ;;
esac
