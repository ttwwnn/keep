#!/usr/bin/env bash
#
# What a tab with floating panes shows: the split without them, by the daemon's
# rule, and what floats over it (apps/macos/Sources/Keep/Model/PaneLayout.swift,
# with PaneState and PaneTree taken out of Model/Snapshots.swift;
# tools/float-layout-test/main.swift). No app. Seconds.
#
#   tools/float-layout-test.sh             the check
#   tools/float-layout-test.sh --sabotage  and then broken rules, each of which
#                                          it must fail
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-float-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
SOURCE=apps/macos/Sources/Keep/Model/PaneLayout.swift

python3 - apps/macos/Sources/Keep/Model/Snapshots.swift "$WORK/Tree.swift" <<'PY'
import sys
s = open(sys.argv[1]).read()
start = s.index("/// One pane beyond a tab's root")
end = s.index("\n}\n", s.index("indirect enum PaneTree")) + 3
open(sys.argv[2], "w").write("import Foundation\n" + s[start:end])
PY

build() {  # build <PaneLayout.swift>
    swiftc -O "$1" "$WORK/Tree.swift" tools/float-layout-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
        grep -E "error" "$WORK/build.log" | head -5; return 1; }
}

build "$SOURCE" || exit 1
"$WORK/test"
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
    if "$WORK/test" >"$WORK/out.txt"; then
        echo "  NOT CAUGHT  $1"; return 1
    fi
    echo "  caught      $1: $(grep -m1 FAIL "$WORK/out.txt" | cut -c7-)"
}
ok=0
sabotage "the heir keeps its own side" \
    'entries[at].dir = dir|||_ = dir' || ok=1
sabotage "a chain is not resolved through" \
    'while let up = departed[parent], hops > 0 {|||while let up = departed[parent], hops > 99 {' || ok=1
sabotage "the whole tab floats" \
    'if away.count == all.count { away.remove(root) }|||_ = 0' || ok=1
sabotage "the youngest pane is the heir" \
    'guard let at = entries.firstIndex(where: { $0.of == gone })|||guard let at = entries.lastIndex(where: { $0.of == gone })' || ok=1
sabotage "a frame dragged out stays out" \
    'let x = min(max(share(rect.minX, of: size.width), 0), scale - w)|||let x = max(share(rect.minX, of: size.width), 0)' || ok=1
exit $ok
