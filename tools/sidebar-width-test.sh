#!/usr/bin/env bash
#
# The sidebar is the least wide that cuts nothing, up to a third of the screen
# (pedido de 10/12/2026): as wide as its widest row (a workspace's name, a
# tab's row, the footer's lines), measured again when a tab opens, closes or
# is renamed. Nobody drags it and no width is remembered; it is only shown or
# hidden. The window keeps its size through all of it.
#
# A daemon and a workspace of the test's own; read through the trace
# (KEEP_TRACE: "sidebar mínimo N (topo T, linhas L), largura W, falta F") and
# the accessibility tree. No keys, no mouse.
#
#   tools/sidebar-width-test.sh
#
# To see it fail: give `SidebarHost.holdWidth` back only the minimum
# (`item.minimumThickness = width`), or take `.keptWhole` off the tab row.
#
# Your app and your daemon are never touched.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
KEEP=$PWD/$APP/Contents/Resources/keep
SOCKET=/tmp/keep-sbw-$$.sock
WORK=$(mktemp -d /tmp/keep-sbw-XXXXXX)
WS=Lado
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
yes_if() { if "$@"; then echo yes; else echo no; fi; }

if [ -z "${SKIP_BUILD:-}" ]; then
    say "building $APP_NAME, the client, the daemon and the tools (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
fi
swiftc -O tools/axpress.swift -o "$WORK/axpress" 2>/dev/null || { say "could not build axpress"; exit 1; }
swiftc -O tools/axtext.swift -o "$WORK/axtext" 2>/dev/null || { say "could not build axtext"; exit 1; }
swiftc -O tools/mousedrag.swift -o "$WORK/mousedrag" 2>/dev/null || { say "could not build mousedrag"; exit 1; }

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
export KEEP_RESTAURO_ESTADO=$KEEP_STATE_DIR/restauro
mkdir -p "$KEEP_RESTAURO_ESTADO"
# In a tab of the Keep, the `keep` of the test would take that tab for its own.
unset KEEP_WORKSPACE KEEP_TAB
require_scratch_socket
rm -f "$SOCKET"
SHELL=/bin/sh "$APP/Contents/Resources/keepd" >>"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
waited=0
while [ ! -S "$SOCKET" ] && [ "$waited" -lt 40 ]; do sleep 0.25; waited=$((waited + 1)); done
for _ in 1 2; do (cd "$WORK" && "$KEEP" new "$WS" >/dev/null 2>&1); done
"$KEEP" aba renomear "$WS" 1 a >/dev/null
"$KEEP" aba renomear "$WS" 2 b >/dev/null

# A width remembered from before, far wider than anything here needs: no longer a choice anybody made.
printf '{"0":{"folded":[],"isCollapsed":false,"verticalTabs":false,"width":900}}' >"$KEEP_STATE_DIR/sidebar-state.json"
KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!
sleep 4
place_on_screen

said() { grep -a "sidebar  *mínimo" "$WORK/app.log" | tail -1; }
field() { said | sed -E "s/.*$1 (-?[0-9]+).*/\1/"; }
settled() {  # settled: the last word, once it has stopped changing for two seconds
    local last now
    for _ in $(seq 1 20); do
        last=$(said); sleep 2; now=$(said)
        [ "$now" = "$last" ] && [ -n "$now" ] && return
    done
}
near() { [ "$1" -ge $(($2 - 2)) ] && [ "$1" -le $(($2 + 2)) ]; }
# The rule itself: the top row's width, or the widest row's up to a third of the screen, whichever is wider.
by_rule() {
    local want=$(( $(field linhas) < third ? $(field linhas) : third ))
    [ "$(field topo)" -gt "$want" ] && want=$(field topo)
    near "$(field largura)" "$want"
}
collapsed() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["0"]["isCollapsed"])' "$KEEP_STATE_DIR/sidebar-state.json" 2>/dev/null; }
window() { "$WORK/mousedrag" windows | awk 'NR == 1 { print $4 "x" $5 }'; }
row() { "$WORK/axtext" "$APP_NAME" 2>/dev/null | tr ',' '\n' | sed 's/^ *//' | grep -qF "$1" && echo yes || echo no; }
third=$(osascript -l JavaScript -e \
    'ObjC.import("AppKit"); Math.floor($.NSScreen.mainScreen.visibleFrame.size.width / 3)' 2>/dev/null)

