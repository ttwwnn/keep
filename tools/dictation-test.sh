#!/usr/bin/env bash
#
# Voice dictation's text (apps/macos/Sources/Keep/Model/DictationText.swift): a guess replaces the one before, a
# finished utterance stays, what was written before is never erased, no line break is typed, off after a minute of
# silence. No app, no microphone. Seconds.
#
#   tools/dictation-test.sh             the check
#   tools/dictation-test.sh --sabotage  and then broken text, each of which it must fail
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-dictation-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
SOURCE=apps/macos/Sources/Keep/Model/DictationText.swift

build() {  # build <DictationText.swift>
    swiftc -O "$1" tools/dictation-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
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
sabotage "the last guess is not erased" \
    'let edit = Edit(erase: partial.count - common|||let edit = Edit(erase: 0' || ok=1
sabotage "it erases one character too many" \
    'Edit(erase: partial.count - common,|||Edit(erase: partial.count - common + 1,' || ok=1
sabotage "a finished utterance is erased by the next" \
    '            partial = ""|||            partial = next' || ok=1
sabotage "no space between utterances" \
    '{ spaceBefore = true }|||{ _ = 0 }' || ok=1
sabotage "a line break is typed" \
    '$0.isNewline || $0 == "\t" ? " " : $0|||$0' || ok=1
sabotage "accents are typed decomposed" \
    'text.precomposedStringWithCanonicalMapping.map|||text.decomposedStringWithCanonicalMapping.map' || ok=1
sabotage "a task's finished utterance is typed again" \
    '            settledInTask = whole|||' || ok=1
sabotage "a new task still strips the last one's words" \
    '        settledInTask = ""
    }|||    }' || ok=1
sabotage "silence never turns it off" \
    'now - lastHeard >= Self.silenceLimit|||false' || ok=1
sabotage "hearing does not start the minute again" \
    '-> Edit {
        lastHeard = now|||-> Edit {' || ok=1
exit $ok
