#!/usr/bin/env bash
# Builds the launcher that is shipped, lazymkv-menu-launch.exe (crates/menu-launch), and copies it into <out dir>. It
# is the one way that program is built (ruling MR4-R4), so it is an input of the launcher inputs' digest
# (inputs-digest.sh beside it): a flag added here moves the digest.
# It does four things, in the repository's root. It refuses to run when a variable is set that would add compiler
# flags (RUSTFLAGS and cargo's names for it), change the release profile (CARGO_PROFILE_RELEASE_..., CARGO_INCREMENTAL),
# take another toolchain or unlock the compiler's unstable features (RUSTUP_TOOLCHAIN, RUSTC_BOOTSTRAP), wrap or
# replace the compiler (RUSTC, the wrappers and cargo's names for them) or the linker (CARGO_TARGET_..._LINKER), add to
# the linker's command line (LINK and _LINK_, which Microsoft's linker reads), or move where the program lands
# (CARGO_BUILD_TARGET, CARGO_TARGET_DIR, CARGO_BUILD_TARGET_DIR: an older program could then lie where it is copied
# from). The names are compared without regard to case, as Windows does; only the names are printed, never a value. It
# prints rustc -Vv and cargo -V, since the program's bytes depend on the toolchain. It builds the launcher in one cargo
# call of its own, since a build together with another package unifies windows-sys's features and can change the bytes.
# It copies target/release/lazymkv-menu-launch.exe into <out dir>, which it makes and which must not hold the file yet.
# <out dir> may be a Windows path where cygpath is on PATH (Git Bash). ROOT names another tree (default: the
# repository's root, found from this script's own folder), which exists for the self-test (selftest.sh).
# Exit 0 when the program is in <out dir>, 1 on a refusal or a failure (said on stderr), 2 on a usage error. On GitHub
# Actions (GITHUB_ACTIONS is true) what the script itself refuses is also one ::error:: line on stdout, an annotation.
# Usage: bash packaging/menu-launch/build.sh <out dir>
set -euo pipefail
{ [ "$#" -eq 1 ] && [ -n "$1" ]; } || { echo "usage: bash packaging/menu-launch/build.sh <out dir>" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="${ROOT:-$here/../..}"
program=lazymkv-menu-launch.exe

fail() {
  echo "menu-launch build: $*" >&2
  [ "${GITHUB_ACTIONS:-}" != true ] || echo "::error::menu-launch build: $*"
  exit 1
}

refused='RUSTFLAGS|CARGO_ENCODED_RUSTFLAGS|CARGO_BUILD_RUSTFLAGS|CARGO_TARGET_.*_RUSTFLAGS|CARGO_PROFILE_RELEASE_.*'
refused="$refused|RUSTC|RUSTC_WRAPPER|RUSTC_WORKSPACE_WRAPPER|CARGO_BUILD_RUSTC_WRAPPER"
refused="$refused|CARGO_BUILD_TARGET|CARGO_TARGET_DIR|CARGO_BUILD_TARGET_DIR"
refused="$refused|CARGO_BUILD_RUSTC|CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER|CARGO_INCREMENTAL"
refused="$refused|RUSTUP_TOOLCHAIN|RUSTC_BOOTSTRAP|CARGO_TARGET_.*_LINKER|LINK|_LINK_"
set_here="$(compgen -e | grep -iE "^($refused)\$" || true)"
[ -z "$set_here" ] \
  || fail "these variables would change the shipped launcher's build: $(echo "$set_here" | tr '\n' ' ')"

out="$1"
if command -v cygpath >/dev/null 2>&1; then
  out="$(cygpath -u "$out")"
fi
mkdir -p "$out"
out="$(cd "$out" && pwd)"
[ ! -e "$out/$program" ] || fail "$out/$program is there already"

cd "$root"
rustc -Vv
cargo -V
cargo build --release --locked -p lazymkv-menu-launch
cp "target/release/$program" "$out/$program"
