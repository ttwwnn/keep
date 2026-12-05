#!/usr/bin/env bash
#
# The automation of a config.lua, from outside, with nothing mocked: `keep lua
# rodar` against a daemon of its own on a scratch socket, with real zsh tabs
# (their commands say how they ended through the daemon's shell integration).
#
# The layouts made once per daemon and never over what exists, the functions
# of keep.ao called on the tabs' events and reaching the tabs through the
# methods of the control API, a function that loops stopped while the rest go
# on, one runner per file, a file saved again run again and a broken one
# keeping the last, a new daemon getting the layouts again, and the runner gone
# with the file.
#
#   tools/lua-test.sh
#
# No app and no window: seconds. Your daemon and your config.lua are never
# touched: the file is one of the script's own, given by its path.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

WORK=$(mktemp -d /tmp/keep-lua-XXXXXX)
export KEEP_SOCKET=$WORK/k.sock
require_scratch_socket
# The names the layouts give go where the app keeps them: a folder of the script's own, never the app's.
export KEEP_STATE_DIR=$WORK/app
KEEP=$PWD/target/debug/keep
CONF=$WORK/conf/config.lua
LOG=$WORK/rodar.log
PASSED=0
FAILED=0

cleanup() {
    [ -n "${RUNNER_PID:-}" ] && kill "$RUNNER_PID" 2>/dev/null
    [ -n "${OTHER_PID:-}" ] && kill "$OTHER_PID" 2>/dev/null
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
# field <json> <python expression over j>
field() { python3 -c 'import json,sys; j=json.loads(sys.argv[1]); print(eval(sys.argv[2]))' "$1" "$2" 2>/dev/null; }
# of <workspace> <tab> <field>: a field of any tab, None when it is not listed
of() { field "$("$KEEP" ls --json)" "([a for a in j['abas'] if a['workspace']=='$1' and a['aba']==$2] or [{}])[0].get('$3')"; }
# state_of <workspace> <tab>: the text of the state the tab says, None when it says none
state_of() { field "$("$KEEP" ls --json)" "(([a for a in j['abas'] if a['workspace']=='$1' and a['aba']==$2] or [{}])[0].get('estadoDaAba') or {}).get('texto')"; }
# tabs_of <workspace>: how many tabs and panes it has
tabs_of() { field "$("$KEEP" ls --json)" "len([a for a in j['abas'] if a['workspace']=='$1'])"; }
# until_eq <wanted> <command…>: the command's output once it is the wanted one, or its last after 10 s
until_eq() {
    local wanted=$1 got
    shift
    for _ in $(seq 100); do
        got=$("$@")
        [ "$got" = "$wanted" ] && break
        sleep 0.1
    done
    printf '%s\n' "$got"
}
seen() { grep -c -- "$1" "$LOG" 2>/dev/null | tr -d ' '; }
# screen_has <workspace> <tab> <whole line>: 1 once the line is on the tab's screen
screen_has() { "$KEEP" ver "$1" "$2" 2>/dev/null | grep -cx -- "$3" | tr -d ' '; }

start_daemon() {
    SHELL=/bin/zsh HOME=$WORK/home ./target/debug/keepd >/dev/null 2>&1 &
    DAEMON_PID=$!
    for _ in $(seq 50); do [ -S "$KEEP_SOCKET" ] && break; sleep 0.1; done
}
stop_daemon() {
    kill "$DAEMON_PID" 2>/dev/null; wait "$DAEMON_PID" 2>/dev/null
    for _ in $(seq 50); do [ -S "$KEEP_SOCKET" ] || break; sleep 0.1; done
    DAEMON_PID=
}
start_runner() {
    "$KEEP" lua rodar "$CONF" >>"$LOG" 2>&1 &
    RUNNER_PID=$!
}
# A file of the user's alone, as `keep lua` takes no other: written whole, and with another size, so it is seen anew.
write_conf() { printf '%s\n' "$1" >"$CONF.novo" && chmod 600 "$CONF.novo" && mv "$CONF.novo" "$CONF"; }

if [ ! -x /bin/zsh ]; then
    say "sem /bin/zsh: os fins de comando não são anunciados; pulado"
    exit 0
fi

say "building keep and keepd"
cargo build -q -p keep -p keepd || { say "could not build"; exit 1; }

mkdir -p "$WORK/home" "$WORK/conf" "$WORK/pasta"
chmod 700 "$WORK/conf"
printf "PS1='z%%%% '\n" >"$WORK/home/.zshrc"
PASTA=$(cd "$WORK/pasta" && pwd -P)

FIRST="keep.layout('api', {
  pasta = '$PASTA',
  abas = {
    { nome = 'servidor', rodar = 'echo servidor-\$((40+2))' },
    { nome = 'testes', rodar = 'echo testes-\$((1+1))', dividir = { direita = { rodar = 'echo lado-\$((2+2))' } } },
  },
})

keep.ao('comando_terminou', function(ev)
  if ev.codigo ~= 0 then
    keep.estado{ workspace = ev.workspace, aba = ev.aba, texto = 'falhou com ' .. ev.codigo, nivel = 'parado' }
  end
end)

