#!/usr/bin/env bash
# Builds lazymkv's menu runtime for 64-bit Windows (design parts 8 and 9): menu-drive.exe, the menu driver, cross-
# compiled on the hosted Linux runner the manifest names and linked statically with libbluray and FreeType, and
# libbluray's two Java archives, built by libbluray's own build and then repacked. This script is the authority for
# every option of that build: the cross file, FreeType's and libbluray's meson setups, the driver's compile line and
# the repack of the archives.
#
# It reads every pin from the menu_runtime block of packaging/tools.json with jq: installs the apt packages at their
# pinned versions, fetches libbluray's and FreeType's source archives and checks each SHA-256 (Secure Hash Algorithm
# 256) before unpacking, builds FreeType as a static library with its own copy of zlib and its own Windows file
# layer, builds libbluray unchanged (RD-18) as a static library with the libudfread inside its archive, with FreeType
# and with its Java part, compiles the driver from packaging/menu-runtime/ against both, and repacks the two Java
# archives with RepackJar.java. Last it builds two test programs of the Java table, which are never shipped, into
# test/. Each step is checked, and a failed check ends the build with one line "build.sh: <what is wrong>". When
# FreeType's or libbluray's build, the driver's compile or a test program's compile fails, the last 80 lines of its
# output are printed before that line, outside the log's folded groups. A command that has no check of its own and
# fails ends the build with the tool's own message and then one line "build.sh: a command failed without a check of
# its own ...", which names that command.
# It writes into <out dir>, which must not exist or be empty, exactly these files:
#   menu-drive.exe                       the driver
#   java/libbluray-j2se-<version>.jar,   libbluray's Java part, repacked; the first, the larger, also holds the ASM
#   java/libbluray-awt-j2se-<version>.jar  bytecode library
#   java-entries.txt                     one line for every entry of both archives, "<sha256>  <archive>!<entry>",
#                                        the larger archive's first, each in the archive's own order
#   libbluray-COPYING.txt                COPYING from libbluray's archive
#   asm-LICENSE.txt                      contrib/asm/LICENSE.txt from libbluray's archive
#   freetype-LICENSE.TXT, freetype-FTL.TXT  LICENSE.TXT and docs/FTL.TXT from FreeType's archive
#   freetype-other-notices.txt           the notices of the parts of FreeType under other permissive licences
#   mingw-w64-runtime-copyright.txt      /usr/share/doc/mingw-w64-common/copyright, the notice of the runtime and its
#                                        thread library, which the static link takes in
#   gcc-runtime-copyright.txt            the cross-compiler package's own copyright file, for GCC's support library
#   menu-runtime-notice.txt              what the driver and the archives hold, under which licences, and where their
#                                        sources are
#   menu-runtime-build-settings.txt      the pins, this script's text, RepackJar.java's text, the cross file, the
#                                        command lines as run, the tools' versions, meson's summaries, libbluray's
#                                        config.h and the driver's imported libraries
#   inputs-sha256.txt                    packaging/menu-runtime/inputs-digest.sh's line, the digest of this build's
#                                        inputs
#   test/menu-jvmhost.exe                a test program, never shipped: starts Java 8 in its own process as the
#                                        driver's libbluray does, after the driver's three preparations, and runs
#                                        one class (from test/menu-jvmhost.c and jvmprep.c, against the JNI header in
#                                        libbluray's own archive)
#   test/menu-jprobe.jar                 the class it runs, MenuJProbe (test/MenuJProbe.java, compiled for Java 8
#                                        by the pinned Java and repacked as the two archives are)
# The three shipped files are menu-drive.exe and the two archives in java/; test/ is built and compared like every
# file, but never shipped.
#
# Reproducibility (K4): two runs of this script with the same inputs must give byte-identical files, and the workflow
# fails otherwise. What could make two builds differ is held fixed here:
#   - Paths. The build folder is always /tmp/lazymkv-menu-runtime, removed first, and both libraries are installed
#     under /tmp/lazymkv-menu-runtime/prefix. The driver's three source files are copied into the build folder and
#     compiled there, so no path of the checkout or of the runner's temporary folder reaches a program. libbluray's
#     messages carry the path of their source file relative to its build folder, which is the same on every run.
#   - Time. -Wl,--no-insert-timestamp keeps GNU ld from stamping the link time into the PE (Portable Executable)
#     header, and SOURCE_DATE_EPOCH is the modification time of ChangeLog in libbluray's archive, which binutils uses
#     for any PE time stamp it still writes. The locale, the time zone and the file mode mask are fixed too.
#   - Java archives. Ant writes the time of the build into every entry and takes the entries in the order the folder
#     gives them. RepackJar.java writes each archive again with the same entries, byte for byte, in a fixed order,
#     with SOURCE_DATE_EPOCH as every entry's date, stored without compression.
#   - Debug information. libbluray is built with the build type release (its own default, debugoptimized, compiles at
#     the same optimisation and adds debug information), and the driver is linked with -s, so the program carries no
#     debug information and no build path in it.
#   - Tools. The runner image holds several other Javas, another Ninja outside apt and its own Ant, so the pinned ones
#     are called by path: /usr/bin/meson, /usr/bin/ninja (also named by NINJA), /usr/bin/ant and /usr/bin/pkg-config,
#     with JAVA_HOME and the front of PATH set to the pinned Java 17. Each archive's manifest must name Java 17.0.11
#     and Ant 1.10.14, so an archive made by another Java or Ant fails the build.
#   - Nothing else is fetched. Both meson setups run with --wrap-mode nodownload, libudfread is built from libbluray's
#     archive, pkg-config sees only this build's own prefix, and the environment variables that would add compiler
#     flags, include or library folders, classes or Java options are unset. libbluray's config.h must define exactly
#     the eight names expected.
#   - The static link. The pinned compiler is the variant with Windows' own thread model, which links no POSIX thread
#     library by itself; the driver uses pthread.h, so it is linked with -lpthread, which -static resolves to the
#     static winpthreads library. The driver must import no library that is not Windows' own.
#   - libbluray built unchanged. The digest of each source tree is taken after unpacking and again at the end; the
#     build fails when the two differ.
#
# It runs only on the manifest's runner, and refuses any other system before it installs or fetches anything.
# Usage: bash packaging/menu-runtime/build.sh <out dir>
set -euo pipefail

# The name of the log group that is open, if any. GitHub Actions folds the lines between "::group::<name>" and
# "::endgroup::"; outside Actions they are plain lines.
group_open=
# Set by fail just before it exits, so that the trap on exit below knows that the build's last line is already printed.
# A fail inside a command substitution sets it only in that subshell.
fail_printed=

# Ends the build with one line on standard error, printed outside any log group so that it stays visible.
fail() {
  if [ -n "$group_open" ] && [ "$BASH_SUBSHELL" -eq 0 ]; then
    echo "::endgroup::"
    group_open=
  fi
  echo "build.sh: $*" >&2
  fail_printed=1
  exit 1
}

group() {
  echo "::group::$*"
  group_open="$*"
}

