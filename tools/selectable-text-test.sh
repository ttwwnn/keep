#!/usr/bin/env bash
#
# Words that can be selected never carry a name of their own in the macOS app (11/12/2026): on macOS 27 a Text with
# .textSelection(.enabled) and its own .accessibilityLabel asks itself for the name, forever, and the app dies of a
# stack overflow as soon as an accessibility client (VoiceOver, the tests' axtext) reads it while it comes or goes.
# Seen in KeepDev under tools/usage-footer-test.sh; reproduced in a bare SwiftUI window, three times in three. The
# name goes on a group around the words (.accessibilityElement(children: .contain) and the label there), which the
# same reader asked some 40 000 times without harm.
#
#   tools/selectable-text-test.sh
#
# To see it fail: put an .accessibilityLabel back on the footer's account warning, under its .textSelection.

set -uo pipefail
cd "$(dirname "$0")/.."

python3 - apps/macos/Sources <<'PY'
import pathlib, sys

# One chain of modifiers: a line and the lines right under it that start with a dot (comments go through).
bad = []
for path in sorted(pathlib.Path(sys.argv[1]).rglob("*.swift")):
    chain = []
    for number, line in enumerate(path.read_text().splitlines() + [""], 1):
        code = line.strip()
        if code.startswith("//"):
            continue
        if chain and code.startswith("."):
            chain.append((number, code))
            continue
        if any(".textSelection(.enabled)" in c for _, c in chain) and any(c.startswith(".accessibilityLabel(") for _, c in chain):
            bad.append(f"{path}:{chain[0][0]}")
        chain = [(number, code)]
for where in bad:
    print(f"FAIL  selectable words with a name of their own: {where}")
print("ok    no selectable words carry a name of their own" if not bad else "")
sys.exit(1 if bad else 0)
PY
