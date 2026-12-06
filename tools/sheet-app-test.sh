#!/usr/bin/env bash
#
# A question that floats over its window instead of holding it (pedido de
# 05/12/2026), in the real app (KeepDev) over a daemon of the test's own:
#
#   - File > New Workspace… opens over the window, where a sheet would hang,
#     the keyboard in its field;
#   - taken by its top it moves, and let go half off the screen it comes back
#     in, whole (SheetPlacement.clamp);
#   - with it up, a double click in the terminal selects there and ⌘C copies;
#     a click back on the field finds what was typed in it, and ⌘V pastes
#     what was copied after it;
#   - F6 takes the keyboard to the terminal, and F6 again back to the field;
#   - Esc ends it with nothing done; the next one opens where the last was
#     left, and Return there makes the workspace;
#   - a paste with line breaks asks first, in the same floating question:
#     Esc pastes nothing, Return pastes.
#
# The pointer is used, for real (a drag, a double click, a click): run it with
# nobody at the Mac. Keys go to the app's pid; values are read through the
# accessibility tree. Your app, your daemon and your clipboard are left as
# they were.
#
#   tools/sheet-app-test.sh             builds KeepDev first
#   SKIP_BUILD=1 tools/sheet-app-test.sh

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
SOCKET=/tmp/keep-sheet-$$.sock
WORK=$(mktemp -d /tmp/keep-sheet-XXXXXX)
PASSED=0
FAILED=0
SAVED_CLIP=$(pbpaste 2>/dev/null)

