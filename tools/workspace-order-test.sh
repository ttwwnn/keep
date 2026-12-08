#!/usr/bin/env bash
#
# The order of the workspaces in the Mac app's sidebar is one, wherever it is
# moved from: it is the order the memory's queue opens by (keep-restauro,
# fila.rs), and the phone moves it, not a copy of its own.
#
#   - moved from outside, as the phone moves it (`keep workspace mover`, which
#     writes windows.json under the state's lock), the sidebar shows it within
#     seconds, and the app does not write its own order back over it;
#   - moved in the sidebar (its menu's Move Up), windows.json has it a moment
#     later, and `keep ls --json` lists it so: what the phone reads.
#
#   tools/workspace-order-test.sh
#
# Nothing is mocked: a daemon of its own on a scratch socket, KeepDev, real
# shells. No mouse and no keys: the sidebar is read and its menu chosen through
# the accessibility tree (tools/axtext.swift, tools/axpress.swift). About a
# minute once built.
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
SOCKET=/tmp/keep-order-$$.sock
WORK=$(mktemp -d /tmp/keep-order-XXXXXX)
AXTEXT=$WORK/axtext
AXPRESS=$WORK/axpress
KEEP=./target/release/keep
NAMES="ordem-alfa ordem-beta ordem-gama"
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

say "building $APP_NAME, the client, the daemon and the tools (yours is left alone)"
./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
swiftc -O tools/axtext.swift -o "$AXTEXT" 2>/dev/null || { say "could not build axtext"; exit 1; }
swiftc -O tools/axpress.swift -o "$AXPRESS" 2>/dev/null || { say "could not build axpress"; exit 1; }

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
mkdir -p "$KEEP_STATE_DIR"
require_scratch_socket
rm -f "$SOCKET"

./target/release/keepd >"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
for _ in $(seq 40); do [ -S "$SOCKET" ] && break; sleep 0.25; done
for name in $NAMES; do "$KEEP" new "$name" >/dev/null 2>&1 || { say "could not make $name"; exit 1; }; done
cat >"$KEEP_STATE_DIR/windows.json" <<'JSON'
{"0":{"x":40,"y":160,"width":1100,"height":700,"workspaces":["ordem-alfa","ordem-beta","ordem-gama"],"tab":{"workspace":"ordem-alfa","root":1}}}
JSON

# Ours, of the three, top to bottom: a header line is the name alone or the name and its dot.
sidebar() {
    "$AXTEXT" "$APP_NAME" 2>/dev/null | awk -v names="$NAMES" '
        BEGIN { n = split(names, list, " "); for (i = 1; i <= n; i++) known[list[i]] = 1 }
        { head = $0; sub(/, .*/, "", head); if (head in known && !(head in seen)) { seen[head] = 1; out = out (out ? " " : "") head } }
        END { print out }'
}
# The same three, as windows.json has them and as `keep ls --json` lists them (with whether it is the app's order).
in_file() {
    python3 -c 'import json,sys; print(" ".join(w for w in json.load(open(sys.argv[1]))["0"]["workspaces"] if w in sys.argv[2].split()))' \
        "$KEEP_STATE_DIR/windows.json" "$NAMES" 2>/dev/null
}
in_ls() {
    "$KEEP" ls --json | python3 -c 'import json,sys; j=json.load(sys.stdin); print(" ".join(w["workspace"] for w in j["workspaces"] if w["workspace"] in sys.argv[1].split()), j["ordemDoApp"])' "$NAMES" 2>/dev/null
}
# until_eq <wanted> <seconds> <command…>: its output once it is the wanted one, or its last.
until_eq() {
    local wanted=$1 seconds=$2 got
    shift 2
    for _ in $(seq $((seconds * 4))); do
        got=$("$@")
        [ "$got" = "$wanted" ] && break
        sleep 0.25
    done
    printf '%s\n' "$got"
}

stop_app
KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!
check "the sidebar as windows.json had it" "ordem-alfa ordem-beta ordem-gama" "$(until_eq "ordem-alfa ordem-beta ordem-gama" 40 sidebar)"
place_on_screen

say ""
say "moved from outside, as the phone moves it"
"$KEEP" workspace mover ordem-gama --antes ordem-alfa >/dev/null
check "the sidebar shows it" "ordem-gama ordem-alfa ordem-beta" "$(until_eq "ordem-gama ordem-alfa ordem-beta" 10 sidebar)"
# The app writes its arrangement a second after it changes: it must be this one, not the one it had.
sleep 3
check "and the app wrote nothing of its own over it" "ordem-gama ordem-alfa ordem-beta" "$(in_file)"
check "keep ls lists it so, as the app's" "ordem-gama ordem-alfa ordem-beta True" "$(in_ls)"

say ""
say "moved in the sidebar: what the phone reads"
"$AXPRESS" "$APP_NAME" open ordem-beta >/dev/null 2>&1
"$AXPRESS" "$APP_NAME" pick "Move Up" >/dev/null 2>&1 || "$AXPRESS" "$APP_NAME" cancel >/dev/null 2>&1
check "Move Up moves it in the sidebar" "ordem-gama ordem-beta ordem-alfa" "$(until_eq "ordem-gama ordem-beta ordem-alfa" 10 sidebar)"
check "windows.json has it a moment later" "ordem-gama ordem-beta ordem-alfa" "$(until_eq "ordem-gama ordem-beta ordem-alfa" 10 in_file)"
check "and keep ls lists it so" "ordem-gama ordem-beta ordem-alfa True" "$(in_ls)"

say ""
say "both, one after the other"
"$KEEP" workspace mover ordem-gama >/dev/null
check "moved last from outside: the sidebar" "ordem-beta ordem-alfa ordem-gama" "$(until_eq "ordem-beta ordem-alfa ordem-gama" 10 sidebar)"
"$AXPRESS" "$APP_NAME" open ordem-gama >/dev/null 2>&1
"$AXPRESS" "$APP_NAME" pick "Move Up" >/dev/null 2>&1 || "$AXPRESS" "$APP_NAME" cancel >/dev/null 2>&1
check "then up in the sidebar: windows.json" "ordem-beta ordem-gama ordem-alfa" "$(until_eq "ordem-beta ordem-gama ordem-alfa" 10 in_file)"
check "and keep ls" "ordem-beta ordem-gama ordem-alfa True" "$(in_ls)"

stop_app
say ""
say "passed $PASSED, failed $FAILED"
[ "$FAILED" -eq 0 ]
