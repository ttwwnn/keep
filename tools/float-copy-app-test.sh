#!/usr/bin/env bash
#
# Floating panes and copy mode, in the real app (KeepDev) over a daemon of the
# test's own.
#
#   - ⌥⌘↩ takes the pane with the keyboard out of the split to float over the
#     tab; the daemon says so (`keep ls --json`, "flutua"), the bar moves it,
#     ⌥⌘M puts it away as a capsule, the capsule shows it again, ⌥⌘↩ puts it
#     back in the split; the one pane left in a split does not float.
#   - ⇧⌘C is copy mode: gg, v, e, y copy a word; V a line; / finds; ⌃V a block;
#     Esc leaves with nothing copied; the indicator says the mode; no key of
#     the mode reaches the program (its tty echoes whatever it is sent).
#
# Each pane's program prints three known lines and then echoes what it is
# sent. Keys are posted to the app's pid; the pointer is used for one drag
# and two clicks, unless PONTEIRO=0.
#
#   tools/float-copy-app-test.sh               everything
#   PONTEIRO=0 tools/float-copy-app-test.sh    without the steps that take the real pointer (a drag, two clicks):
#                                              keys go to the app's pid, presses go through the accessibility tree
#
# Your app and your daemon are never touched. The clipboard is put back.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
SOCKET=/tmp/keep-float-$$.sock
WORK=$(mktemp -d /tmp/keep-float-XXXXXX)
PASSED=0
FAILED=0

