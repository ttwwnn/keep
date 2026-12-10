#!/usr/bin/env bash
#
# A tab's title shows the tab's number (pedido de 09/12/2026): the one
# `keep ls`, `keep geral abas` and `keep enviar W N` know it by, between its
# AI's mark and the title, in the row of tabs and in the sidebar. Drawn only.
# The workspace's general tab goes without (pedido de 10/12/2026): it is the
# workspace, and the header says its name alone.
#
# A workspace of a daemon of the test's own, with a tab closed in the middle
# so that a number is not a place: tab 1 titled by its program with Claude
# Code's mark, tab 3 named, tab 4 the workspace's general tab, named too, and
# tab 5 with no title. Read through the accessibility tree: no keys, no mouse.
#
#   tools/tab-number-test.sh          CAPTURA=<file.png> saves the window, sidebar open
#
# To see it fail: give `Session.numberedTitle` back its `title` as it came, or
# have it number the general tab too.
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
SOCKET=/tmp/keep-number-$$.sock
WORK=$(mktemp -d /tmp/keep-number-XXXXXX)
WS=Num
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

if [ -z "${SKIP_BUILD:-}" ]; then
    say "building $APP_NAME, the client, the daemon and the tools (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
fi
swiftc -O tools/axpress.swift -o "$WORK/axpress" 2>/dev/null || { say "could not build axpress"; exit 1; }
swiftc -O tools/axtext.swift -o "$WORK/axtext" 2>/dev/null || { say "could not build axtext"; exit 1; }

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
for _ in 1 2 3 4 5; do (cd "$WORK" && "$KEEP" new "$WS" >/dev/null 2>&1); done
# The closed tab is held for a minute, out of the list: its number is not given again.
"$KEEP" aba fechar "$WS" 2 >/dev/null
"$KEEP" aba renomear "$WS" 3 Nome dado >/dev/null
"$KEEP" aba renomear "$WS" 4 Geral dada >/dev/null
"$KEEP" enviar "$WS" 1 --texto "printf '\\033]2;✳ Pesquisa\\007'; sleep 900" --tecla enter >/dev/null
listed() { "$KEEP" ls --json | python3 -c 'import json, sys; print(" | ".join("%s:%s" % (a["aba"], a["nome"]) for a in json.load(sys.stdin)["abas"] if a["aba"] in (1, 3)))'; }
"$KEEP" ls --json | python3 -c '
import json, sys
d = json.load(sys.stdin)["daemon"]
print(json.dumps({"keepd": {"pid": d["pid"], "inicio_ms": d["inicioMs"]}, "abas": [{"workspace": "'"$WS"'", "aba": 4}]}))' \
    >"$KEEP_RESTAURO_ESTADO/geral.json"

value() { "$WORK/axpress" "$APP_NAME" value "$1" 2>/dev/null; }
wait_value() {  # wait_value <label> <wanted>: what it says, once it is that or ten seconds went by
    local got waited=0
    got=$(value "$1")
    while [ "$got" != "$2" ] && [ "$waited" -lt 40 ]; do
        sleep 0.25
        waited=$((waited + 1))
        got=$(value "$1")
    done
    printf '%s' "$got"
}
launch() {  # launch <whether the sidebar is collapsed: the row then holds every tab>
    stop_app
    printf '{"0":{"folded":[],"isCollapsed":%s,"verticalTabs":false,"width":320}}' "$1" >"$KEEP_STATE_DIR/sidebar-state.json"
    "$BIN" >>"$WORK/app.log" 2>&1 &
    APP_PID=$!
    sleep 4
    place_on_screen
}

say ""
say "the sidebar"
launch false
# A row is one element, which says its parts with commas between: "1 Pesquisa, — sleep".
row() { "$WORK/axtext" "$APP_NAME" 2>/dev/null | tr ',' '\n' | sed 's/^ *//' | grep -qxF "$1" && echo yes || echo no; }
waited=0
while [ "$(row "3 Nome dado")" = no ] && [ "$waited" -lt 20 ]; do sleep 0.5; waited=$((waited + 1)); done
check "tab 1, titled by its program" yes "$(row "1 Pesquisa")"
check "tab 3, named, after the gap of the closed one" yes "$(row "3 Nome dado")"
check "the header, which is the general tab, says the workspace's name" yes "$(row "$WS")"
check "and not the general tab's number" no "$(row "4 $WS")"
if [ -n "${CAPTURA:-}" ] && swiftc -O tools/mousedrag.swift -o "$WORK/mousedrag" 2>/dev/null; then
    screencapture -x -o -l "$("$WORK/mousedrag" windows | awk 'NR == 1 { print $1 }')" "$CAPTURA" && say "  captured: $CAPTURA"
fi

say ""
say "the row of tabs"
launch true
check "tab 1: the mark, the number, the title" "✳ 1 Pesquisa" "$(wait_value "strip-title-$WS/1" "✳ 1 Pesquisa")"
check "tab 3: the number and the name" "3 Nome dado" "$(wait_value "strip-title-$WS/3" "3 Nome dado")"
check "tab 4, the general one: the name without the number" "Geral dada" "$(wait_value "strip-title-$WS/4" "Geral dada")"
check "tab 5, with no title: called by its number, once" "Tab 5" "$(wait_value "strip-title-$WS/5" "Tab 5")"

say ""
say "drawn only"
check "the names there have no number" "1:✳ Pesquisa | 3:Nome dado" "$(listed)"

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