cleanup() {
    [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null
    [ -n "${DAEMON_PID:-}" ] && kill "$DAEMON_PID" 2>/dev/null
    printf %s "$SAVED_CLIP" | pbcopy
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

# The pane's program: the screen full of one word run together, so a double click anywhere on it selects some of
# it; then whatever it is sent, echoed by its tty.
cat >"$WORK/shell" <<'SH'
#!/bin/sh
line=$(printf 'palavra7351%.0s' $(seq 40))
i=0
while [ $i -lt 80 ]; do printf '%s\n' "$line"; i=$((i + 1)); done
exec cat >/dev/null
SH
chmod +x "$WORK/shell"

SHELL="$WORK/shell" ./target/release/keepd >"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
sleep 1
./target/release/keep new mod >/dev/null 2>&1 || { say "could not make a workspace"; exit 1; }
cat >"$KEEP_STATE_DIR/windows.json" <<'JSON'
{"0":{"x":40,"y":120,"width":1300,"height":760,"workspaces":["mod"],"tab":{"workspace":"mod","root":1}}}
JSON

stop_app
KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!
sleep 6
place_on_screen
front() {
    osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" \
        >/dev/null 2>&1
}
front
sleep 1
key() { front; "$SENDKEY" "$APP_PID" key "$@"; sleep 0.5; }
text() { front; "$SENDKEY" "$APP_PID" text "$1"; sleep 0.4; }

# The windows on screen, "x y w h" from the top left: the app's own (the wide one) and the question (any other).
main_frame() { "$MOUSE" windows | awk '$4 >= 1000 { print $2, $3, $4, $5; exit }'; }
panel() { "$MOUSE" windows | awk '$4 < 1000 { print $2, $3, $4, $5; exit }'; }
until_panel() {  # until_panel present|gone
    for _ in $(seq 40); do
        if [ "$1" = present ]; then [ -n "$(panel)" ] && return 0; else [ -z "$(panel)" ] && return 0; fi
        sleep 0.25
    done
    return 1
}
field() { "$AX" "$APP_NAME" value "Workspace name" 2>/dev/null; }
# The screens' visible frames, "x y w h" from the top left of the main one, one a line.
screens() {
    osascript -l JavaScript -e '
ObjC.import("AppKit");
var all = $.NSScreen.screens, h = all.objectAtIndex(0).frame.size.height, out = [];
for (var i = 0; i < all.count; i++) {
  var f = all.objectAtIndex(i).visibleFrame;
  out.push([f.origin.x, h - f.origin.y - f.size.height, f.size.width, f.size.height].map(Math.round).join(" "));
}
out.join("\n");'
}
# Whether "x y w h" lies whole inside one of the screens' visible frames.
inside_a_screen() {
    screens | awk -v r="$1" 'BEGIN { split(r, p, " ") }
        { if (p[1] >= $1 && p[2] >= $2 && p[1] + p[3] <= $1 + $3 && p[2] + p[4] <= $2 + $4) ok = 1 }
        END { print ok ? "yes" : "no: " r }'
}
near() {  # near <a> <b> <slack>
    awk -v a="$1" -v b="$2" -v s="$3" 'BEGIN { d = a - b; if (d < 0) d = -d; print (d <= s) ? "yes" : "no: " a " vs " b }'
}
workspaces() {
    ./target/release/keep ls --json 2>/dev/null | python3 -c '
import json, sys
tabs = json.load(sys.stdin)
tabs = tabs.get("abas", tabs) if isinstance(tabs, dict) else tabs
print(" ".join(sorted({t.get("workspace") for t in tabs})))'
}

[ -n "$(main_frame)" ] || { say "no $APP_NAME window on screen"; exit 1; }
read -r MX MY MW MH <<<"$(main_frame)"

say "a question over the window, not hanging from it"
"$AX" "$APP_NAME" menu File "New Workspace…" >/dev/null 2>&1
check "File > New Workspace… puts a question up" yes "$(until_panel present && echo yes || echo no)"
read -r PX PY PW PH <<<"$(panel)"
# SHOT=<file.png>: a picture of the question's window alone, to look at its grip.
[ -n "${SHOT:-}" ] && screencapture -o -x -l "$("$MOUSE" windows | awk '$4 < 1000 { print $1; exit }')" "$SHOT"
check "across the middle of the window, as a sheet hangs" yes "$(near $((PX + PW / 2)) $((MX + MW / 2)) 2)"
check "under the window's top" yes "$([ "$PY" -gt "$MY" ] && [ "$PY" -lt $((MY + 120)) ] && echo yes || echo no)"
text "abc"
check "the keyboard is in its field" abc "$(field)"

say "taken by its top, it moves"
"$MOUSE" drag $((PX + PW / 2)) $((PY + 8)) $((PX + PW / 2 + 300)) $((PY + 8 + 40)) 20 15
sleep 1
read -r QX QY _ _ <<<"$(panel)"
check "moved right with the pointer" yes "$(near "$QX" $((PX + 300)) 3)"
check "and down with it" yes "$(near "$QY" $((PY + 40)) 3)"

say "let go half off the screen, it comes back in"
# The right edge of the screen the window is on: the pointer stops there, and the question, held by its middle, is
# half past it.
EDGE=$(screens | awk -v x="$((MX + MW / 2))" -v y="$((MY + 20))" '
    x >= $1 && x < $1 + $3 && y >= $2 && y < $2 + $4 { print $1 + $3 - 2; exit }')
"$MOUSE" drag $((QX + PW / 2)) $((QY + 8)) "$EDGE" $((QY + 8)) 25 15
sleep 1.5
read -r RX RY RW RH <<<"$(panel)"
check "whole inside the screen once let go" yes "$(inside_a_screen "$RX $RY $RW $RH")"
check "against the edge it was let go past" yes "$(near $((RX + RW)) $((EDGE + 2)) 3)"
grep -aq 'sheet     let go at .*, back to ' "$WORK/app.log"
check "the app says it brought it back" 0 $?

say "the terminal behind it takes clicks and keys"
printf 'não é isto' | pbcopy
"$MOUSE" dblclick $((MX + MW * 6 / 10)) $((MY + MH / 2))
sleep 0.5
check "the question stays up while the terminal is clicked" yes "$([ -n "$(panel)" ] && echo yes || echo no)"
key 8 cmd    # ⌘C
check "a double click selects there and ⌘C copies it" yes "$(pbpaste | grep -q palavra7351 && echo yes || echo no)"
read -r FX FY FW FH <<<"$("$AX" "$APP_NAME" frame "Workspace name" 2>/dev/null)"
"$MOUSE" click $((FX + FW - 10)) $((FY + FH / 2))
sleep 0.5
key 9 cmd    # ⌘V
got=$(field)
check "a click back on the field finds what was typed" yes "$(case "$got" in abc*) echo yes ;; *) echo "no: $got" ;; esac)"
check "and ⌘V pastes what was copied after it" yes "$(case "$got" in abc*palavra7351*) echo yes ;; *) echo "no: $got" ;; esac)"

say "F6: to the terminal and back"
key 97    # F6
text "zq9"
screen=$(./target/release/keep ver mod 1 2>/dev/null)
check "F6 from the question: the keys go to the terminal" yes "$(printf %s "$screen" | grep -q zq9 && echo yes || echo no)"
check "and not to the field" yes "$(case "$(field)" in *zq9*) echo no ;; *) echo yes ;; esac)"
key 97    # F6
text "Q"
check "F6 from the terminal: back in the field, where it was" yes "$(case "$(field)" in *palavra7351Q) echo yes ;; *) echo "no: $(field | tail -c 20)" ;; esac)"

say "Esc and Return, as ever"
key 53    # Esc
check "Esc ends it" yes "$(until_panel gone && echo yes || echo no)"
check "with nothing made" mod "$(workspaces)"
"$AX" "$APP_NAME" menu File "New Workspace…" >/dev/null 2>&1
until_panel present >/dev/null
read -r SX SY _ _ <<<"$(panel)"
check "the next one opens where the last was left" "yes yes" "$(near "$SX" "$RX" 2) $(near "$SY" "$RY" 2)"
text "segundo"
key 36    # Return
check "Return ends it" yes "$(until_panel gone && echo yes || echo no)"
sleep 1
check "and makes the workspace" "mod segundo" "$(workspaces)"

say "a paste that would run itself asks, the same way"
# Whichever tab has the keyboard now: both are read.
screens_text() { ./target/release/keep ver mod 1 2>/dev/null; ./target/release/keep ver segundo 1 2>/dev/null; }
printf 'linha1zx\nlinha2zx\n' | pbcopy
key 9 cmd    # ⌘V
check "⌘V with line breaks asks first, floating over the window" yes "$(until_panel present && echo yes || echo no)"
key 53    # Esc
check "Esc ends it" yes "$(until_panel gone && echo yes || echo no)"
sleep 0.5
check "and nothing is pasted" no "$(screens_text | grep -q linha1zx && echo yes || echo no)"
key 9 cmd    # ⌘V
until_panel present >/dev/null
key 36    # Return
check "Return ends it" yes "$(until_panel gone && echo yes || echo no)"
sleep 0.5
check "and pastes" yes "$(screens_text | grep -q linha2zx && echo yes || echo no)"

if [ "$FAILED" -gt 0 ]; then
    say ""
    say "the app's account of its questions:"
    grep -a 'sheet ' "$WORK/app.log" | tail -20 | sed 's/^/  /'
fi
say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
