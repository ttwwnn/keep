#!/usr/bin/env bash
#
# Where a question floating over its window goes when let go: back inside the
# screen, moved the least, its header always in
# (apps/macos/Sources/Keep/Model/SheetPlacement.swift), through the cases the
# Windows app runs too (apps/windows/src/sheetPlace.cases.json), and the place
# kept for the window. No app. Seconds.
#
#   tools/sheet-place-test.sh             the check
#   tools/sheet-place-test.sh --sabotage  and then broken rules, each of which
#                                         it must fail
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-sheet-place-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
SOURCE=apps/macos/Sources/Keep/Model/SheetPlacement.swift
CASES=apps/windows/src/sheetPlace.cases.json

build() {  # build <SheetPlacement.swift>
    swiftc -O "$1" tools/sheet-place-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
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
sabotage "nothing keeps it off the far edge" \
    'return min(max(start, low), high - length)|||return max(start, low)' || ok=1
sabotage "nothing keeps it off the near edge" \
    'return min(max(start, low), high - length)|||return min(start, high - length)' || ok=1
sabotage "a tall one keeps its foot in, and the header goes" \
    'keepHigh: true)|||keepHigh: false)' || ok=1
sabotage "a wide one keeps its right edge in, and the header goes" \
    'low: room.minX, high: room.maxX, keepHigh: false)|||low: room.minX, high: room.maxX, keepHigh: true)' || ok=1
sabotage "the place is kept from the window's foot" \
    'top = window.maxY - frame.maxY|||top = frame.minY - window.minY' || ok=1
exit $ok
