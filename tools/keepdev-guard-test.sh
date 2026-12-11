#!/usr/bin/env bash
#
# A test build (KeepDev) opened without its suite's daemon goes away at once (11/12/2026): opened by the "Reopen" after
# a crash, it came up on the person's daemon with a state of its own, opened a tab for the general in each workspace,
# closed idle ones and put the general tabs to sleep. Run straight, as Launch Services runs it: no KEEP_SOCKET.
#
#   tools/keepdev-guard-test.sh
#
# To see it fail: take the KEEP_SOCKET check out of main.swift. The default socket is put in a folder of the test's
# own (TMPDIR, HOME), so that failing it starts a daemon there, never on yours; both are killed after 5 s.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
BIN=$APP/Contents/MacOS/$APP_NAME
[ -n "${SKIP_BUILD:-}" ] || ./tools/build-dev.sh >/dev/null || { echo "could not build $APP_NAME"; exit 1; }

WORK=$(mktemp -d /tmp/keep-guard-XXXXXX)
ERR=$WORK/err
env -u KEEP_SOCKET -u XDG_RUNTIME_DIR TMPDIR="$WORK" HOME="$WORK" "$BIN" 2>"$ERR" &
PID=$!
for _ in $(seq 1 50); do kill -0 "$PID" 2>/dev/null || break; sleep 0.1; done
if kill -0 "$PID" 2>/dev/null; then
    kill "$PID"
    for s in "$WORK"/*.sock; do [ -S "$s" ] && lsof -t "$s" 2>/dev/null | xargs kill 2>/dev/null; done
    echo "FAIL  $APP_NAME without KEEP_SOCKET still running after 5 s"
    exit 1
fi
wait "$PID"
CODE=$?
if [ "$CODE" = 78 ] && grep -q "sem KEEP_SOCKET" "$ERR"; then
    echo "ok    $APP_NAME without KEEP_SOCKET leaves at once (78), saying why"
    rm -rf "$WORK"
else
    echo "FAIL  $APP_NAME without KEEP_SOCKET: exit $CODE, said: $(cat "$ERR")"
    rm -rf "$WORK"
    exit 1
fi