endgroup() {
  echo "::endgroup::"
  group_open=
}

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
  echo "usage: bash packaging/menu-runtime/build.sh <out dir>" >&2
  exit 2
fi

# on_exit <exit status> <command>: runs when the script ends, from the trap below, which passes the status the script
# ends with and the command that was running then. A command that fails without a check of its own ends the build
# through set -e with only the tool's own message, perhaps inside a folded log group; for that case this closes the
# group and prints one line that names the command. After fail, which has printed the build's last line already, and
# after a normal end it prints nothing. It does not change the exit status. The usage error above ends before the trap
# is set. A fail inside a command substitution whose caller has no check of its own prints its line in the subshell,
# and this line then follows it and names the caller.
on_exit() {
  if [ "$1" -ne 0 ] && [ -z "$fail_printed" ]; then
    if [ -n "$group_open" ]; then
      echo "::endgroup::"
    fi
    echo "build.sh: a command failed without a check of its own (exit status $1): ${2//$'\n'/ }; its own message is" \
      "above" >&2
  fi
}
trap 'on_exit "$?" "$BASH_COMMAND"' EXIT

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script="$here/build.sh"
repack="$here/RepackJar.java"
manifest="$here/../tools.json"
root=/tmp/lazymkv-menu-runtime
prefix="$root/prefix"
cross=x86_64-w64-mingw32-
jdk=/usr/lib/jvm/java-17-openjdk-amd64

# Variables that would add compiler flags, include or library folders, libraries, classes or Java and Ant options from
# outside this script, or point git at another repository. The java launcher reads JDK_JAVA_OPTIONS, and the cross GCC
# reads CPATH, C_INCLUDE_PATH, LIBRARY_PATH and COMPILER_PATH.
unset CFLAGS CPPFLAGS LDFLAGS PKG_CONFIG_PATH CLASSPATH JAVA_TOOL_OPTIONS _JAVA_OPTIONS JDK_JAVA_OPTIONS ANT_OPTS \
  ANT_ARGS CPATH C_INCLUDE_PATH LIBRARY_PATH COMPILER_PATH GIT_DIR GIT_WORK_TREE

command -v jq >/dev/null 2>&1 || fail "jq is not on PATH"
[ -f "$manifest" ] || fail "the manifest $manifest is not a file"

# One value from the manifest, CR removed; a null or missing value fails.
pin() {
  local value
  value="$(jq -er "$1" "$manifest" | tr -d '\r')" || fail "the manifest has no value at $1"
  printf '%s' "$value"
}

# lines_differ <wanted file> <found file>: prints nothing when the two files hold the same lines, else one line that
# names the lines missing from the found file and the lines it holds beyond the wanted ones, each list joined by |.
# Returns 1 when the comparison itself fails, so that a failed comparison cannot read as no difference.
lines_differ() {
  local missing extra
  [ -r "$1" ] && [ -r "$2" ] || return 1
  missing="$(LC_ALL=C comm -23 <(LC_ALL=C sort "$1") <(LC_ALL=C sort "$2") | paste -s -d '|' -)" || return 1
  extra="$(LC_ALL=C comm -13 <(LC_ALL=C sort "$1") <(LC_ALL=C sort "$2") | paste -s -d '|' -)" || return 1
  if [ -n "$missing$extra" ]; then
    printf 'missing: %s; extra: %s\n' "${missing:-none}" "${extra:-none}"
  fi
}

# top_of <file>: the file from its first line up to, not including, its first line that starts with #.
top_of() {
  sed -n '/^#/q;p' "$1"
}

# check_imports <file>: reads the driver's imported libraries, one name a line, and sets c_runtime to msvcrt or ucrt.
# Names are compared without regard to case. Every name must be one of Windows' own libraries the driver is known to
# use or a part of the newer C runtime; a library whose name starts with lib (libwinpthread-1.dll, libgcc_s_seh-1.dll,
# libssp-0.dll) means the link was not static. Exactly one of the two C runtimes must be there.
check_imports() {
  local name lower has_msvcrt='' has_ucrt='' count=0
  while IFS= read -r name; do
    [ -n "$name" ] || continue
    count=$((count + 1))
    lower="$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')"
    case "$lower" in
      lib*)
        fail "menu-drive.exe imports $name, which is not Windows' own library, so the link is not static" ;;
      msvcrt.dll) has_msvcrt=1 ;;
      api-ms-win-crt-*) has_ucrt=1 ;;
      advapi32.dll | gdi32.dll | kernel32.dll | shell32.dll | user32.dll | ws2_32.dll | iphlpapi.dll) ;;
      *)
        fail "menu-drive.exe imports $name, which is not one of ADVAPI32.dll, GDI32.dll, KERNEL32.dll," \
          "SHELL32.dll, USER32.dll, WS2_32.dll, IPHLPAPI.DLL, msvcrt.dll or api-ms-win-crt-*: this goes to the owner" ;;
    esac
  done < "$1"
  [ "$count" -gt 0 ] || fail "menu-drive.exe imports no library, not the Windows libraries and one C runtime"
  if [ -n "$has_msvcrt" ] && [ -n "$has_ucrt" ]; then
    fail "menu-drive.exe imports both msvcrt.dll and api-ms-win-crt-*, two C runtimes, not one"
  elif [ -n "$has_msvcrt" ]; then
    c_runtime=msvcrt
  elif [ -n "$has_ucrt" ]; then
    c_runtime=ucrt
  else
    fail "menu-drive.exe imports neither msvcrt.dll nor api-ms-win-crt-*, so its C runtime is not one of the two"
  fi
}

# write_notice <libbluray version> <FreeType version> <libbluray url> <libbluray sha256> <FreeType url>
# <FreeType sha256>: prints menu-runtime-notice.txt. The text is read through a quoted here-document, so nothing in
# it is expanded; printf then fills in its eight %s in order. The text holds no other % and no backslash.
write_notice() {
  local format
  IFS= read -r -d '' format <<'NOTICE' || true
lazymkv's menu runtime

menu-drive.exe is lazymkv's own program, under lazymkv's MIT licence. Linked into it, statically, are:

  libbluray %s, with the libudfread inside its source archive, used under the GNU Lesser General Public
  License, version 2.1 or later (libbluray-COPYING.txt). libbluray is built unchanged.

  FreeType %s, used under the FreeType License (freetype-FTL.TXT, freetype-LICENSE.TXT), with FreeType's
  own copy of zlib and the parts named in freetype-other-notices.txt.

  The mingw-w64 runtime and its thread library (mingw-w64-runtime-copyright.txt), and GCC's support library
  (gcc-runtime-copyright.txt).

The menu runtime is based in part on the work of the FreeType Team (https://freetype.org).

java/libbluray-j2se-%s.jar and java/libbluray-awt-j2se-%s.jar are libbluray's Java part, built by
libbluray's own build and used under the same licence as libbluray. The larger one also holds the ASM bytecode
library, version 5.0.4 (asm-LICENSE.txt). Both were repacked after the build: the same entries, byte for byte,
in a fixed order with a fixed date, stored without compression.

Sources. libbluray: %s, SHA-256 %s. FreeType: %s, SHA-256 %s. The driver's source, the
program that repacks the archives and the script that builds all of this are in lazymkv's repository, in
packaging/menu-runtime/. menu-runtime-build-settings.txt is that script as it ran.
NOTICE
  [ -n "$format" ] || return 1
  # The format is this function's own fixed text above, not a value from outside.
  # shellcheck disable=SC2059
  printf "$format" "$1" "$2" "$1" "$1" "$3" "$4" "$5" "$6"
}

# command_text <program> <argument>...: the command as one shell line continued over several, one argument a line,
# in the form the settings file shows it. An argument with a space is shown in double quotes.
command_text() {
  local text="$1" arg
  shift
  for arg in "$@"; do
    case "$arg" in
      *" "*) text+=" \\"$'\n'"  \"$arg\"" ;;
      *) text+=" \\"$'\n'"  $arg" ;;
    esac
  done
  printf '%s\n' "$text"
}

