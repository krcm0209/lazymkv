#!/usr/bin/env bash
# Prints one version's text from the changelog, for the draft release that release.yml's publish job makes.
#
# The text is what stands between the heading "## <version>" and the next heading of that level, or the file's end,
# without the blank lines around it. The heading must be exactly that line: no date and nothing else behind the
# version. The file's line ends may be Windows ones; the text comes out with line feeds.
#
# Exits 1 with "refused: <reason>" when the changelog has no such section, has two of them, or has one without text,
# so that no release goes out without its notes; exits 2 on a usage error or when the changelog is not a file.
# notes-selftest.sh beside it tests this script.
# Usage: bash packaging/release/notes.sh <changelog> <version>
set -euo pipefail

if [ "$#" -ne 2 ] || [ -z "$2" ]; then
  echo "usage: bash packaging/release/notes.sh <changelog> <version>" >&2
  exit 2
fi
changelog="$1"
heading="## $2"
[ -f "$changelog" ] || { echo "notes: $changelog is not a file" >&2; exit 2; }
refused() { echo "refused: $*" >&2; exit 1; }

# The headings and the text are read outside code blocks only (between two lines that start with ``` or ~~~).
read_log() {
  tr -d '\r' < "$changelog" | HEADING="$heading" WANT="$1" awk '
    /^ *(```|~~~)/ { code = !code }
    !code && /^## / { inside = $0 == ENVIRON["HEADING"]; found += inside; if (inside) next }
    inside && ENVIRON["WANT"] == "text"
    END { if (ENVIRON["WANT"] == "count") print found + 0 }'
}
sections="$(read_log count)"
[ "$sections" -ne 0 ] || refused "$changelog has no section \"$heading\""
[ "$sections" -eq 1 ] || refused "$changelog has $sections sections \"$heading\""

# $(...) drops the blank lines at the end, and sed those at the start.
text="$(read_log text | sed '/[^[:space:]]/,$!d')"
[ -n "$text" ] || refused "$changelog's section \"$heading\" is empty"
printf '%s\n' "$text"
