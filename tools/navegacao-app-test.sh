#!/usr/bin/env bash
#
# Navigation and the keyboard, in the real app (KeepDev) over a daemon of the
# test's own:
#
#   - ⌥⌘[ and ⌥⌘] go back and forward through the panes and tabs the keyboard
#     was in, as a browser does; a visit made from back along the way cuts
#     what lay ahead; at either end nothing moves. Also from the palette.
#   - atalhos.json (in the test's own XDG_CONFIG_HOME): read at the start, read
#     again when it changes; a key chosen there works and the default it
#     replaced does not; what cannot be used is said in the palette; a file
#     that does not read changes nothing.
#   - ⌘↩ on a command's row in the palette: the next key is its key, written
#     to the file; a key that is another command's is taken with ↩ and leaves
#     that one without; a key that cannot be had is refused, said why; ⌫ puts
#     the command's own key back.
#   - ⌃⌘I: the file picker, and the path picked typed where the cursor is,
#     escaped for the shell.
#   - The cursor's eight effects, chosen in the palette: each one written to
#     the config and loaded by libghostty itself (its own log says so, and no
#     shader error), and None takes it away.
#
# Keys are posted to the app's pid; menus and values are read through the
# accessibility tree. The pointer is never used. Your app, your daemon and
# your ~/.config are never touched.
#
#   tools/navegacao-app-test.sh             builds KeepDev first
#   SKIP_BUILD=1 tools/navegacao-app-test.sh

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
SOCKET=/tmp/keep-nav-$$.sock
WORK=$(mktemp -d /tmp/keep-nav-XXXXXX)
PASSED=0
FAILED=0