keep.ao('aba_nova', function(ev)
  if ev.workspace == 'outro' then
    local r = keep.rodar{ workspace = ev.workspace, aba = ev.aba, comando = 'echo bem-vinda-' .. ev.aba }
    assert(r.ok)
  end
end)

keep.ao('aba_nova', function(ev)
  if ev.workspace == 'laco' then while true do end end
end)"
write_conf "$FIRST"

say "conferir"
out=$("$KEEP" lua conferir "$CONF" --json); status=$?
check "the file is right" "True|0" "$(field "$out" "j['ok']")|$status"
check "what it made known" "[('api', 2)] [('aba_nova', 2), ('comando_terminou', 1)]" "$(field "$out" "[(l['workspace'], l['abas']) for l in j['layouts']]") $(field "$out" "sorted(j['eventos'].items())")"
check "and nothing made for it" "0" "$(ls "$WORK" | grep -c '^k.sock$')"

say "no daemon"
start_runner
sleep 1.5
check "the runner waits for one, said once" "1|alive" "$(seen 'o Keep não está rodando')|$(kill -0 "$RUNNER_PID" 2>/dev/null && echo alive)"

say "layouts"
start_daemon
check "the workspace is made: two tabs and a pane" "3" "$(until_eq 3 tabs_of api)"
check "in the folder given" "$PASTA" "$(until_eq "$PASTA" of api 1 pasta)"
check "with the names given" "servidor|testes" "$(until_eq servidor of api 1 nome)|$(until_eq testes of api 2 nome)"
check "the pane is of the second tab" "2" "$(of api 3 painelDe)"
check "each command run where it was put" "1|1|1" "$(until_eq 1 screen_has api 1 servidor-42)|$(until_eq 1 screen_has api 2 testes-2)|$(until_eq 1 screen_has api 3 lado-4)"
check "said nothing wrong" "0" "$(grep -c 'keep.layout' "$LOG" | tr -d ' ')"

say "events"
"$KEEP" rodar api 1 -- '(exit 3)' >/dev/null
check "comando_terminou: the function marks the tab, by the API" "falhou com 3" "$(until_eq 'falhou com 3' state_of api 1)"
check "a command that did not fail is left alone" "None" "$(state_of api 2)"
"$KEEP" aba nova outro >/dev/null
check "aba_nova: the function runs a command in it" "1" "$(until_eq 1 screen_has outro 1 bem-vinda-1)"
"$KEEP" aba nova laco >/dev/null
check "a function that loops is stopped, and said" "1" "$(until_eq 1 seen 'instruções')"
check "the runner lives on" "alive" "$(kill -0 "$RUNNER_PID" 2>/dev/null && echo alive)"
"$KEEP" aba nova outro >/dev/null
check "and so do the other functions" "1" "$(until_eq 1 screen_has outro 2 bem-vinda-2)"

say "one runner per file"
"$KEEP" lua rodar "$CONF" >"$WORK/outro.log" 2>&1 &
OTHER_PID=$!
sleep 1.5
check "a second one waits for the first" "alive|1" "$(kill -0 "$OTHER_PID" 2>/dev/null && echo alive)|$(grep -c 'outro já roda' "$WORK/outro.log" | tr -d ' ')"
kill "$OTHER_PID" 2>/dev/null; wait "$OTHER_PID" 2>/dev/null; OTHER_PID=

say "a layout is made once"
kill "$RUNNER_PID" 2>/dev/null; wait "$RUNNER_PID" 2>/dev/null
for t in 3 2 1; do "$KEEP" aba fechar api "$t" >/dev/null 2>&1; done
check "the workspace closed" "0" "$(until_eq 0 tabs_of api)"
start_runner
sleep 2.5
check "a runner started again does not make it over" "0" "$(tabs_of api)"

say "the file saved again"
SECOND="$FIRST
keep.ao('comando_terminou', function(ev)
  keep.estado{ workspace = ev.workspace, aba = ev.aba, texto = 'de novo ' .. ev.codigo, nivel = 'parado' }
end)"
write_conf "$SECOND"
sleep 1.5
"$KEEP" rodar outro 1 -- true >/dev/null
check "is run again: its new function is called" "de novo 0" "$(until_eq 'de novo 0' state_of outro 1)"
check "and its layouts are not made again" "0" "$(tabs_of api)"
write_conf "keep.ao('comando_terminou', function(ev)"
check "a broken one is said" "1" "$(until_eq 1 seen 'near <eof>')"
"$KEEP" rodar outro 2 -- '(exit 5)' >/dev/null
check "and the last one stands" "de novo 5" "$(until_eq 'de novo 5' state_of outro 2)"

say "a new daemon"
write_conf "$FIRST"
sleep 1.5
stop_daemon
start_daemon
check "gets the layouts again" "3" "$(until_eq 3 tabs_of api)"

say "the file gone"
rm -f "$CONF"
for _ in $(seq 50); do kill -0 "$RUNNER_PID" 2>/dev/null || break; sleep 0.1; done
wait "$RUNNER_PID" 2>/dev/null; status=$?
check "the runner ends, with 0, and says why" "0|1" "$status|$(seen 'saiu do lugar')"
RUNNER_PID=

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