# tree_digest <folder>: the SHA-256 of the list of the folder's files with their SHA-256, in byte order of path.
tree_digest() {
  local line
  line="$( (cd "$1" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) | sha256sum)" || return 1
  printf '%s' "${line%% *}"
}

# tree_count <folder>: the number of files in the folder.
tree_count() {
  local count
  count="$(find "$1" -type f | wc -l)" || return 1
  printf '%s' "$((count + 0))"
}

# meson_summary <setup output file>: meson's summaries, which meson prints after its last line "Build targets in
# project: <n>" (each subproject prints one such line of its own before the main project's). When the output holds no
# such line, the whole output.
meson_summary() {
  local start
  start="$(awk '/^Build targets in project: /{n = NR} END{print n + 0}' "$1")" || return 1
  if [ "$start" -gt 0 ]; then
    tail -n +"$start" "$1"
  else
    echo "(meson printed no line 'Build targets in project:', so its whole output follows)"
    cat "$1"
  fi
}

libbluray_version="$(pin .menu_runtime.libbluray.version)"
libbluray_url="$(pin .menu_runtime.libbluray.url)"
libbluray_sha256="$(pin .menu_runtime.libbluray.sha256)"
freetype_version="$(pin .menu_runtime.freetype.version)"
freetype_url="$(pin .menu_runtime.freetype.url)"
freetype_sha256="$(pin .menu_runtime.freetype.sha256)"
runner="$(pin .menu_runtime.runner)"
apt_pins=()
while IFS= read -r line; do
  apt_pins+=("$line")
done < <(jq -er '.menu_runtime.apt[]' "$manifest" | tr -d '\r')
[ "${#apt_pins[@]}" -gt 0 ] || fail "the manifest's menu_runtime.apt lists no package"
apt_names=()
for spec in "${apt_pins[@]}"; do
  apt_names+=("${spec%%=*}")
done

