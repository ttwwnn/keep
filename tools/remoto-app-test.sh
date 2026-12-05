#!/usr/bin/env bash
#
# Another computer in the Mac app (docs/remoto.md), in KeepDev: a named host's workspace is listed with the server's
# mark, opened from ⌘P its surface attaches there, and while the host is out of reach its tab says so. A host whose
# server takes only a password brings up the passwords sheet by itself, saying so, with the host's name in the field;
# the password typed there is kept, linked to the host, and given to its ssh (askpass), and its workspaces are listed.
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
    pkill -f "keep host servir (teste|senha)-app-$$" 2>/dev/null
    rm -f "/tmp/keep-ssh-$(id -u)/host-$HOST.sock" "/tmp/keep-ssh-$(id -u)/host-senha-app-$$.sock"
    # Where the keep counts the tries of a password at the server.
    rm -f "/tmp/keep-ssh-$(id -u)/senha-servidor-senha"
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
swiftc -O tools/axpress.swift -o "$WORK/axpress" 2>/dev/null || { say "could not build axpress"; exit 1; }

# The server: a daemon of the test's, with a workspace already there.
mkdir -p "$WORK/home" "$WORK/config/keep" "$WORK/state"
SHELL=/bin/sh KEEP_SOCKET=$REMOTO ./target/release/keepd >"$WORK/remoto.log" 2>&1 &
REMOTE_PID=$!
sleep 1
KEEP_SOCKET=$REMOTO ./target/release/keep new ui-remoto >/dev/null 2>&1 || { say "no workspace there"; exit 1; }

# The ssh: what sshd does with the command line, against that daemon; none at all while `fora` exists. The server
# `servidor-senha` takes only a password: it is asked of SSH_ASKPASS, as ssh asks it, and checked against the file
# `senha-certa`; `-G` gives the user and host ssh names in its question.
cat >"$WORK/ssh" <<'EOF'
#!/bin/sh
if [ "$1" = -G ]; then printf 'user teste\nhostname %s\nport 22\n' "$3"; exit 0; fi
printf '%s %s\n' "$$" "$*" >> "$KEEP_TESTE_LOG"
[ -e "$KEEP_TESTE_FORA" ] && exit 255
while [ "$1" != "--" ]; do shift; done
destino=$2
shift 2
if [ "$destino" = servidor-senha ]; then
    dada=
    if [ "$SSH_ASKPASS_REQUIRE" = force ] && [ -n "$SSH_ASKPASS" ]; then
        dada=$("$SSH_ASKPASS" "teste@servidor-senha's password: ") || echo "askpass recusou" >> "$KEEP_TESTE_LOG"
    fi
    if [ -z "$dada" ] || [ "$dada" != "$(cat "$KEEP_TESTE_SENHA_CERTA")" ]; then
        [ -n "$dada" ] && echo "askpass deu outra" >> "$KEEP_TESTE_LOG"
        echo "teste@servidor-senha: Permission denied (publickey,password)." >&2
        exit 255
    fi
    echo "askpass deu a senha" >> "$KEEP_TESTE_LOG"
    unset SSH_ASKPASS SSH_ASKPASS_REQUIRE KEEP_ASKPASS KEEP_ASKPASS_DESTINO
fi
KEEP_SOCKET="$KEEP_TESTE_SOCKET_REMOTO"
HOME="$KEEP_TESTE_HOME"
export KEEP_SOCKET HOME
exec /bin/sh -c "$*"
EOF
chmod 755 "$WORK/ssh"
# The Keychain the core keeps the passwords in: a folder of the test's (`security` as the core runs it).
cat >"$WORK/security" <<'EOF'
#!/bin/sh
OP="$1"; S=; X=
if [ "$OP" = -i ]; then
    IFS= read -r L; OP=${L%% *}
    S=$(printf %s "$L" | sed -n 's/.* -s "\([^"]*\)".*/\1/p'); X=$(printf %s "$L" | sed -n 's/.* -X "\([0-9a-fA-F]*\)".*/\1/p')
