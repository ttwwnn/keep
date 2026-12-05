#!/usr/bin/env bash
#
# Another computer in the Mac app (docs/remoto.md), in KeepDev: a named host's workspace is listed with the server's
# mark, opened from ⌘P its surface attaches there, and while the host is out of reach its tab says so.
#
#   tools/remoto-app-test.sh            (SKIP_BUILD=1 to use the KeepDev already built)
#
# The other computer is this one, through an ssh of the test's own (as in crates/keep/tests/remoto.rs): a daemon of the
# test's on a scratch socket stands for the server's. Nothing of yours is touched: KeepDev with a daemon, a state
# folder and a hosts file of its own. Keys go to KeepDev's process alone; the screen must be unlocked.
set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
WORK=$(mktemp -d /tmp/keep-rapp-XXXXXX)
HOST=teste-app-$$
REMOTO=$WORK/remoto.sock
PASSED=0
FAILED=0

say() { printf '%s\n' "$*"; }
check() {  # check <description> <command...>
    local what=$1
    shift
    if "$@"; then say "  ok    $what"; PASSED=$((PASSED + 1)); else say "  FAIL  $what"; FAILED=$((FAILED + 1)); fi
}
cleanup() {
    [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null
    [ -n "${LOCAL_PID:-}" ] && kill "$LOCAL_PID" 2>/dev/null
    [ -n "${REMOTE_PID:-}" ] && kill "$REMOTE_PID" 2>/dev/null
    pkill -f "keep host servir $HOST" 2>/dev/null
    rm -f "/tmp/keep-ssh-$(id -u)/host-$HOST.sock"
    [ -n "${KEEP_WORK:-}" ] && say "kept: $WORK" || rm -rf "$WORK"
}
trap cleanup EXIT INT TERM

if [ -z "${SKIP_BUILD:-}" ]; then
    say "building $APP_NAME, the client and the daemon (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME"; exit 1; }
fi
bundle_binaries "$APP" || { say "could not put keep in $APP_NAME"; exit 1; }
swiftc -O tools/sendkey.swift -o "$WORK/sendkey" 2>/dev/null || { say "could not build sendkey"; exit 1; }
swiftc -O tools/axtext.swift -o "$WORK/axtext" 2>/dev/null || { say "could not build axtext"; exit 1; }

# The server: a daemon of the test's, with a workspace already there.
mkdir -p "$WORK/home" "$WORK/config/keep" "$WORK/state"
SHELL=/bin/sh KEEP_SOCKET=$REMOTO ./target/release/keepd >"$WORK/remoto.log" 2>&1 &
REMOTE_PID=$!
sleep 1
KEEP_SOCKET=$REMOTO ./target/release/keep new ui-remoto >/dev/null 2>&1 || { say "no workspace there"; exit 1; }

# The ssh: what sshd does with the command line, against that daemon; none at all while `fora` exists.
cat >"$WORK/ssh" <<'EOF'
#!/bin/sh
printf '%s %s\n' "$$" "$*" >> "$KEEP_TESTE_LOG"
[ -e "$KEEP_TESTE_FORA" ] && exit 255
while [ "$1" != "--" ]; do shift; done
shift 2
KEEP_SOCKET="$KEEP_TESTE_SOCKET_REMOTO"
HOME="$KEEP_TESTE_HOME"
export KEEP_SOCKET HOME
exec /bin/sh -c "$*"
EOF
chmod 755 "$WORK/ssh"
printf '{"hosts":[{"nome":"%s","destino":"servidor-teste"}]}\n' "$HOST" >"$WORK/config/keep/hosts.json"

export KEEP_SOCKET=$WORK/local.sock KEEP_STATE_DIR=$WORK/state XDG_CONFIG_HOME=$WORK/config
export KEEP_SSH=$WORK/ssh KEEP_REMOTO_KEEP=$PWD/target/release/keep KEEP_TESTE_SOCKET_REMOTO=$REMOTO
export KEEP_TESTE_HOME=$WORK/home KEEP_TESTE_LOG=$WORK/ssh.log KEEP_TESTE_FORA=$WORK/fora
require_scratch_socket
./target/release/keepd >"$WORK/local.log" 2>&1 &
LOCAL_PID=$!
sleep 1

say "starting $APP_NAME with a named host, $HOST"
stop_app
"$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!
sleep 8
place_on_screen

ax() { "$WORK/axtext" "$APP_NAME" 2>/dev/null; }
eventually() {  # eventually <seconds> <command...>
    local until=$(($(date +%s) + $1))
    shift
    while [ "$(date +%s)" -lt "$until" ]; do "$@" && return 0; sleep 1; done
    return 1
}
attached_there() {
    KEEP_SOCKET=$REMOTO ./target/release/keep ls --json 2>/dev/null \
        | python3 -c 'import json,sys; v=json.load(sys.stdin); sys.exit(0 if any(a["workspace"]=="ui-remoto" and a["clientes"]>0 for a in v["abas"]) else 1)'
}
shows() { ax | grep -q -- "$1"; }

# Into the window through ⌘P, as a person opens any workspace.
osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" >/dev/null 2>&1
sleep 1
"$WORK/sendkey" "$APP_PID" key 35 cmd    # ⌘P
sleep 2
"$WORK/sendkey" "$APP_PID" text "ui-remoto"
sleep 2
"$WORK/sendkey" "$APP_PID" key 36        # return
check "the surface attached to the tab there" eventually 30 attached_there
check "the sidebar lists it as $HOST:ui-remoto" eventually 10 shows "$HOST:ui-remoto"
check "with the server's mark, saying which host" eventually 10 shows "em $HOST"

# The host out of reach: the tab says so, and says so no more once it is back.
touch "$WORK/fora"
check "out of reach, the tab says so" eventually 30 shows "sem conexão com $HOST"
rm -f "$WORK/fora"
not_shows() { ! shows "$1"; }
check "back, it says so no more" eventually 30 not_shows "sem conexão com $HOST"

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