# The out folder: made absolute, outside the build folder (which is removed below), and empty, so that it ends with
# exactly the files listed above.
mkdir -p "$1" || fail "cannot make the out folder $1"
out="$(cd "$1" && pwd)"
case "$out/" in
  "$root"/*) fail "the out folder $out is inside the build folder $root, which this script removes" ;;
esac
[ -z "$(ls -A "$out")" ] || fail "the out folder $out is not empty"

# The runner the manifest names: the image label is ubuntu-24.04, so the system must be Ubuntu 24.04. A system
# without /etc/os-release (macOS, for one) is named by uname, so that it is refused with the same line.
if [ -r /etc/os-release ]; then
  # /etc/os-release is the system's own file, read only for ID and VERSION_ID; shellcheck cannot follow it.
  # shellcheck disable=SC1091
  system="$(. /etc/os-release && printf '%s-%s' "${ID:-unknown}" "${VERSION_ID:-unknown}")"
else
  system="$(uname -s)-$(uname -r)"
fi
[ "$system" = "$runner" ] || fail "this system is $system, not the manifest's runner $runner"

export LC_ALL=C TZ=UTC
umask 022

group "installing the apt pins"
echo "== installing the apt pins: ${apt_pins[*]}"
if [ "$(id -u)" -eq 0 ]; then sudo=(); else sudo=(sudo); fi
"${sudo[@]}" apt-get update || fail "apt-get update failed"
# What the index offers for each pinned package, before the install, so that a pinned version that has left the
# index, or a newer one the image already holds, shows in the log above any failure.
apt-cache policy "${apt_names[@]}" || fail "apt-cache policy failed for ${apt_names[*]}"
if ! "${sudo[@]}" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "${apt_pins[@]}"; then
  # Name the pins whose version the index does not offer; the install has failed either way.
  missing=()
  for spec in "${apt_pins[@]}"; do
    if ! apt-cache policy "${spec%%=*}" \
        | awk -v v="${spec#*=}" '$1 == v || ($1 == "***" && $2 == v) {found = 1} END {exit !found}'; then
      missing+=("$spec")
    fi
  done
  # Name the pins installed already at another version: apt does not go back from a newer version the runner image
  # holds, and the pin is then offered but not installed.
  other=
  for spec in "${apt_pins[@]}"; do
    # dpkg-query's format strings are literal; the single quotes are meant.
    # shellcheck disable=SC2016
    installed="$(dpkg-query -W -f='${Version}' "${spec%%=*}" 2>/dev/null || true)"
    if [ -n "$installed" ] && [ "$installed" != "${spec#*=}" ]; then
      other+="${other:+, }${spec%%=*}=$installed (pinned ${spec#*=})"
    fi
  done
  fail "apt-get could not install the pinned packages ${apt_pins[*]}; the index does not offer:" \
    "${missing[*]:-(each is offered)}${other:+; installed at another version: $other}"
fi
for spec in "${apt_pins[@]}"; do
  name="${spec%%=*}"
  want="${spec#*=}"
  # dpkg-query's format strings are literal; the single quotes are meant.
  # shellcheck disable=SC2016
  got="$(dpkg-query -W -f='${Version}' "$name")" || fail "$name is not installed after apt-get install"
  [ "$got" = "$want" ] || fail "$name is at version $got, not the pinned $want"
done
endgroup

group "checking the tools"
for tool in gcc ld ar strip windres objdump strings; do
  command -v "$cross$tool" >/dev/null 2>&1 || fail "$cross$tool is not on PATH after the install"
done
for program in /usr/bin/meson /usr/bin/ninja /usr/bin/ant /usr/bin/pkg-config "$jdk/bin/javac" "$jdk/bin/java" \
  "$jdk/bin/jar"; do
  [ -x "$program" ] || fail "$program is not an executable file after the install"
done
for tool in unzip od comm paste; do
  command -v "$tool" >/dev/null 2>&1 || fail "$tool is not on PATH; the checks of this build need it"
done
# The win32 variant of the cross-compiler, whose thread model is win32: it links no POSIX thread library by itself,
# and the driver's -lpthread names the static winpthreads library.
gcc_v="$("${cross}gcc" -v 2>&1)" || fail "${cross}gcc -v failed"
thread_model="$(printf '%s\n' "$gcc_v" | sed -n 's/^Thread model: //p')"
[ "$thread_model" = win32 ] || fail "${cross}gcc has the thread model '$thread_model', not win32"
javac_version="$("$jdk/bin/javac" -version 2>&1)" || fail "$jdk/bin/javac -version failed: $javac_version"
[ "$javac_version" = "javac 17.0.11" ] || fail "$jdk/bin/javac -version prints '$javac_version', not 'javac 17.0.11'"
meson_version="$(/usr/bin/meson --version 2>&1)" || fail "/usr/bin/meson --version failed: $meson_version"
[ "$meson_version" = 1.3.2 ] || fail "/usr/bin/meson --version prints '$meson_version', not 1.3.2"
ninja_version="$(/usr/bin/ninja --version 2>&1)" || fail "/usr/bin/ninja --version failed: $ninja_version"
[ "$ninja_version" = 1.11.1 ] || fail "/usr/bin/ninja --version prints '$ninja_version', not 1.11.1"

export JAVA_HOME="$jdk"
export PATH="$jdk/bin:$PATH"
export NINJA=/usr/bin/ninja

gcc_version="$("${cross}gcc" --version | sed -n 1p)" || fail "${cross}gcc --version failed"
binutils_version="$("${cross}ld" --version | sed -n 1p)" || fail "${cross}ld --version failed"
ant_version="$(/usr/bin/ant -version 2>&1)" || fail "/usr/bin/ant -version failed: $ant_version"
echo "GCC: $gcc_version"
echo "binutils: $binutils_version"
echo "meson: $meson_version; ninja: $ninja_version; $javac_version; $ant_version"
endgroup

group "fetching and unpacking the sources"
echo "== preparing $root"
rm -rf "$root"
mkdir -p "$root/downloads"

# fetch <url> <sha256> <file>: downloads, then checks the SHA-256 before anything unpacks it. A download is tried
# again after any error, a missing file too: an address may send each request on to another mirror, and one mirror
# may lack the file.
fetch() {
  local got
  echo "== fetching $1"
  curl --fail --location --silent --show-error --retry 3 --retry-all-errors --output "$3" "$1" \
    || fail "could not download $1"
  got="$(sha256sum "$3")" || fail "cannot hash $3"
  got="${got%% *}"
  [ "$got" = "$2" ] || fail "$1 has SHA-256 $got, not the pinned $2"
}

libbluray_tar="$root/downloads/libbluray-$libbluray_version.tar.xz"
freetype_tar="$root/downloads/freetype-$freetype_version.tar.xz"
fetch "$libbluray_url" "$libbluray_sha256" "$libbluray_tar"
fetch "$freetype_url" "$freetype_sha256" "$freetype_tar"

tar -xJf "$libbluray_tar" -C "$root" || fail "could not unpack $libbluray_tar"
tar -xJf "$freetype_tar" -C "$root" || fail "could not unpack $freetype_tar"
libbluray_src="$root/libbluray-$libbluray_version"
freetype_src="$root/freetype-$freetype_version"
[ -f "$libbluray_src/meson.build" ] || fail "libbluray's archive did not unpack into $libbluray_src with a meson.build"
[ -f "$freetype_src/meson.build" ] || fail "FreeType's archive did not unpack into $freetype_src with a meson.build"

# SOURCE_DATE_EPOCH: tar keeps the archive's modification times, so ChangeLog's is the release's own.
[ -f "$libbluray_src/ChangeLog" ] || fail "libbluray's archive has no ChangeLog"
SOURCE_DATE_EPOCH="$(stat -c %Y "$libbluray_src/ChangeLog")" || fail "cannot read ChangeLog's modification time"
export SOURCE_DATE_EPOCH
export GIT_CEILING_DIRECTORIES="$root"

# Each source tree's digest and count of files, taken before any build step; they are taken again at the end, and
# must not have changed, since libbluray and FreeType are built unchanged and out of their trees.
libbluray_tree_digest="$(tree_digest "$libbluray_src")" || fail "cannot take the digest of $libbluray_src"
libbluray_tree_count="$(tree_count "$libbluray_src")" || fail "cannot count the files of $libbluray_src"
freetype_tree_digest="$(tree_digest "$freetype_src")" || fail "cannot take the digest of $freetype_src"
freetype_tree_count="$(tree_count "$freetype_src")" || fail "cannot count the files of $freetype_src"
echo "libbluray $libbluray_version's tree: $libbluray_tree_count files, digest $libbluray_tree_digest"
echo "FreeType $freetype_version's tree: $freetype_tree_count files, digest $freetype_tree_digest"
echo "SOURCE_DATE_EPOCH: $SOURCE_DATE_EPOCH"
endgroup

# The cross file. pkg-config and pkgconfig are the entry's new and old names; meson 1.3 reads either. The entry java
# names the Java compiler, which meson takes for the language java; javac and ant are what libbluray's build asks for
# by name. pkg-config looks only in this build's own prefix.
group "writing the cross file"
cat > "$root/cross.ini" <<CROSS
[binaries]
c = '${cross}gcc'
ar = '${cross}ar'
strip = '${cross}strip'
windres = '${cross}windres'
pkg-config = '/usr/bin/pkg-config'
pkgconfig = '/usr/bin/pkg-config'
java = '$jdk/bin/javac'
javac = '$jdk/bin/javac'
ant = '/usr/bin/ant'

[properties]
pkg_config_libdir = ['$prefix/lib/pkgconfig']

[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
CROSS
cat "$root/cross.ini"
endgroup

# run_meson_setup <name> <build folder> <command>...: runs one meson setup, keeps its standard output in
# $root/<name>-setup.txt and its standard error in $root/<name>-setup-errors.txt, and prints both. On failure it
# closes the log group, so that what follows is not folded away, and prints the last 80 lines of meson's own log
# first.
run_meson_setup() {
  local name="$1" build="$2"
  shift 2
  command_text "$@"
  if ! "$@" > "$root/$name-setup.txt" 2> "$root/$name-setup-errors.txt"; then
    endgroup
    echo "== the last 80 lines of $build/meson-logs/meson-log.txt"
    tail -n 80 "$build/meson-logs/meson-log.txt" || true
    echo "== meson's output"
    cat "$root/$name-setup.txt" "$root/$name-setup-errors.txt" || true
    fail "meson setup for $name failed"
  fi
  cat "$root/$name-setup.txt" "$root/$name-setup-errors.txt"
}

# run_logged <log file> <what failed> <command>...: runs the command with its output, standard error included, shown
# as it runs and kept in <log file>. When the command fails it closes the log group, so that what follows is not
# folded away, prints the last 80 lines of the log, where the tool's own error is, and fails with <what failed>. Each
# side of the pipe has its own status, so a failure to write the log is not taken for the command's.
run_logged() {
  local log="$1" what="$2" statuses="0 0" command_status tee_status
  shift 2
  "$@" 2>&1 | tee "$log" || statuses="${PIPESTATUS[0]} ${PIPESTATUS[1]}"
  command_status="${statuses%% *}"
  tee_status="${statuses##* }"
  if [ "$command_status" -ne 0 ]; then
    endgroup
    echo "== the last 80 lines of $log"
    tail -n 80 "$log" || true
    fail "$what"
  fi
  [ "$tee_status" -eq 0 ] || fail "cannot keep the output of $1 in $log"
}

# Two of FreeType's options below. hvf does something on Apple systems only, and is off. mmap is left at auto, its
# default, as in the trial build this build repeats: on a Windows host auto selects FreeType's own Windows file layer,
# builds/windows/ftsystem.c, where disabled would select the plain stdio one, src/base/ftsystem.c.
#
# check_file_layer <build.ninja>: the setup chose FreeType's Windows file layer and not the stdio one. meson writes
# each source's path into build.ninja relative to the build folder, so the paths are matched by their tails.
check_file_layer() {
  local found
  [ -f "$1" ] || fail "FreeType's meson setup wrote no $1"
  if ! grep -Fq /builds/windows/ftsystem.c "$1" || grep -Fq /src/base/ftsystem.c "$1"; then
    found="$(grep -oE '[^[:space:]]*/[a-z]+/[a-z]+/ftsystem\.c' "$1" | LC_ALL=C sort -u | paste -s -d ' ' -)" || true
    fail "FreeType's build.ninja names the file layer ${found:-(no ftsystem.c at all)}, not" \
      "builds/windows/ftsystem.c alone"
  fi
}

