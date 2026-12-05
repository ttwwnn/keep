#!/usr/bin/env bash
#
# The keyboard's copy mode: vim's motions, the selections and the text they
# copy (apps/macos/Sources/Keep/Model/CopyMode.swift), through the cases the
# Windows app runs too (apps/windows/src/copyMode.cases.json). No app. Seconds.
#
#   tools/copy-mode-test.sh             the check
#   tools/copy-mode-test.sh --sabotage  and then broken motions, each of which
#                                       it must fail
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-copy-mode-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
SOURCE=apps/macos/Sources/Keep/Model/CopyMode.swift
CASES=apps/windows/src/copyMode.cases.json

build() {  # build <CopyMode.swift>
    swiftc -O "$1" tools/copy-mode-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
        grep -E "error" "$WORK/build.log" | head -5; return 1; }
}

build "$SOURCE" || exit 1
"$WORK/test" "$CASES"
status=$?
[ "${1:-}" = "--sabotage" ] || exit $status
[ $status -eq 0 ] || { echo "the check itself fails; nothing to sabotage"; exit 1; }

echo
echo "sabotage: each of these must fail"
sabotage() {  # sabotage <what> <old|||new>
    python3 - "$SOURCE" "$WORK/Broken.swift" "$2" <<'PY'
import sys
s = open(sys.argv[1]).read()
old, new = sys.argv[3].split("|||")
if s.count(old) != 1:
    sys.exit("sabotage target found %d times: %r" % (s.count(old), old))
open(sys.argv[2], "w").write(s.replace(old, new))
PY
    [ $? -eq 0 ] || { echo "  could not sabotage: $1"; return 1; }
    build "$WORK/Broken.swift" || { echo "  broken source did not build: $1"; return 1; }
    if "$WORK/test" "$CASES" >"$WORK/out.txt"; then
        echo "  NOT CAUGHT  $1"; return 1
    fi
    echo "  caught      $1: $(grep -m1 FAIL "$WORK/out.txt" | cut -c7-)"
}
ok=0
sabotage "punctuation is part of a word" \
    'if let scalar = s.unicodeScalars.first, CharacterSet.alphanumerics.contains(scalar) { return 1 }|||return 1' || ok=1
sabotage "w does not stop on an empty line" \
    'if p != cursor, isEmptyLine(p) { return p }|||_ = 0' || ok=1
sabotage "a wrapped row is copied with a line break" \
    'let joins = selection != .block && rows[span.row].wrapped && !last|||let joins = false' || ok=1
sabotage "the search ignores case always" \
    'let folding = query == query.lowercased()|||let folding = true' || ok=1
sabotage "the screen does not follow the cursor" \
    'if cursor.row >= top + height { top = cursor.row - height + 1 }|||_ = 0' || ok=1
sabotage "the cursor lands on half a wide character" \
    'while next > 0, next < columns, cell(cursor.row, next).isEmpty { next += step }|||_ = 0' || ok=1
sabotage "t stands still when repeated" \
    'if till, repeating || i > 0 { from += forward ? 1 : -1 }|||_ = 0' || ok=1
sabotage "a block takes the whole rows" \
    'let left = min(anchor.col, cursor.col), right = max(anchor.col, cursor.col)|||let left = 0, right = columns - 1' || ok=1
exit $ok