cleanup() {
    [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null
    [ -n "${DAEMON_PID:-}" ] && kill "$DAEMON_PID" 2>/dev/null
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
for tool in sendkey axpress mousedrag; do  # mousedrag only to list the window, for SHOT
    swiftc -O "tools/$tool.swift" -o "$WORK/$tool" 2>/dev/null || { say "could not build $tool"; exit 1; }
done
SENDKEY=$WORK/sendkey
AX=$WORK/axpress

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
export XDG_CONFIG_HOME=$WORK/config
SHORTCUTS=$XDG_CONFIG_HOME/keep/atalhos.json
# The folder ⌃⌘I opens at: shell syntax in its name, nothing a URL has to escape (OSC 7 below says it as one).
PICKED=$WORK/a\&b\(1\)
mkdir -p "$KEEP_STATE_DIR" "$XDG_CONFIG_HOME/keep" "$PICKED"
require_scratch_socket
rm -f "$SOCKET"

# Every pane's program: a known line, then whatever it is sent, echoed by its tty — and, after each line, where it
# is, as a shell's prompt says it (OSC 7): the folder ⌃⌘I's picker opens at.
cat >"$WORK/shell" <<SH
#!/bin/sh
printf 'pronto\n'
while IFS= read -r line; do printf '\033]7;file://localhost%s\007' '$PICKED'; done
SH
chmod +x "$WORK/shell"

SHELL="$WORK/shell" ./target/release/keepd >"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
sleep 1
./target/release/keep new nav >/dev/null 2>&1 || { say "could not make a workspace"; exit 1; }
cat >"$KEEP_STATE_DIR/windows.json" <<'JSON'
{"0":{"x":40,"y":120,"width":1300,"height":760,"workspaces":["nav"],"tab":{"workspace":"nav","root":1}}}
JSON
# Chosen before the app starts: ⌘E opens a tab, and ⌘T, given away, does nothing.
printf '{ "newTab": "cmd+e" }\n' >"$SHORTCUTS"

stop_app
# GHOSTTY_LOG=stderr: libghostty's own log in app.log too, which is where it says each shader it loaded or could not.
GHOSTTY_LOG=stderr KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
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

wait_for() {  # wait_for <command...>: until it succeeds, ten seconds at most
    for _ in $(seq 40); do "$@" >/dev/null 2>&1 && return 0; sleep 0.25; done
    return 1
}
# Each key and each text to the app in front: one that somebody at the machine took the front from while the test ran
# reads keys with no window to give them to, and every check after that one fails for a reason that is nobody's defect.
front() {
    osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" \
        >/dev/null 2>&1
}
key() { front; "$SENDKEY" "$APP_PID" key "$@"; sleep 0.5; }
text() { front; "$SENDKEY" "$APP_PID" text "$1"; sleep 0.4; }
# The pane with the keyboard, as the app last said it: workspace/tab/pane.
focused() {
    grep -a 'focus     pane nav/' "$WORK/app.log" | grep -av 'not taken' | tail -1 \
        | sed -E 's|.*pane (nav/[0-9]+/[0-9]+).*|\1|'
}
is_focused() { [ "$(focused)" = "$1" ]; }
panes() {
    ./target/release/keep ls --json 2>/dev/null | python3 -c '
import json, sys
tabs = json.load(sys.stdin)
tabs = tabs.get("abas", tabs) if isinstance(tabs, dict) else tabs
print(len([t for t in tabs if t.get("workspace") == "nav"]))'
}
has_panes() { [ "$(panes)" = "$1" ]; }
# What atalhos.json says of a command: its key, "" for none, "-" when it is not there.
chosen() {
    python3 -c '
import json, sys
try:
    data = json.load(open(sys.argv[1]))
except Exception:
    print("unreadable"); sys.exit()
print(data.get(sys.argv[2], "-") if isinstance(data.get(sys.argv[2], "-"), str) else "false")' "$SHORTCUTS" "$1"
}
counter() { "$AX" "$APP_NAME" value picker-counter 2>/dev/null; }
# Esc until no picker is up: the palette stays up after a key is chosen, so the next ⇧⌘P would be the closing half.
close_palette() {
    for _ in 1 2 3; do
        "$AX" "$APP_NAME" value picker-counter >/dev/null 2>&1 || return 0
        key 53
    done
}
palette() {  # palette <filter>: the commands, filtered, in a palette opened afresh
    close_palette
    activate
    "$SENDKEY" "$APP_PID" key 35 shift cmd; sleep 0.8   # ⇧⌘P
    [ -z "$1" ] || { "$SENDKEY" "$APP_PID" text "$1"; sleep 0.6; }
}

say ""
say "the focus history: back and forward through where the keyboard was"
wait_for is_focused nav/1/1
check "the keyboard starts in the first pane" "nav/1/1" "$(focused)"
key 2 cmd                                  # ⌘D: a pane beside
wait_for is_focused nav/1/2
check "⌘D splits, and the new pane has the keyboard" "nav/1/2" "$(focused)"
key 14 cmd                                 # ⌘E: newTab, as atalhos.json says
wait_for is_focused nav/3/3
check "⌘E opens a tab (atalhos.json, read at the start)" "nav/3/3" "$(focused)"
key 17 cmd                                 # ⌘T: given away
sleep 1
check "⌘T, given away, opens nothing" "3" "$(panes)"
key 33 alt cmd                             # ⌥⌘[
wait_for is_focused nav/1/2
check "⌥⌘[ goes back to the pane before" "nav/1/2" "$(focused)"
key 33 alt cmd
wait_for is_focused nav/1/1
check "and again, to the one before it" "nav/1/1" "$(focused)"
key 33 alt cmd
sleep 0.5
check "at the start of the way, back goes nowhere" "1" "$(grep -ac 'history   back: nowhere to go' "$WORK/app.log")"
check "and the keyboard stays" "nav/1/1" "$(focused)"
key 30 alt cmd                             # ⌥⌘]
wait_for is_focused nav/1/2
check "⌥⌘] goes forward" "nav/1/2" "$(focused)"
key 30 alt cmd
wait_for is_focused nav/3/3
check "and forward again, to the other tab" "nav/3/3" "$(focused)"
key 30 alt cmd
sleep 0.5
check "at the end of the way, forward goes nowhere" "1" "$(grep -ac 'history   forward: nowhere to go' "$WORK/app.log")"
palette "back to the pane"
key 36                                     # ↩ on "Back to the pane, tab or workspace before"
wait_for is_focused nav/1/2
check "the palette's Back does what ⌥⌘[ does" "nav/1/2" "$(focused)"
key 2 cmd                                  # a visit from back along the way: a pane beside pane 2
wait_for is_focused nav/1/4
check "a new pane from there has the keyboard" "nav/1/4" "$(focused)"
key 30 alt cmd
sleep 0.5
check "and what lay ahead is cut: forward goes nowhere" "2" "$(grep -ac 'history   forward: nowhere to go' "$WORK/app.log")"
check "the keyboard stays in the new pane" "nav/1/4" "$(focused)"

say ""
say "atalhos.json, read again when it changes"
printf '{ "newTab": "cmd+e", "splitRight": "ctrl+cmd+d" }\n' >"$SHORTCUTS"
sleep 3
before=$(panes)
activate
key 2 cmd                                  # ⌘D, given away now
sleep 1
check "⌘D, given away in the file, splits nothing" "$before" "$(panes)"
key 2 ctrl cmd                             # ⌃⌘D, splitRight's now
wait_for has_panes $((before + 1))
check "⌃⌘D splits, read from the file as it changed" "$((before + 1))" "$(panes)"
printf '{ "newTab": "cmd+q", "splitRight": "ctrl+cmd+d" }\n' >"$SHORTCUTS"
sleep 3
palette ""
check "a key that cannot be had is said in the palette" \
    "atalhos.json: “newTab”: ⌘Q belongs to macOS" "$(counter)"
close_palette
printf '{ oops\n' >"$SHORTCUTS"
sleep 3
palette ""
case "$(counter)" in "atalhos.json was not read"*) said=yes ;; *) said="no: $(counter)" ;; esac
check "a file that does not read is said in the palette" "yes" "$said"
close_palette
before=$(panes)
key 2 ctrl cmd
wait_for has_panes $((before + 1))
check "and the keys stay as they were: ⌃⌘D still splits" "$((before + 1))" "$(panes)"
rm -f "$SHORTCUTS"
sleep 3

