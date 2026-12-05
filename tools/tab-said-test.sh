#!/usr/bin/env bash
#
# What a tab said about itself (`keep estado`), as the macOS app reads it:
# `TabSaid` (Model/TabEntity.swift) compiled with the enum it colours by,
# taken out of Model/Snapshots.swift, and a stand-in for the daemon's tab
# (tools/tab-said-test/main.swift). No app. Seconds.
#
#   tools/tab-said-test.sh
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-said-XXXXXX)
trap 'rm -rf "$WORK"' EXIT

python3 - apps/macos/Sources/Keep/Model/Snapshots.swift apps/macos/Sources/Keep/Model/TabEntity.swift "$WORK/Said.swift" <<'PY'
import sys
snapshots, entity = open(sys.argv[1]).read(), open(sys.argv[2]).read()
def take(s, head):
    start = s.index(head)
    return s[start:s.index("\n}\n", start) + 3]
out = ["import Foundation\n",
       "enum Daemon { struct Tab { var state: UInt8; var stateText: String; var stateSince: Date? } }\n",
       take(snapshots, "enum ClaudeActivity: Hashable {"),
       take(entity, "struct TabSaid: Hashable {")]
open(sys.argv[3], "w").write("\n".join(out))
PY
swiftc -O "$WORK/Said.swift" tools/tab-said-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
    grep -E "error" "$WORK/build.log" | head -5; exit 1; }
"$WORK/test"