else
    while [ $# -gt 0 ]; do case "$1" in -s) shift; S="$1";; -X) shift; X="$1";; esac; shift; done
fi
F="$KEEP_IA_TESTE_CHAVEIRO/$S"
[ "$OP" = add-generic-password ] && { printf %s "$X" | xxd -r -p >"$F"; exit 0; }
[ -f "$F" ] || exit 44
[ "$OP" = delete-generic-password ] && { rm -f "$F"; exit 0; }
cat "$F"
EOF
chmod 755 "$WORK/security"
SENHA=senha-do-teste-$$-nao-e-de-ninguem
printf '%s' "$SENHA" >"$WORK/senha-certa"
mkdir -p "$WORK/ia/.claude/contas" "$WORK/chaveiro"
rm -f "/tmp/keep-ssh-$(id -u)/senha-servidor-senha"
printf '{"hosts":[{"nome":"%s","destino":"servidor-teste"}]}\n' "$HOST" >"$WORK/config/keep/hosts.json"

export KEEP_SOCKET=$WORK/local.sock KEEP_STATE_DIR=$WORK/state XDG_CONFIG_HOME=$WORK/config
export KEEP_SSH=$WORK/ssh KEEP_REMOTO_KEEP=$PWD/target/release/keep KEEP_TESTE_SOCKET_REMOTO=$REMOTO
export KEEP_TESTE_HOME=$WORK/home KEEP_TESTE_LOG=$WORK/ssh.log KEEP_TESTE_FORA=$WORK/fora
export KEEP_TESTE_SENHA_CERTA=$WORK/senha-certa
# The AI's home and Keychain, made up: the passwords sheet keeps the one typed there, and nowhere of yours. The sheet
# asks the core (`keep ia senha`), which tools/scratch.sh leaves out of every test: here it is the app's own `keep`,
# against that home and that Keychain.
export KEEP_AI_USAGE_HOME=$WORK/ia KEEP_IA_SECURITY=$WORK/security KEEP_IA_TESTE_CHAVEIRO=$WORK/chaveiro
export KEEP_IA_GERENTE_EXTERNO=0 KEEP_IA_BIN=$APP/Contents/Resources/keep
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

# The app brought to the front before every key: posted to an app behind others, a key of text goes nowhere (with
# somebody using the Mac, another window may come up in the middle of the script).
front() {
    osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" \
        >/dev/null 2>&1
    sleep 0.5
}
key() { front; "$WORK/sendkey" "$APP_PID" key "$@"; }
text() { front; "$WORK/sendkey" "$APP_PID" text "$1"; }

# Into the window through ⌘P, as a person opens any workspace.
key 35 cmd    # ⌘P
sleep 2
text "ui-remoto"
sleep 2
key 36        # return
check "the surface attached to the tab there" eventually 30 attached_there
check "the sidebar lists it as $HOST:ui-remoto" eventually 10 shows "$HOST:ui-remoto"
check "with the server's mark, saying which host" eventually 10 shows "em $HOST"

# The host out of reach: the tab says so, and says so no more once it is back.
touch "$WORK/fora"
check "out of reach, the tab says so" eventually 30 shows "sem conexão com $HOST"
rm -f "$WORK/fora"
not_shows() { ! shows "$1"; }
check "back, it says so no more" eventually 30 not_shows "sem conexão com $HOST"

# A host whose server takes only a password, named now: the app finds out why it does not answer and asks for it.
HOST2=senha-app-$$
printf '{"hosts":[{"nome":"%s","destino":"servidor-teste"},{"nome":"%s","destino":"servidor-senha"}]}\n' \
    "$HOST" "$HOST2" >"$WORK/config/keep/hosts.json"
check "the passwords sheet comes up by itself, saying why" eventually 40 shows "$HOST2 só entra com senha"
named() { [ "$("$WORK/axpress" "$APP_NAME" value "De que é esta senha" 2>/dev/null)" = "$HOST2" ]; }
check "with the host's name in the field" named
# Typed only into the sheet: without it the keys would go to the tab, and the password with them. Guardar is pressed by
# accessibility: a Return posted to an app behind others never presses the default button.
if shows "$HOST2 só entra com senha"; then
    text "$SENHA"
    sleep 1
    "$WORK/axpress" "$APP_NAME" button "Guardar" >/dev/null 2>&1
fi
linked() {
    python3 -c 'import json,sys; v=json.load(open(sys.argv[1])); sys.exit(0 if any(h["nome"]==sys.argv[2] and h.get("senha")==sys.argv[2] for h in v["hosts"]) else 1)' \
        "$WORK/config/keep/hosts.json" "$HOST2"
}
check "kept under the host's name, and linked to it" eventually 20 linked
given() { grep -q "askpass deu a senha" "$WORK/ssh.log"; }
check "its ssh gets it from the keep (askpass)" eventually 30 given
key 35 cmd    # ⌘P
sleep 2
text "$HOST2:"
check "its workspaces are listed" eventually 20 shows "$HOST2:ui-remoto"
key 53        # escape
nowhere() { ! grep -rqF "$SENHA" "$WORK/ssh.log" "$WORK/app.log" "$WORK/config" "$WORK/ia" 2>/dev/null; }
check "the password on no command line, log or file but the Keychain" nowhere

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