group "building FreeType $freetype_version"
freetype_build="$root/freetype-build"
freetype_setup=(
  /usr/bin/meson setup --cross-file "$root/cross.ini" --prefix "$prefix" --libdir lib
  --default-library static --buildtype release --wrap-mode nodownload
  -Dzlib=internal -Dbzip2=disabled -Dpng=disabled -Dharfbuzz=disabled -Dbrotli=disabled
  -Dhvf=disabled -Dmmap=auto
  "$freetype_build" "$freetype_src"
)
run_meson_setup freetype "$freetype_build" "${freetype_setup[@]}"
check_file_layer "$freetype_build/build.ninja"
run_logged "$root/freetype-install.txt" "the FreeType build failed" /usr/bin/ninja -C "$freetype_build" install
[ -f "$prefix/lib/libfreetype.a" ] || fail "the FreeType build installed no $prefix/lib/libfreetype.a"
[ -f "$prefix/lib/pkgconfig/freetype2.pc" ] || fail "the FreeType build installed no $prefix/lib/pkgconfig/freetype2.pc"
endgroup

group "building libbluray $libbluray_version"
libbluray_build="$root/libbluray-build"
libbluray_setup=(
  /usr/bin/meson setup --cross-file "$root/cross.ini" --prefix "$prefix" --libdir lib
  --default-library static --buildtype release --wrap-mode nodownload
  --force-fallback-for=libudfread
  -Dbdj_jar=enabled -Dbdj_type=j2se -Djdk_home= -Dbdj_bootclasspath=
  -Dfreetype=enabled -Dlibxml2=disabled -Dfontconfig=disabled -Dembed_udfread=true
  -Denable_tools=false -Denable_devtools=false -Denable_examples=false -Denable_docs=false
  "$libbluray_build" "$libbluray_src"
)
run_meson_setup libbluray "$libbluray_build" "${libbluray_setup[@]}"
run_logged "$root/libbluray-install.txt" "the libbluray build failed" /usr/bin/ninja -C "$libbluray_build" install

# config.h defines exactly what this configuration should: a ninth name would mean that something found on the
# runner was taken in, and a missing one that a part asked for was left out.
config_h="$libbluray_build/config.h"
[ -f "$config_h" ] || fail "libbluray's build wrote no $config_h"
sed -n '/^#define/p' "$config_h" > "$root/config-h-found.txt" || fail "cannot read $config_h"
printf '%s\n' '#define HAVE_DIRENT_H 1' '#define HAVE_FT2 1' '#define HAVE_LIBUDFREAD 1' '#define HAVE_STRINGS_H 1' \
  '#define HAVE_SYS_TIME_H 1' '#define JAVA_ARCH "amd64"' '#define JDK_HOME ""' \
  "#define VERSION \"$libbluray_version\"" > "$root/config-h-wanted.txt"
difference="$(lines_differ "$root/config-h-wanted.txt" "$root/config-h-found.txt")" \
  || fail "cannot compare $config_h's #define lines with the eight expected"
[ -z "$difference" ] || fail "libbluray's config.h does not define exactly the eight names expected: $difference"
[ -d "$libbluray_build/contrib/libudfread" ] \
  || fail "$libbluray_build/contrib/libudfread is missing, so libudfread was not built from libbluray's archive"
[ -f "$prefix/lib/libbluray.a" ] || fail "the libbluray build installed no $prefix/lib/libbluray.a"
programs="$(find "$prefix" -name '*.exe')" || fail "cannot search $prefix for programs"
[ -z "$programs" ] || fail "the libbluray build installed programs, though its tools are off: $programs"
larger="libbluray-j2se-$libbluray_version.jar"
smaller="libbluray-awt-j2se-$libbluray_version.jar"
for jar in "$larger" "$smaller"; do
  [ -f "$prefix/share/java/$jar" ] || fail "the libbluray build installed no $prefix/share/java/$jar"
done
endgroup

group "building the driver"
driver="$root/driver"
mkdir "$driver" || fail "cannot make $driver"
cp "$here/menu-drive.c" "$here/jvmprep.c" "$here/jvmprep.h" "$driver/" || fail "cannot copy the driver's source"
cd "$driver"
# The commas are the linker's own separators inside one argument, not array separators.
# shellcheck disable=SC2054
driver_compile=(
  "${cross}gcc" -O2 -Wall -Werror -static -D_FILE_OFFSET_BITS=64 -D__USE_MINGW_ANSI_STDIO=1
  -I. -I"$prefix/include" -o menu-drive.exe menu-drive.c jvmprep.c
  -L"$prefix/lib" -lbluray -lfreetype -lssp -lgdi32 -lws2_32 -liphlpapi -lpthread
  -Wl,--no-insert-timestamp -s
)
command_text "${driver_compile[@]}"
run_logged "$root/driver-compile.txt" "the driver's compile failed" "${driver_compile[@]}"
[ -f menu-drive.exe ] || fail "the compile made no menu-drive.exe"
magic="$(head -c 2 menu-drive.exe)" || fail "cannot read menu-drive.exe"
[ "$magic" = MZ ] || fail "menu-drive.exe starts with '$magic', not MZ, so it is not a Windows program"
file_header="$("${cross}objdump" -f menu-drive.exe)" || fail "${cross}objdump -f menu-drive.exe failed"
case "$file_header" in
  *"file format pei-x86-64"*) ;;
  *) fail "${cross}objdump -f does not say pei-x86-64 for menu-drive.exe: $(printf '%s' "$file_header" | tr '\n' ' ')" ;;
esac
"${cross}objdump" -p menu-drive.exe > "$root/driver-headers.txt" || fail "${cross}objdump -p menu-drive.exe failed"
sed -n 's/^[[:space:]]*DLL Name: //p' "$root/driver-headers.txt" | sort -u > "$root/driver-imports.txt" \
  || fail "cannot read menu-drive.exe's imported libraries"