say ""
say "a key chosen in the palette (⌘↩ on a command's row)"
palette "split down"
key 36 cmd                                 # ⌘↩
case "$(counter)" in "press the new key for “Split down”"*) asked=yes ;; *) asked="no: $(counter)" ;; esac
check "⌘↩ asks for the key" "yes" "$asked"
key 14 alt cmd                             # ⌥⌘E
check "the key pressed is written to the file" "alt+cmd+e" "$(chosen splitDown)"
check "and said" "“Split down”: ⌥⌘E" "$(counter)"
close_palette
before=$(panes)
key 14 alt cmd
wait_for has_panes $((before + 1))
check "⌥⌘E splits down" "$((before + 1))" "$(panes)"
palette "split right"
key 36 cmd
key 14 alt cmd                             # Split down's
case "$(counter)" in "⌥⌘E is “Split down”'s"*) warned=yes ;; *) warned="no: $(counter)" ;; esac
check "a key that is another command's is said whose" "yes" "$warned"
check "and nothing is written yet" "-" "$(chosen splitRight)"
key 36                                     # ↩ takes it
check "↩ takes it" "alt+cmd+e" "$(chosen splitRight)"
check "and the other is left without one" "" "$(chosen splitDown)"
palette "new window"
key 36 cmd
key 40 cmd                                 # ⌘K, Keep's own
case "$(counter)" in "⌘K is one of Keep's own"*) refused=yes ;; *) refused="no: $(counter)" ;; esac
check "a key of Keep's own is refused, said why" "yes" "$refused"
key 53                                     # Esc gives up
check "and nothing is written" "-" "$(chosen newWindow)"
close_palette
palette "split down"
key 36 cmd
key 51                                     # ⌫: its own key back
check "⌫ gives the command its own key back: out of the file" "-" "$(chosen splitDown)"
close_palette
before=$(panes)
key 2 shift cmd                            # ⇧⌘D, Split down's own
wait_for has_panes $((before + 1))
check "and ⇧⌘D splits down again" "$((before + 1))" "$(panes)"