cleanup() {
    [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null
    [ -n "${DAEMON_PID:-}" ] && kill "$DAEMON_PID" 2>/dev/null
    [ -n "${SAVED_CLIP+x}" ] && printf %s "$SAVED_CLIP" | pbcopy
    [ -n "${KEEP_WORK:-}" ] && say "kept: $WORK" || rm -rf "$WORK"
    rm -f "$SOCKET"
}
trap cleanup EXIT INT TERM

say() { printf '%s\n' "$*"; }
check() {  # check <what> <wanted> <got>
    if [ "$3" = "$2" ]; then
        say "  ok    $1"
        PASSED=$((PASSED + 1))
    else
        say "  FAIL  $1"
        say "        wanted: $2"
        say "        got:    $3"
        FAILED=$((FAILED + 1))
    fi
}

if [ "${SKIP_BUILD:-}" != 1 ]; then
    say "building $APP_NAME, the client and the daemon (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
fi
for tool in sendkey mousedrag axpress; do
    swiftc -O "tools/$tool.swift" -o "$WORK/$tool" 2>/dev/null || { say "could not build $tool"; exit 1; }
done
SENDKEY=$WORK/sendkey
MOUSE=$WORK/mousedrag
AX=$WORK/axpress

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
mkdir -p "$KEEP_STATE_DIR"
require_scratch_socket
rm -f "$SOCKET"

# Every pane's program: three known lines, then whatever it is sent, echoed by its tty.
cat >"$WORK/shell" <<'SH'
#!/bin/sh
printf 'linha um\nsegunda linha aqui\nterceira alfa beta\n'
exec cat >/dev/null
SH
chmod +x "$WORK/shell"

SHELL="$WORK/shell" ./target/release/keepd >"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
sleep 1
./target/release/keep new flt >/dev/null 2>&1 || { say "could not make a workspace"; exit 1; }
cat >"$KEEP_STATE_DIR/windows.json" <<'JSON'
{"0":{"x":40,"y":120,"width":1300,"height":760,"workspaces":["flt"],"tab":{"workspace":"flt","root":1}}}
JSON

stop_app
KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!
sleep 6
place_on_screen
activate() {
    osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" \
        >/dev/null 2>&1
    sleep 0.5
}
activate
sleep 1

# What the daemon says of pane $1 of the workspace: its float, as `keep ls --json` puts it.
float_of() {
    ./target/release/keep ls --json 2>/dev/null | python3 -c '
import json, sys
tabs = json.load(sys.stdin)
tabs = tabs.get("abas", tabs) if isinstance(tabs, dict) else tabs
for t in tabs:
    if t.get("workspace") == "flt" and t.get("aba") == int(sys.argv[1]):
        f = t.get("flutua")
        print("split" if f is None else "%s %s %s %s %s" % (f["modo"], f["x"], f["y"], f["largura"], f["altura"]))
' "$1"
}
float_mode() { float_of "$1" | cut -d' ' -f1; }
panes() {
    ./target/release/keep ls --json 2>/dev/null | python3 -c '
import json, sys
tabs = json.load(sys.stdin)
tabs = tabs.get("abas", tabs) if isinstance(tabs, dict) else tabs
print(len([t for t in tabs if t.get("workspace") == "flt"]))'
}
wait_for() {  # wait_for <command...>: until it succeeds, ten seconds at most
    for _ in $(seq 40); do "$@" >/dev/null 2>&1 && return 0; sleep 0.25; done
    return 1
}
key() { "$SENDKEY" "$APP_PID" key "$@"; sleep 0.4; }
text() { "$SENDKEY" "$APP_PID" text "$1"; sleep 0.4; }

say ""
say "a pane floats, goes away as a capsule, comes back, and goes back to the split (keys and the accessibility tree)"
key 2 cmd                                  # ⌘D: a pane beside, with the keyboard
wait_for test "$(panes)" = 2
check "the tab has two panes" "2" "$(panes)"
key 36 alt cmd                             # ⌥⌘↩
wait_for test "$(float_mode 2)" = mostrado
check "⌥⌘↩ floats the pane with the keyboard" "mostrado" "$(float_mode 2)"
check "the root stays in the split" "split" "$(float_of 1)"
"$AX" "$APP_NAME" frame floating-pane >/dev/null
check "a floating pane is on screen" "0" "$?"
# Asked of the window as a click is (KEEP_TRACE): its terminal, laid out at the pane's size, not the pane's frame.
wait_for grep -aq 'hit flt/1/2 middle → surface 2 ' "$WORK/app.log"
HIT=$(grep -a 'hit flt/1/2 middle' "$WORK/app.log" | tail -1 | sed -E 's/.*middle → (surface [0-9]+|[A-Za-z]+).*/\1/')
check "a click in the middle of the floating pane reaches its terminal" "surface 2" "$HIT"
FRAME=$(float_of 2)

key 46 alt cmd                             # ⌥⌘M: put away, the keyboard back to the split
wait_for test "$(float_mode 2)" = guardado
check "⌥⌘M puts it away" "guardado" "$(float_mode 2)"
"$AX" "$APP_NAME" frame float-capsules >/dev/null
check "a capsule stands for it at the tab's foot" "0" "$?"
check "the frame stays while it is away" "$(echo "$FRAME" | cut -d' ' -f2-)" "$(float_of 2 | cut -d' ' -f2-)"
key 36 alt cmd                             # ⌥⌘↩ on the root, the whole of the split now
sleep 1
check "the pane that is the whole split does not float" "split" "$(float_mode 1)"
key 46 alt cmd                             # ⌥⌘M again: shown again, with the keyboard
wait_for test "$(float_mode 2)" = mostrado
check "⌥⌘M again shows it again" "mostrado" "$(float_mode 2)"
key 46 alt cmd
wait_for test "$(float_mode 2)" = guardado
"$AX" "$APP_NAME" press float-capsule-2 >/dev/null 2>&1
wait_for test "$(float_mode 2)" = mostrado
check "a press on the capsule shows it again" "mostrado" "$(float_mode 2)"
key 36 alt cmd                             # ⌥⌘↩ on the floating pane: back to the split
wait_for test "$(float_mode 2)" = split
check "⌥⌘↩ again puts it back in the split" "split" "$(float_mode 2)"
# Never sized to nothing on the way: its lines would be reflowed a character to a row in the daemon.
sleep 1
check "its lines are whole after floating, going away and coming back" "1" \
    "$(./target/release/keep ver flt 2 2>/dev/null | grep -c 'segunda linha aqui')"
# Nor for a moment (KEEP_TRACE says each time a terminal is laid out at no size): a layout pass that zeroes it and
# the next that sizes it again would leave the lines whole and the program redrawn twice.
check "its terminal is never laid out at no size on the way" "0" "$(grep -ac 'flt/2 to no size' "$WORK/app.log")"
# And sized by the split again, not left at the size it floated at: the two halves alike.
size_of() {
    ./target/release/keep ls --json 2>/dev/null | python3 -c '
import json, sys
for t in json.load(sys.stdin)["abas"]:
    if t["workspace"] == "flt" and t["aba"] == int(sys.argv[1]):
        print("%sx%s" % (t["tamanho"]["colunas"], t["tamanho"]["linhas"]))' "$1"
}
check "back in the split, it is sized as the split's other half" "$(size_of 1)" "$(size_of 2)"

# With the pointer: the bar moves a pane, a click gives a floating pane the keyboard. It takes the real pointer for a
# few seconds; PONTEIRO=0 leaves it alone (somebody is using the machine).
if [ "${PONTEIRO:-1}" = 1 ]; then
    say ""
    say "with the pointer"
    key 36 alt cmd                         # pane 2 floats again
    wait_for test "$(float_mode 2)" = mostrado
    sleep 1
    BEFORE=$(float_of 2)
    read -r PX PY PW PH <<<"$("$AX" "$APP_NAME" frame floating-pane)"
    if [ -n "${PH:-}" ]; then
        BX=$(( ${PX%.*} + ${PW%.*} / 3 )); BY=$(( ${PY%.*} + 11 ))
        activate
        "$MOUSE" drag "$BX" "$BY" "$((BX - 90))" "$((BY + 70))" 20 15
        sleep 1.5
    fi
    AFTER=$(float_of 2)
    [ "$AFTER" != "$BEFORE" ] && moved=yes || moved=no
    check "the bar moves it, and the daemon keeps where ($BEFORE → $AFTER)" "yes" "$moved"
    check "and its size, as it was" "$(echo "$BEFORE" | cut -d' ' -f4-5)" "$(echo "$AFTER" | cut -d' ' -f4-5)"
    read -r PX PY PW PH <<<"$("$AX" "$APP_NAME" frame floating-pane)"
    if [ -n "${PH:-}" ]; then
        activate
        "$MOUSE" click "$(( ${PX%.*} + ${PW%.*} + 25 ))" "$(( ${PY%.*} + ${PH%.*} / 2 ))"   # the split beside it
        sleep 0.5
        activate
        "$MOUSE" click "$(( ${PX%.*} + ${PW%.*} / 2 ))" "$(( ${PY%.*} + ${PH%.*} / 2 ))"   # inside the floating pane
        sleep 0.5
    fi
    key 36 alt cmd                         # with the keyboard back in it: to the split
    wait_for test "$(float_mode 2)" = split
    check "a click inside the floating pane gives it the keyboard" "split" "$(float_mode 2)"
fi

say ""
say "copy mode"
SAVED_CLIP=$(pbpaste)
printf %s "antes" | pbcopy
# The pane with the keyboard, as the app last said it; both panes show the same lines.
FOCUSED=$(grep -a 'focus     pane flt/1/' "$WORK/app.log" | tail -1 | sed -E 's|.*flt/1/([0-9]+).*|\1|')
FOCUSED=${FOCUSED:-1}
screen_before=$(./target/release/keep ver flt "$FOCUSED" 2>/dev/null)

activate
key 8 shift cmd                            # ⇧⌘C
INDICATOR=$("$AX" "$APP_NAME" value copy-mode-indicator 2>/dev/null)
check "the indicator says the mode" "cópia" "$INDICATOR"
text "gg"; text "v"; text "e"; text "y"
check "gg v e y copies the first word" "linha" "$(pbpaste)"
"$AX" "$APP_NAME" value copy-mode-indicator >/dev/null 2>&1 && gone=no || gone=yes
check "y leaves the mode" "yes" "$gone"

activate
key 8 shift cmd
text "gg"; text "j"; text "V"; text "y"
check "V copies the line" "segunda linha aqui" "$(pbpaste)"

activate
key 8 shift cmd
text "/alfa"; key 36; text "v"; text "e"; text "y"
check "/ finds, and the word found is copied" "alfa" "$(pbpaste)"

activate
key 8 shift cmd
text "gg"; key 9 ctrl; text "jj"; text "l"; text "y"
check "⌃V copies a block" "$(printf 'li\nse\nte')" "$(pbpaste)"

printf %s "antes" | pbcopy
activate
key 8 shift cmd
text "v"; text "e"; key 53                 # Esc
check "Esc leaves with nothing copied" "antes" "$(pbpaste)"
"$AX" "$APP_NAME" value copy-mode-indicator >/dev/null 2>&1 && gone=no || gone=yes
check "and the indicator goes" "yes" "$gone"

screen_after=$(./target/release/keep ver flt "$FOCUSED" 2>/dev/null)
check "no key of the mode reached the program" "$screen_before" "$screen_after"

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