echo "menu-drive.exe imports:"
cat "$root/driver-imports.txt"
c_runtime=
check_imports "$root/driver-imports.txt"
echo "C runtime: $c_runtime"
# The driver tells libbluray's own messages from a disc's by the / in the source file name compiled into them, so
# libbluray's messages must carry such a name.
"${cross}strings" menu-drive.exe > "$root/driver-strings.txt" || fail "${cross}strings menu-drive.exe failed"
bluray_c_count="$(grep -c '/src/libbluray/bluray.c' "$root/driver-strings.txt")" || true
[ "${bluray_c_count:-0}" -gt 0 ] \
  || fail "menu-drive.exe holds no string with /src/libbluray/bluray.c (found ${bluray_c_count:-0}, wanted 1 or more)"
cp menu-drive.exe "$out/menu-drive.exe" || fail "cannot copy menu-drive.exe into $out"
endgroup

group "repacking the Java archives"
mkdir "$out/java" || fail "cannot make $out/java"
check="$root/archive-checks"
mkdir "$check" || fail "cannot make $check"
for jar in "$larger" "$smaller"; do
  "$jdk/bin/java" "$repack" "$prefix/share/java/$jar" "$out/java/$jar" "$SOURCE_DATE_EPOCH" \
    || fail "RepackJar.java could not repack $jar"
  file="$out/java/$jar"
  # The repacked archive is a temporary file moved into place, which only its owner may read; it is shipped, so it
  # gets the mode of every other file of the out folder.
  chmod 0644 "$file" || fail "cannot set the mode of $file"
  # The manifest names the Java and the Ant that made the archive; manifest lines end with CR LF.
  unzip -p "$file" META-INF/MANIFEST.MF > "$check/$jar.manifest" || fail "$jar has no META-INF/MANIFEST.MF"
  tr -d '\r' < "$check/$jar.manifest" > "$check/$jar.manifest.lf" || fail "cannot read $jar's manifest"
  if ! grep -Eq '^Created-By: 17\.0\.11([^0-9]|$)' "$check/$jar.manifest.lf"; then
    found="$(grep '^Created-By:' "$check/$jar.manifest.lf" || true)"
    fail "$jar's manifest says '${found:-no Created-By line}', not a line that starts 'Created-By: 17.0.11'"
  fi
  if ! grep -Fqx 'Ant-Version: Apache Ant 1.10.14' "$check/$jar.manifest.lf"; then
    found="$(grep '^Ant-Version:' "$check/$jar.manifest.lf" || true)"
    fail "$jar's manifest says '${found:-no Ant-Version line}', not 'Ant-Version: Apache Ant 1.10.14'"
  fi
  # Class files of version 51 (Java 7): bytes 7 and 8 of a class file are its major version.
  if [ "$jar" = "$larger" ]; then class=org/videolan/Libbluray.class; else class=java/awt/BDGraphics.class; fi
  unzip -p "$file" "$class" > "$check/$jar.class" || fail "$jar has no entry $class"
  major="$(od -An -tx1 -j6 -N2 "$check/$jar.class" | tr -d ' \n')" || fail "cannot read $class in $jar"
  [ "$major" = 0033 ] || fail "$class in $jar has the version bytes '$major', not 00 33 (class files of version 51)"
  # What libbluray's build leaves out of each archive.
  unzip -Z1 "$file" > "$check/$jar.names" || fail "cannot list the entries of $jar"
  [ -s "$check/$jar.names" ] || fail "$jar lists no entries"
  if [ "$jar" = "$larger" ]; then
    left_out='^(java/awt/|sun/)'
  else
    left_out='^(sun/awt/CausedFocusEvent|java/awt/event/FocusEvent)'
  fi
  if found="$(grep -m 1 -E "$left_out" "$check/$jar.names")"; then
    fail "$jar holds $found, which libbluray's build leaves out of it (no entry may match $left_out)"
  fi
done

# java-entries.txt: every entry of both archives, the larger's first, each in the archive's own order; a folder's
# line carries the SHA-256 of no bytes.
empty_sha256="$(printf '' | sha256sum)" || fail "cannot hash no bytes"
empty_sha256="${empty_sha256%% *}"
: > "$out/java-entries.txt"
for jar in "$larger" "$smaller"; do
  unpacked="$check/$jar.unpacked"
  mkdir "$unpacked" || fail "cannot make $unpacked"
  unzip -q "$out/java/$jar" -d "$unpacked" || fail "cannot unpack $jar"
  while IFS= read -r entry; do
    case "$entry" in
      */)
        [ -d "$unpacked/$entry" ] || fail "$jar's folder entry $entry did not unpack as a folder"
        sum="$empty_sha256" ;;
      *)
        [ -f "$unpacked/$entry" ] || fail "$jar's entry $entry did not unpack as a file"
        sum="$(sha256sum < "$unpacked/$entry")" || fail "cannot hash $jar's entry $entry"
        sum="${sum%% *}" ;;
    esac
    printf '%s  java/%s!%s\n' "$sum" "$jar" "$entry" >> "$out/java-entries.txt"
  done < "$check/$jar.names"
done
endgroup

group "writing the licence files and the notice"
# copy_licence <file> <name in the out folder>
copy_licence() {
  [ -f "$1" ] || fail "$1 is missing"
  cp "$1" "$out/$2" || fail "cannot copy $1 into $out"
}
copy_licence "$libbluray_src/COPYING" libbluray-COPYING.txt
copy_licence "$libbluray_src/contrib/asm/LICENSE.txt" asm-LICENSE.txt
copy_licence "$freetype_src/LICENSE.TXT" freetype-LICENSE.TXT
copy_licence "$freetype_src/docs/FTL.TXT" freetype-FTL.TXT
copy_licence /usr/share/doc/mingw-w64-common/copyright mingw-w64-runtime-copyright.txt
# The runtime's thread library is linked in, so its notice must be in the runtime's copyright file.
grep -qi winpthreads "$out/mingw-w64-runtime-copyright.txt" \
  || fail "mingw-w64-runtime-copyright.txt does not name winpthreads, the thread library the driver links"

# The notices of the parts of FreeType under other permissive licences: the two font drivers' READMEs whole, and
# the licence comment at the top of the hash table, of the tables taken from a text-shaping library and of zlib.
notices="$out/freetype-other-notices.txt"
: > "$notices"
for part in src/bdf/README src/pcf/README src/base/fthash.c src/autofit/ft-hb-ft.c src/gzip/zlib.h; do
  [ -f "$freetype_src/$part" ] || fail "FreeType's archive has no $part"
  case "$part" in
    */README) cp "$freetype_src/$part" "$root/notice-part.txt" || fail "cannot read $part" ;;
    *) top_of "$freetype_src/$part" > "$root/notice-part.txt" || fail "cannot read the top of $part" ;;
  esac
  if [ "$part" = src/gzip/zlib.h ]; then
    wanted='Permission is granted to anyone to use this software'
  else
    wanted='Permission is hereby granted'
  fi
  grep -Fq "$wanted" "$root/notice-part.txt" || fail "the part $part of FreeType's archive does not hold '$wanted'"
  # The parts are separated by one empty line.
  if [ -s "$notices" ]; then echo >> "$notices"; fi
  echo "== $part" >> "$notices"
  cat "$root/notice-part.txt" >> "$notices"
