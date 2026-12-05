#!/usr/bin/env bash
#
# The app's reading of config.lua (apps/macos/Sources/Keep/Model/LuaConfig.swift): the answer of `keep lua conferir
# --json`, the footer's line, what `keep lua rodar` says, the file's theme and font over the palette's, the files'
# marks and the runner's waits. Built from that file alone (tools/lua-config-test/main.swift): Foundation, no app.
# Seconds.
#
#   tools/lua-config-test.sh             the check
#   tools/lua-config-test.sh --sabotage  and then broken readings, each of which it must fail
#
# The core's side: cargo test -p keep, and tools/lua-test.sh.
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-lua-config-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
SOURCE=apps/macos/Sources/Keep/Model/LuaConfig.swift

build() {  # build <LuaConfig.swift>
    swiftc -O "$1" tools/lua-config-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
        grep -E "error" "$WORK/build.log" | head -5; return 1; }
}

build "$SOURCE" || exit 1
"$WORK/test"
status=$?
[ "${1:-}" = "--sabotage" ] || exit $status
[ $status -eq 0 ] || { echo "the reading itself fails; nothing to sabotage"; exit 1; }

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
    build "$WORK/Broken.swift" || { echo "  broken reading did not build: $1"; return 1; }
    if "$WORK/test" >"$WORK/out.txt"; then
        echo "  NOT CAUGHT  $1"; return 1
    fi
    echo "  caught      $1: $(grep -m1 FAIL "$WORK/out.txt" | cut -c9-)"
}
ok=0
sabotage "a pair's halves swapped" \
    'reading.theme = "dark:\(dark),light:\(light)"|||reading.theme = "dark:\(light),light:\(dark)"' || ok=1
sabotage "a file that did not run taken as one that did" \
    'ran: config != nil|||ran: true' || ok=1
sabotage "only a layout is work for the runner" \
    'reading.automates = layouts + events > 0|||reading.automates = layouts > 0' || ok=1
sabotage "the footer's line without how many more" \
    'return problems.count == 1 ? said : "\(said) (e mais \(problems.count - 1))"|||return said' || ok=1
sabotage "the file's whole path kept" \
    'if problem.hasPrefix(file + ":") { return name + problem.dropFirst(file.count) }|||'
sabotage "the file's name put before a Lua error too" \
    'return first.hasSuffix(".lua") ? problem :|||return false ? problem :' || ok=1
sabotage "what the file prints taken for a problem" \
    'guard line.hasPrefix(mark) else { return nil }|||guard line.hasPrefix(mark) else { return line }' || ok=1
sabotage "a theme the file no longer names stays" \
    'if current[keyPath: path] == before { next[keyPath: path] = nil }|||' || ok=1
sabotage "a size zoomed since goes back too" \
    'if current[keyPath: path] == before {|||if true {' || ok=1
sabotage "a theme this Mac does not have taken" \
    'guard !kept.contains(path) else { return }|||' || ok=1
sabotage "the waits never short again" \
    'if ran >= Self.settled { stops = 0 }|||' || ok=1
sabotage "a file saved in place of the old one is the same mark" \
    'return "\(size)|\(changed)|\(inode)"|||return "\(size)|\(changed)"' || ok=1
exit $ok
