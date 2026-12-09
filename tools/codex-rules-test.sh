#!/usr/bin/env bash
#
# CodexRules — where Keep draws Claude Code's rules round Codex's input box — against made-up screens
# (tools/codex-rules-test/main.swift). Compiled with the file alone: Foundation and AppKit, no app. Seconds.
#
#   tools/codex-rules-test.sh
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-codex-rules-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
swiftc -O apps/macos/Sources/Keep/UI/CodexRules.swift tools/codex-rules-test/main.swift -o "$WORK/test" 2>&1 \
    | grep -E "error" && exit 1
"$WORK/test"