done

# GCC's support library: the win32 compiler package's copyright file, which on Ubuntu may be a link into the shared
# gcc-mingw-w64-base folder, else that folder's file. The exception is looked for in any case and across line breaks,
# since the file may give its name as a heading in capitals or wrap it.
gcc_copyright=/usr/share/doc/gcc-mingw-w64-x86-64-win32/copyright
[ -f "$gcc_copyright" ] || gcc_copyright=/usr/share/doc/gcc-mingw-w64-base/copyright
[ -f "$gcc_copyright" ] || fail "neither /usr/share/doc/gcc-mingw-w64-x86-64-win32/copyright nor" \
  "/usr/share/doc/gcc-mingw-w64-base/copyright is a file"
cp -L "$gcc_copyright" "$out/gcc-runtime-copyright.txt" || fail "cannot copy $gcc_copyright into $out"
tr -s '[:space:]' ' ' < "$out/gcc-runtime-copyright.txt" > "$root/gcc-copyright-one-line.txt" \
  || fail "cannot read $gcc_copyright"
grep -Fqi 'GCC Runtime Library Exception' "$root/gcc-copyright-one-line.txt" \
  || fail "the cross-compiler package's copyright file does not name the GCC Runtime Library Exception: this goes to" \
    "the owner"

write_notice "$libbluray_version" "$freetype_version" "$libbluray_url" "$libbluray_sha256" "$freetype_url" \
  "$freetype_sha256" > "$out/menu-runtime-notice.txt" || fail "cannot write menu-runtime-notice.txt"
cat "$out/menu-runtime-notice.txt"
endgroup

group "building the test programs"
# The Java table's two test programs, which are never shipped: menu-jvmhost.exe, which runs the driver's three
# preparations (jvmprep.c, the driver's own file, linked in) and then starts Java 8 in its own process as libbluray
# does, and the class it runs, MenuJProbe, in menu-jprobe.jar. They are built by the same pinned compiler and Java as
# the shipped files, the host against the JNI header of libbluray's own archive, and the two builds' test/ folders are
# compared like every other file.
mkdir "$out/test" || fail "cannot make $out/test"
jni="$libbluray_src/jni"
[ -f "$jni/jni.h" ] || fail "libbluray's archive has no jni/jni.h"
[ -f "$jni/win32/jni_md.h" ] || fail "libbluray's archive has no jni/win32/jni_md.h"
host_dir="$root/jvmhost"
mkdir "$host_dir" || fail "cannot make $host_dir"
cp "$here/test/menu-jvmhost.c" "$here/jvmprep.c" "$here/jvmprep.h" "$host_dir/" \
  || fail "cannot copy the test host's source"
cd "$host_dir"
# The commas are the linker's own separators inside one argument, not array separators.
# shellcheck disable=SC2054
host_compile=(
  "${cross}gcc" -std=c99 -O2 -Wall -Wextra -Werror -static -municode -I. -I"$jni" -I"$jni/win32"
  -o menu-jvmhost.exe menu-jvmhost.c jvmprep.c -Wl,--no-insert-timestamp -s
)
command_text "${host_compile[@]}"
run_logged "$root/jvmhost-compile.txt" "the test host's compile failed" "${host_compile[@]}"
[ -f menu-jvmhost.exe ] || fail "the compile made no menu-jvmhost.exe"
host_header="$("${cross}objdump" -f menu-jvmhost.exe)" || fail "${cross}objdump -f menu-jvmhost.exe failed"
case "$host_header" in
  *"file format pei-x86-64"*) ;;
  *) fail "${cross}objdump -f does not say pei-x86-64 for menu-jvmhost.exe:" \
       "$(printf '%s' "$host_header" | tr '\n' ' ')" ;;
esac
"${cross}objdump" -p menu-jvmhost.exe > "$root/jvmhost-headers.txt" || fail "${cross}objdump -p menu-jvmhost.exe failed"
sed -n 's/^[[:space:]]*DLL Name: //p' "$root/jvmhost-headers.txt" | sort -u > "$root/jvmhost-imports.txt" \
  || fail "cannot read menu-jvmhost.exe's imported libraries"
echo "menu-jvmhost.exe imports:"
cat "$root/jvmhost-imports.txt"
# Linked statically as the driver is: no library of the compiler's own beside it (jvm.dll is loaded at run time).
if found="$(grep -i -m 1 '^lib' "$root/jvmhost-imports.txt")"; then
  fail "menu-jvmhost.exe imports $found, which is not Windows' own library, so the link is not static"
fi
cp menu-jvmhost.exe "$out/test/menu-jvmhost.exe" || fail "cannot copy menu-jvmhost.exe into $out/test"

probe_dir="$root/jprobe"
mkdir -p "$probe_dir/classes" || fail "cannot make $probe_dir/classes"
cp "$here/test/MenuJProbe.java" "$probe_dir/" || fail "cannot copy MenuJProbe.java"
# Class files for Java 8; -Xlint:-options leaves out only the warning that no Java 8 class library is named. The
# comma is javac's own separator inside one argument, not an array separator.
# shellcheck disable=SC2054
probe_compile=(
  "$jdk/bin/javac" -source 8 -target 8 -Xlint:all,-options -Werror -encoding US-ASCII
  -d "$probe_dir/classes" "$probe_dir/MenuJProbe.java"
)
command_text "${probe_compile[@]}"
run_logged "$root/jprobe-compile.txt" "MenuJProbe.java's compile failed" "${probe_compile[@]}"
[ -f "$probe_dir/classes/MenuJProbe.class" ] || fail "the compile made no MenuJProbe.class"
# Bytes 7 and 8 of a class file are its major version: 52, Java 8.
major="$(od -An -tx1 -j6 -N2 "$probe_dir/classes/MenuJProbe.class" | tr -d ' \n')" \
  || fail "cannot read MenuJProbe.class"
[ "$major" = 0034 ] || fail "MenuJProbe.class has the version bytes '$major', not 00 34 (class files of version 52)"
probe_jar=("$jdk/bin/jar" --create --file "$probe_dir/menu-jprobe.jar" -C "$probe_dir/classes" .)
command_text "${probe_jar[@]}"
"${probe_jar[@]}" || fail "jar could not make $probe_dir/menu-jprobe.jar"
"$jdk/bin/java" "$repack" "$probe_dir/menu-jprobe.jar" "$out/test/menu-jprobe.jar" "$SOURCE_DATE_EPOCH" \
  || fail "RepackJar.java could not repack menu-jprobe.jar"