say ""
say "short names"
settled
short=$(field largura)
size=$(window)
check "the sidebar stands at the width it holds" yes "$(yes_if near "$(field largura)" "$(field mínimo)")"
check "by the rule: $(said | sed 's/.*mínimo/mínimo/')" yes "$(yes_if by_rule)"
check "nothing in it is cut (short by $(field falta))" yes "$(yes_if [ "$(field falta)" -le 0 ])"
check "the 900 remembered is not taken ($short)" yes "$(yes_if [ "$short" -lt 900 ])"

say ""
say "a tab renamed long"
# Wider than the rest, short of a third of a laptop's screen; no comma: the row is read split at commas.
LONG="uma aba de nome mais comprido mesmo"
"$KEEP" aba renomear "$WS" 2 "$LONG" >/dev/null
settled
check "the sidebar widens to it ($short → $(field largura))" yes "$(yes_if [ "$(field largura)" -gt "$short" ])"
check "by the rule: $(said | sed 's/.*mínimo/mínimo/')" yes "$(yes_if by_rule)"
check "and it is whole (short by $(field falta))" yes "$(yes_if [ "$(field falta)" -le 0 ])"
check "the window keeps its size" "$size" "$(window)"

say ""
say "a tab renamed longer than a third of the screen"
"$KEEP" aba renomear "$WS" 2 "$(printf 'nome-sem-fim-%.0s' $(seq 1 15))" >/dev/null
settled
check "the widest row needs more than a third ($(field linhas) > $third)" yes "$(yes_if [ "$(field linhas)" -gt "$third" ])"
check "the sidebar stops at a third of the screen ($third)" yes "$(yes_if near "$(field largura)" "$third")"
check "and that row is cut (short by $(field falta))" yes "$(yes_if [ "$(field falta)" -gt 0 ])"
check "the window keeps its size" "$size" "$(window)"

say ""
say "the long tab closed"
"$KEEP" aba fechar "$WS" 2 >/dev/null
settled
check "the sidebar narrows back ($(field largura), was $short)" yes "$(yes_if near "$(field largura)" "$short")"
check "the window keeps its size" "$size" "$(window)"

say ""
say "a tab opened with a long name"
(cd "$WORK" && "$KEEP" new "$WS" >/dev/null 2>&1)
"$KEEP" aba renomear "$WS" 3 "$LONG" >/dev/null
settled
check "the sidebar widens again" yes "$(yes_if [ "$(field largura)" -gt "$short" ])"
check "and it is whole (short by $(field falta))" yes "$(yes_if [ "$(field falta)" -le 0 ])"

say ""
say "hidden and shown"
"$WORK/axpress" "$APP_NAME" press "Toggle Sidebar" >/dev/null 2>&1
sleep 1
waited=0
while [ "$(collapsed)" != True ] && [ "$waited" -lt 20 ]; do sleep 0.25; waited=$((waited + 1)); done
check "hidden" True "$(collapsed)"
check "the window keeps its size" "$size" "$(window)"
"$WORK/axpress" "$APP_NAME" press "Toggle Sidebar" >/dev/null 2>&1
waited=0
while [ "$(collapsed)" != False ] && [ "$waited" -lt 20 ]; do sleep 0.25; waited=$((waited + 1)); done
check "shown again" False "$(collapsed)"
settled
check "the row is there" yes "$(row "$LONG")"
check "and whole (short by $(field falta))" yes "$(yes_if [ "$(field falta)" -le 0 ])"

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
