#!/usr/bin/env bash
#
# The control commands, from outside, as a script or an AI in another tab
# drives them: `keep ls --json`, `keep ver`, `keep enviar`, `keep esperar`,
# `keep estado`, and the exit codes they share (0 done, 1 failed or out of
# time, 2 bad flag, 3 no such target, 4 no daemon).
#
# `keep estado` is run where it is meant to be, inside a tab: once with the
# socket in reach (it finds its tab by its process ancestry), once without —
# as an AI held to a folder is, `keep ia confinar` — where the state goes
# through the tab's terminal as a mark the daemon reads (OSC 7501), the last
# time with no controlling terminal of its own, as the shell an AI runs has.
#
#   tools/controle-test.sh
#
# Nothing is mocked: a daemon of its own on a scratch socket, real shells
# (/bin/sh; then /bin/zsh, whose commands say how they ended through the
# daemon's shell integration). No app and no window: seconds. Your daemon is
# never touched.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

WORK=$(mktemp -d /tmp/keep-controle-XXXXXX)
export KEEP_SOCKET=$WORK/k.sock
require_scratch_socket
KEEP=$PWD/target/debug/keep
PASSED=0
FAILED=0

cleanup() {
    [ -n "${DAEMON_PID:-}" ] && kill "$DAEMON_PID" 2>/dev/null
    rm -rf "$WORK"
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
code() { "$@" >/dev/null 2>&1; echo $?; }
# field <json> <python expression over j>
field() { python3 -c 'import json,sys; j=json.loads(sys.argv[1]); print(eval(sys.argv[2]))' "$1" "$2" 2>/dev/null; }
tab_field() { field "$("$KEEP" ls --json)" "[a for a in j['abas'] if a['workspace']=='w' and a['aba']==1][0]$1"; }

say "building keep and keepd"
cargo build -q -p keep -p keepd || { say "could not build"; exit 1; }

check "no daemon: 4" 4 "$(code "$KEEP" ls --json)"
check "no daemon, in JSON" "sem-keepd" "$(field "$("$KEEP" ver w 1 --json)" "j['erro']")"

SHELL=/bin/sh PS1='$ ' ./target/debug/keepd >/dev/null 2>&1 &
DAEMON_PID=$!
for _ in $(seq 50); do [ -S "$KEEP_SOCKET" ] && break; sleep 0.1; done
"$KEEP" new w >/dev/null
sleep 0.5

say "ls --json"
check "the tab is listed, at its prompt" "idle" "$(tab_field "['estado']")"
check "with its size" "80x24" "$(tab_field "['tamanho']['colunas']")x$(tab_field "['tamanho']['linhas']")"
check "and no state of its own" "None" "$(tab_field "['estadoDaAba']")"

say "enviar, ver, esperar"
"$KEEP" enviar w 1 --texto 'echo ola$((1+2))'
sleep 0.4
check "typed, Enter not pressed" "1" "$("$KEEP" ver w 1 | grep -c 'ola\$((1+2))')"
check "so nothing ran" "0" "$("$KEEP" ver w 1 | grep -cx 'ola3')"
"$KEEP" enviar w 1 --tecla enter
check "esperar --ate finds the text" 0 "$(code "$KEEP" esperar w 1 --ate ola3 --tempo 10)"
check "ver --linhas: the last lines" "ola3" "$("$KEEP" ver w 1 --linhas 2 | head -1)"
check "ver --json" "True" "$(field "$("$KEEP" ver w 1 --json)" "'ola3' in j['texto']")"
check "ver --vt keeps the escapes" "True" "$(field "$("$KEEP" ver w 1 --vt --json)" "'\x1b[' in j['texto']")"
"$KEEP" enviar w 1 --texto 'sleep 2' --tecla enter
started=$(date +%s)
check "esperar: the command ends" 0 "$(code "$KEEP" esperar w 1 --tempo 10)"
check "and it was waited for" "True" "$(python3 -c "print($(date +%s) - $started >= 1)")"
"$KEEP" enviar w 1 --texto "sleep 1; printf '\\033]133;D;5\\007'" --tecla enter
out=$("$KEEP" esperar w 1 --tempo 10 --json); status=$?
check "the code the shell announced" "5" "$(field "$out" "j['codigo']")"
check "a failed command ends esperar with 1" 1 "$status"
check "ls --json says it too" "5" "$(tab_field "['codigoDeSaida']")"

say "exit codes"
check "no such tab: 3" 3 "$(code "$KEEP" ver w 9)"
check "no such workspace: 3" 3 "$(code "$KEEP" enviar nada 1 --tecla enter)"
check "no target at all: 2" 2 "$(code "$KEEP" ver w)"
check "an unknown flag: 2" 2 "$(code "$KEEP" ver w 1 --nada)"
check "an unknown key: 2" 2 "$(code "$KEEP" enviar w 1 --tecla hiper)"
check "a line break in --texto: 2" 2 "$(code "$KEEP" enviar w 1 --texto "$(printf 'a\nb')")"
check "out of time: 1" 1 "$(code "$KEEP" esperar w 1 --ate nunca-aparece --tempo 0.5)"
"$KEEP" enviar w 1 --texto "printf '\\033]2;meu-titulo\\007'" --tecla enter
sleep 0.5
check "by name (the title)" 0 "$(code "$KEEP" ver w meu-titulo)"
check "a name nobody has: 3" 3 "$(code "$KEEP" ver w outro-titulo)"

say "estado, inside the tab"
"$KEEP" enviar w 1 --texto "$KEEP estado deploy em produção --nivel concluido" --tecla enter
sleep 1
check "over the socket" "concluido|deploy em produção" "$(tab_field "['estadoDaAba']['nivel']")|$(tab_field "['estadoDaAba']['texto']")"
check "and in the plain list" "1" "$("$KEEP" ls | grep -c '· deploy em produção (concluido)')"
"$KEEP" enviar w 1 --texto "KEEP_SOCKET=$WORK/negado.sock $KEEP estado pelo terminal --nivel concluido" --tecla enter
sleep 1
check "with the socket out of reach: through the terminal" "pelo terminal" "$(tab_field "['estadoDaAba']['texto']")"
"$KEEP" enviar w 1 --texto "KEEP_SOCKET=$WORK/negado.sock python3 -c 'import os,sys; pid=os.fork(); (os.setsid(), os.execv(sys.argv[1], sys.argv[1:])) if pid == 0 else os.waitpid(pid, 0)' $KEEP estado sem tty --nivel concluido" --tecla enter
sleep 1.5
check "and with no terminal of its own: its ancestor's" "sem tty" "$(tab_field "['estadoDaAba']['texto']")"
"$KEEP" enviar w 1 --texto "$KEEP estado --limpar" --tecla enter
sleep 1
check "estado --limpar" "None" "$(tab_field "['estadoDaAba']")"
"$KEEP" enviar w 1 --texto "$KEEP estado testes; sleep 3" --tecla enter
sleep 1
check "trabalhando while the command runs" "trabalhando" "$(tab_field "['estadoDaAba']['nivel']")"
"$KEEP" esperar w 1 --tempo 10 >/dev/null
tab_field "['estado']" >/dev/null; sleep 2.2
check "and gone once the prompt is back" "None" "$(tab_field "['estadoDaAba']")"
check "outside a tab: 3" 3 "$(code env -u KEEP_WORKSPACE "$KEEP" estado nada)"
check "a level nobody knows: 2" 2 "$(code "$KEEP" estado x --nivel talvez)"

# The zsh of a tab says how each command ended by itself (the daemon's shell integration, crates/keepd/src/zsh.rs):
# a daemon of zsh tabs, on a home of the script's own.
if [ -x /bin/zsh ]; then
    say "esperar, in a zsh tab: the code with no help from the command"
    kill "$DAEMON_PID" 2>/dev/null; wait "$DAEMON_PID" 2>/dev/null
    for _ in $(seq 50); do [ -S "$KEEP_SOCKET" ] || break; sleep 0.1; done
    mkdir -p "$WORK/home"
    printf "PS1='z%%%% '\n" >"$WORK/home/.zshrc"
    SHELL=/bin/zsh HOME=$WORK/home ./target/debug/keepd >/dev/null 2>&1 &
    DAEMON_PID=$!
    for _ in $(seq 50); do [ -S "$KEEP_SOCKET" ] && break; sleep 0.1; done
    "$KEEP" new z >/dev/null
    "$KEEP" esperar z 1 --ate 'z%' --tempo 10 >/dev/null
    "$KEEP" enviar z 1 --texto 'sleep 1; (exit 4)' --tecla enter
    out=$("$KEEP" esperar z 1 --tempo 10 --json); status=$?
    check "the code of a command that failed" "4" "$(field "$out" "j['codigo']")"
    check "and esperar ends with 1" 1 "$status"
    "$KEEP" enviar z 1 --texto 'sleep 1; true' --tecla enter
    out=$("$KEEP" esperar z 1 --tempo 10 --json); status=$?
    check "the code of one that did not" "0|0" "$(field "$out" "j['codigo']")|$status"
fi

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