chmod 0644 "$out/test/menu-jprobe.jar" || fail "cannot set the mode of $out/test/menu-jprobe.jar"
unzip -Z1 "$out/test/menu-jprobe.jar" > "$root/jprobe-names.txt" || fail "cannot list the entries of menu-jprobe.jar"
grep -qx 'MenuJProbe.class' "$root/jprobe-names.txt" || fail "menu-jprobe.jar holds no MenuJProbe.class"
if found="$(grep -v -x -m 1 -E 'META-INF/|META-INF/MANIFEST\.MF|MenuJProbe(\$[A-Za-z0-9]+)?\.class' \
    "$root/jprobe-names.txt")"; then
  fail "menu-jprobe.jar holds $found, which is not the manifest or a class of MenuJProbe"
fi
(cd "$out/test" && sha256sum menu-jvmhost.exe menu-jprobe.jar) || fail "cannot hash the test programs"
endgroup

group "writing the settings file"
# SOURCES is given as well as MANIFEST, so that a SOURCES of the caller's environment cannot change what is hashed.
MANIFEST="$manifest" SOURCES="$here" bash "$here/inputs-digest.sh" > "$out/inputs-sha256.txt" \
  || fail "inputs-digest.sh failed"
inputs_sha256="$(cat "$out/inputs-sha256.txt")" || fail "cannot read inputs-sha256.txt"
freetype_summary="$(meson_summary "$root/freetype-setup.txt")" || fail "cannot read FreeType's meson summary"
libbluray_summary="$(meson_summary "$root/libbluray-setup.txt")" || fail "cannot read libbluray's meson summary"
freetype_setup_text="$(command_text "${freetype_setup[@]}")" || fail "cannot write FreeType's setup line"
libbluray_setup_text="$(command_text "${libbluray_setup[@]}")" || fail "cannot write libbluray's setup line"
driver_compile_text="$(command_text "${driver_compile[@]}")" || fail "cannot write the driver's compile line"
host_compile_text="$(command_text "${host_compile[@]}")" || fail "cannot write the test host's compile line"
probe_compile_text="$(command_text "${probe_compile[@]}")" || fail "cannot write MenuJProbe.java's compile line"
probe_jar_text="$(command_text "${probe_jar[@]}")" || fail "cannot write menu-jprobe.jar's line"

# The settings file holds nothing that differs between two runs: no date, no path of the checkout's or of the
# runner's temporary folder. Every path in it is under /tmp/lazymkv-menu-runtime or /usr.
settings="$out/menu-runtime-build-settings.txt"
{
  echo "lazymkv's menu runtime build (design parts 8 and 9)"
  echo "libbluray $libbluray_version from $libbluray_url, SHA-256 $libbluray_sha256"
  echo "FreeType $freetype_version from $freetype_url, SHA-256 $freetype_sha256"
  echo "Runner: $runner. SOURCE_DATE_EPOCH: $SOURCE_DATE_EPOCH. Inputs' SHA-256: $inputs_sha256"
  echo "libbluray's source tree: $libbluray_tree_count files, digest $libbluray_tree_digest"
  echo "FreeType's source tree: $freetype_tree_count files, digest $freetype_tree_digest"
  echo
  echo "== The build script, packaging/menu-runtime/build.sh"
  cat "$script"
  echo
  echo "== The repack program, packaging/menu-runtime/RepackJar.java"
  cat "$repack"
  echo
  echo "== The cross file, $root/cross.ini"
  cat "$root/cross.ini"
  echo
  echo "== FreeType's meson setup as run"
  printf '%s\n' "$freetype_setup_text"
  echo
  echo "== libbluray's meson setup as run"
  printf '%s\n' "$libbluray_setup_text"
  echo
  echo "== The driver's compile line as run, in $driver"
  printf '%s\n' "$driver_compile_text"
  echo
  echo "== The test programs' lines as run (never shipped): the host's compile, in $host_dir, the class's compile"
  echo "and its archive, which RepackJar.java then repacks into test/menu-jprobe.jar"
  printf '%s\n' "$host_compile_text" "$probe_compile_text" "$probe_jar_text"
  echo
  echo "== Versions"
  echo "GCC: $gcc_version"
  echo "binutils: $binutils_version"
  echo "meson: $meson_version"
  echo "ninja: $ninja_version"
  echo "javac: $javac_version"
  echo "Ant: $ant_version"
  for spec in "${apt_pins[@]}"; do
    echo "apt: $spec"
  done
  echo
  echo "== FreeType's meson summary"
  printf '%s\n' "$freetype_summary"
  echo
  echo "== libbluray's meson summary"
  printf '%s\n' "$libbluray_summary"
  echo
  echo "== libbluray's config.h"
  cat "$config_h"
  echo
  echo "== The driver's imported libraries"
  cat "$root/driver-imports.txt"
  echo "C runtime: $c_runtime"
} > "$settings" || fail "cannot write $settings"
endgroup

group "checking the out folder"
# The source trees are as they were unpacked: neither build wrote into them.
digest_now="$(tree_digest "$libbluray_src")" || fail "cannot take the digest of $libbluray_src again"
[ "$digest_now" = "$libbluray_tree_digest" ] \
  || fail "libbluray's source tree changed during the build: digest $digest_now, not $libbluray_tree_digest"
digest_now="$(tree_digest "$freetype_src")" || fail "cannot take the digest of $freetype_src again"
[ "$digest_now" = "$freetype_tree_digest" ] \
  || fail "FreeType's source tree changed during the build: digest $digest_now, not $freetype_tree_digest"

# Exactly the files listed at the top, java/ a folder with the two archives, test/ one with the two test programs,
# and nothing else.
printf '%s\n' ./menu-drive.exe ./java "./java/$larger" "./java/$smaller" ./java-entries.txt \
  ./libbluray-COPYING.txt ./asm-LICENSE.txt ./freetype-LICENSE.TXT ./freetype-FTL.TXT ./freetype-other-notices.txt \
  ./mingw-w64-runtime-copyright.txt ./gcc-runtime-copyright.txt ./menu-runtime-notice.txt \
  ./menu-runtime-build-settings.txt ./inputs-sha256.txt ./test ./test/menu-jvmhost.exe ./test/menu-jprobe.jar \
  > "$root/out-wanted.txt"
(cd "$out" && find . -mindepth 1) > "$root/out-found.txt" || fail "cannot list $out"
difference="$(lines_differ "$root/out-wanted.txt" "$root/out-found.txt")" || fail "cannot compare $out's files"
[ -z "$difference" ] || fail "the out folder $out does not hold exactly the expected files: $difference"
while IFS= read -r path; do
  if [ "$path" = ./java ] || [ "$path" = ./test ]; then
    [ -d "$out/${path#./}" ] || fail "$out/${path#./} is not a folder"
  else
    [ -f "$out/${path#./}" ] || fail "$out/${path#./} is not a file"
    [ -s "$out/${path#./}" ] || fail "$out/${path#./} is empty"
  fi
done < "$root/out-wanted.txt"
endgroup

echo "== done; $out holds:"
(cd "$out" && find . -type f | LC_ALL=C sort | xargs stat -c '%10s  %n') || fail "cannot list $out"
(cd "$out" && sha256sum menu-drive.exe "java/$larger" "java/$smaller") || fail "cannot hash the shipped files"