say ""
say "⌃⌘I: the picker opens at the tab's folder, and its path is typed where the cursor is"
# In a tab of its own: one pane as wide as the window, so the path is not broken over the narrow panes' lines.
activate
before=$(focused)
key 17 cmd                                 # ⌘T, newTab's own key again since atalhos.json went
moved_from() { [ -n "$(focused)" ] && [ "$(focused)" != "$1" ]; }
wait_for moved_from "$before"
PANE=$(focused | cut -d/ -f3)
# What a pane shows, its lines joined: a line the terminal broke at the edge is one again.
screen() { ./target/release/keep ver nav "$1" 2>/dev/null | tr -d '\n'; }
says() { screen "$1" | grep -q "$2"; }
wait_for says "$PANE" pronto
picked=$(grep -ac 'pwd .*a&b(1)' "$WORK/app.log")
said_where() { [ "$(grep -ac 'pwd .*a&b(1)' "$WORK/app.log")" -gt "$picked" ]; }
key 36                                     # a line: the pane's program says where it is
wait_for said_where
typed=$(grep -ac 'drop .* 1 path(s)' "$WORK/app.log")
key 34 ctrl cmd                            # ⌃⌘I
# The picker is another process of the system's: keys sent to Keep never reach it, and its buttons are pressed
# through the accessibility tree. Nothing chosen in a folder: Insert takes the folder, the one the tab is in.
wait_for "$AX" "$APP_NAME" enabled Insert
check "⌃⌘I puts up the file picker, Insert ready" "1" "$("$AX" "$APP_NAME" enabled Insert 2>/dev/null)"
"$AX" "$APP_NAME" button Insert >/dev/null 2>&1
sleep 1.5
check "Insert types one path" "$((typed + 1))" "$(grep -ac 'drop .* 1 path(s)' "$WORK/app.log")"
seen=$(screen "$PANE" | grep -c 'a\\&b\\(1\\)')
check "the tab's folder is typed, its & and brackets escaped" "1" "$seen"
[ "$seen" = 1 ] || say "        the pane: $(screen "$PANE" | tail -c 300)"
# Whatever happened, no sheet is left over the window for what comes next.
"$AX" "$APP_NAME" button Cancel >/dev/null 2>&1 && sleep 1

say ""
say "the cursor's effects"
for effect in warp sweep comet blaze tapered rainbow gradient frozen; do
    palette "cursor effect"
    key 36                                 # opens the list
    text "$effect"
    key 36
    sleep 1.5
    worn=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("cursorEffect", "-"))' \
        "$KEEP_STATE_DIR/terminal.json" 2>/dev/null)
    check "$effect is worn" "$effect" "$worn"
    wait_for grep -aq "loaded custom shader path=.*cursor-$effect.glsl" "$WORK/app.log"
    check "and libghostty loaded its shader" "1" \
        "$(grep -ac "loaded custom shader path=.*cursor-$effect.glsl" "$WORK/app.log" | tr -d ' ' | sed 's/^[1-9][0-9]*$/1/')"
done
check "no shader failed in libghostty" "0" "$(grep -aci 'spirv error\|error loading custom shaders\|error initializing postprocess' "$WORK/app.log")"
if [ -n "${SHOT:-}" ]; then
    # The window, for a person to look at (SHOT=path.png): Frozen, the last worn above, the moment the cursor jumps
    # from the end of a long line to the start of the next.
    text "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    WID=$("$WORK/mousedrag" windows | awk 'NR == 1 { print $1 }')
    front
    "$SENDKEY" "$APP_PID" key 36
    [ -n "$WID" ] && screencapture -x -o -l "$WID" "$SHOT" 2>/dev/null && say "  shot: $SHOT"
    sleep 1
fi
palette "cursor effect"
key 36
text "none"
key 36
sleep 1.5
worn=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("cursorEffect") or "-")' \
    "$KEEP_STATE_DIR/terminal.json" 2>/dev/null)
check "None takes it away" "-" "$worn"

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
