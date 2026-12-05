#!/usr/bin/env bash
#
# What is news for a system notification (TabEvent in Model/Snapshots.swift): a Claude or Codex turn that ended, a
# question that came up, what a tab said about itself (`keep estado`), and the same news about the same tab only
# once in a while (tools/notify-test/main.swift). TabID, ClaudeActivity and TabEvent are taken out of Snapshots.swift
# and compiled with the test alone: Foundation only, no app. Seconds.
#
#   tools/notify-test.sh
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-notify-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
python3 - apps/macos/Sources/Keep/Model/Snapshots.swift "$WORK/Events.swift" <<'PY'
import sys
s = open(sys.argv[1]).read()
out = ["import Foundation\n"]
for head in ("struct TabID: Hashable", "enum ClaudeActivity: Hashable {", "struct TabEvent: Equatable {"):
    start = s.index(head)
    end = s.index("\n}\n", start) + 3
    out.append(s[start:end])
open(sys.argv[2], "w").write("\n".join(out))
PY
swiftc -O "$WORK/Events.swift" tools/notify-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
    cat "$WORK/build.log"; exit 1
}
"$WORK/test"
