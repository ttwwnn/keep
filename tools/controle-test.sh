#!/usr/bin/env bash
#
# The control commands, from outside, as a script or an AI in another tab
# drives them: `keep ls --json`, `keep ver`, `keep enviar`, `keep esperar`,
# `keep estado`, `keep quem`, `keep rodar`, `keep dividir`, `keep aba
# nova|renomear|mover|fechar` and `keep api listar|descrever|chamar|llms`, and
# the exit codes they share (0 done, 1 failed or out of time, 2 bad input, 3 no
# such target, 4 no daemon).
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
# The names given to tabs (`keep aba nova --nome`, `keep aba renomear`) go where the app keeps them: here, a folder
# of the script's own, never the app's.
export KEEP_STATE_DIR=$WORK/app
# A Codex conversation is looked up in Codex's home: here, the script's own, never yours.
export CODEX_HOME=$WORK/codex
VERSION=$(python3 -c 'import json; print(json.load(open("apps/windows/package.json"))["version"])')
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
# of <workspace> <tab> <field>: a field of any tab, None when it is not listed
of() { field "$("$KEEP" ls --json)" "([a for a in j['abas'] if a['workspace']=='$1' and a['aba']==$2] or [{}])[0].get('$3')"; }
# until_eq <wanted> <command…>: the command's output once it is the wanted one, or its last after 5 s
until_eq() {
    local wanted=$1 got
    shift
    for _ in $(seq 50); do
        got=$("$@")
        [ "$got" = "$wanted" ] && break
        sleep 0.1
    done
    printf '%s\n' "$got"
}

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
check "and how many ends the shell said" "1" "$(tab_field "['saidas']")"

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
"$KEEP" enviar w 1 --texto "KEEP_SOCKET=$WORK/negado.sock $KEEP estado de-outra --workspace w --aba 1 --nivel concluido" --tecla enter
sleep 1
check "another tab's, named, never through this terminal" "pelo terminal" "$(tab_field "['estadoDaAba']['texto']")"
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
out=$(env -u KEEP_WORKSPACE "$KEEP" estado falhou --nivel parado --workspace w --aba 1 --json); status=$?
check "another tab's, named, from outside: over the socket" "keepd|0" "$(field "$out" "j['via']")|$status"
check "marked on that tab" "parado|falhou" "$(tab_field "['estadoDaAba']['nivel']")|$(tab_field "['estadoDaAba']['texto']")"
check "a workspace without the tab: 2" 2 "$(code env -u KEEP_WORKSPACE "$KEEP" estado x --workspace w)"
check "a tab nobody has: 3" 3 "$(code env -u KEEP_WORKSPACE "$KEEP" estado x --workspace w --aba 9)"
env -u KEEP_WORKSPACE "$KEEP" estado --limpar --workspace w --aba 1
check "and cleared the same way" "None" "$(tab_field "['estadoDaAba']")"

say "quem"
out=$(env -u KEEP_WORKSPACE "$KEEP" quem --json)
check "this keep's version: the app's" "$VERSION" "$(field "$out" "j['versao']")"
check "the daemon's pid and version" "$DAEMON_PID $VERSION" "$(field "$out" "f\"{j['daemon']['pid']} {j['daemon']['versao']}\"")"
check "the socket, the user, the uid" "$KEEP_SOCKET $(id -un) $(id -u)" "$(field "$out" "f\"{j['socket']} {j['usuario']} {j['uid']}\"")"
check "outside a tab: nowhere" "None" "$(field "$out" "j['aqui']")"
"$KEEP" enviar w 1 --texto "$KEEP quem --json > $WORK/quem.json" --tecla enter
for _ in $(seq 50); do [ -s "$WORK/quem.json" ] && break; sleep 0.1; done
check "inside a tab: which" "w 1" "$(field "$(cat "$WORK/quem.json")" "f\"{j['aqui']['workspace']} {j['aqui']['aba']}\"")"
check "in plain text" "1" "$("$KEEP" quem | grep -c "keepd: pid $DAEMON_PID, versão $VERSION")"

say "rodar"
out=$("$KEEP" rodar w 1 --esperar --tempo 10 --json -- echo 'rodou-$((2+3))'); status=$?
check "typed at the prompt and run in the tab" "1" "$("$KEEP" ver w 1 | grep -cx 'rodou-5')"
check "a shell that announces no code (sh): null, and 0" "None|0" "$(field "$out" "j['codigo']")|$status"
"$KEEP" rodar w 1 -- sleep 3
sleep 0.6
out=$("$KEEP" rodar w 1 --json -- echo nunca); status=$?
check "a tab running something is refused" "ocupada|1" "$(field "$out" "j['erro']")|$status"
"$KEEP" esperar w 1 --tempo 10 >/dev/null
check "so it was never typed" "0" "$("$KEEP" ver w 1 | grep -c 'echo nunca')"
check "a line break in the command: 2" 2 "$(code "$KEEP" rodar w 1 -- "$(printf 'a\nb')")"
check "no command: 2" 2 "$(code "$KEEP" rodar w 1)"

say "dividir"
"$KEEP" new d >/dev/null
sleep 0.5
out=$("$KEEP" dividir d 1 --abaixo --json); status=$?
P=$(field "$out" "j['aba']")
check "a new pane below the tab" "0|1|abaixo" "$status|$(field "$out" "j['painelDe']")|$(field "$out" "j['direcao']")"
check "listed as a pane of it" "1" "$(of d "$P" painelDe)"
check "on the side it went, for the apps to draw" "abaixo|None" "$(of d "$P" direcao)|$(of d 1 direcao)"
check "in the folder of the one split" "$(of d 1 pasta)" "$(until_eq "$(of d 1 pasta)" of d "$P" pasta)"
P2=$("$KEEP" dividir d "$P")
check "the plain form prints the new pane's number" "$P" "$(of d "$P2" painelDe)"
check "a pane nobody has: 3" 3 "$(code "$KEEP" dividir d 99)"
check "a side nobody knows: 2" 2 "$(code "$KEEP" dividir d 1 --acima)"

say "aba nova, renomear, mover, fechar"
out=$("$KEEP" aba nova d --pasta "$WORK" --nome extra --json)
N=$(field "$out" "j['aba']")
check "a new tab, in the folder given" "$(cd "$WORK" && pwd -P)" "$(until_eq "$(cd "$WORK" && pwd -P)" of d "$N" pasta)"
check "with the name given" "extra" "$(of d "$N" nome)"
check "which finds it" 0 "$(code "$KEEP" ver d extra)"
check "a folder that is not one: 2, and no tab" "2|None" "$(code "$KEEP" aba nova d --pasta "$WORK/nada")|$(of d $((N + 1)) aba)"
"$KEEP" aba renomear d "$N" outro nome
check "renamed" "outro nome" "$(of d "$N" nome)"
"$KEEP" aba renomear d "$N" ""
check "an empty name gives the title back" "True" "$(field "$("$KEEP" ls --json)" "[a['nome'] for a in j['abas'] if a['workspace']=='d' and a['aba']==$N][0] != 'outro nome'")"
"$KEEP" aba renomear d "$P" topo
check "a pane names its tab, and wears the name" "topo|topo" "$(of d 1 nome)|$(of d "$P" nome)"
check "a name with a line break: 2" 2 "$(code "$KEEP" aba renomear d 1 "$(printf 'a\nb')")"
# Without KEEP_STATE_DIR the names would go to the app's own folder: under a home of the script's own here, so the
# person's names are out of reach even with the guard gone.
out=$(env -u KEEP_STATE_DIR HOME="$WORK/casa" KEEP_IA_HOME="$WORK/casa" "$KEEP" aba renomear d 1 nunca --json); status=$?
check "another daemon's names are never written: sem-app" "sem-app|1" "$(field "$out" "j['erro']")|$status"
check "and no file of names is made in the app's folder" "no" "$([ -e "$WORK/casa/Library/Application Support/Keep/names.json" ] && echo yes || echo no)"
"$KEEP" aba mover d "$P" --solta >/dev/null
check "a pane out to a tab of its own: the panes split off it stay where it was" "None|1" "$(of d "$P" painelDe)|$(of d "$P2" painelDe)"
"$KEEP" aba mover d "$P" --junto "$P2" --abaixo >/dev/null
check "and beside another" "$P2" "$(of d "$P" painelDe)"
"$KEEP" aba renomear d "$N" levada
out=$("$KEEP" aba mover d "$N" --para e --json)
M=$(field "$out" "j['aba']")
check "a tab to another workspace, made for it" "e|$N" "$(field "$out" "j['workspace']")|$(field "$out" "j['de']['aba']")"
check "with its name" "levada" "$(of e "$M" nome)"
check "and gone from where it was" "None" "$(of d "$N" aba)"
check "none of --para, --junto, --solta: 2" 2 "$(code "$KEEP" aba mover d 1)"
check "two of them: 2" 2 "$(code "$KEEP" aba mover d 1 --para e --solta)"
check "a tab is not let loose: 2" 2 "$(code "$KEEP" aba mover d 1 --solta)"
check "a side without --junto: 2" 2 "$(code "$KEEP" aba mover d "$P" --para e --abaixo)"
check "nor sent where it is: 2" 2 "$(code "$KEEP" aba mover d 1 --para d)"
out=$("$KEEP" aba fechar d 1 --json)
check "a tab closes with its panes" "True" "$(field "$out" "sorted(j['fechadas']) == sorted([1, $P, $P2])")"
check "out of the list at once" "None|None" "$(of d 1 aba)|$(of d "$P2" aba)"
"$KEEP" aba fechar e "$M" >/dev/null
check "and a tab of its own" "None" "$(of e "$M" aba)"

say "workspace renomear"
"$KEEP" new r >/dev/null
ws_nome() { field "$("$KEEP" ls --json)" "([w['nome'] for w in j['workspaces'] if w['workspace']=='$1'] or ['ausente'])[0]"; }
check "every workspace listed, none named yet" "None" "$(ws_nome r)"
"$KEEP" workspace renomear r Projeto R >/dev/null
check "named in the app" "Projeto R" "$(ws_nome r)"
check "which finds it" 0 "$(code "$KEEP" ver "Projeto R" 1)"
check "and the daemon's name stays" "r" "$(field "$("$KEEP" workspace renomear "Projeto R" Outro --json)" "j['workspace']")"
"$KEEP" workspace renomear r r >/dev/null
check "its own name takes the given one off" "None" "$(ws_nome r)"
check "a workspace nobody has: 3" 3 "$(code "$KEEP" workspace renomear nenhum x)"
check "a name with a line break: 2" 2 "$(code "$KEEP" workspace renomear r "$(printf 'a\nb')")"
check "no verb: 2" 2 "$(code "$KEEP" workspace)"

say "workspace mover: the order of the Mac app's sidebar, which the memory's queue opens by"
ws_ordem() { field "$("$KEEP" ls --json)" "','.join(w['workspace'] for w in j['workspaces'])+'|'+str(j['ordemDoApp'])"; }
KEEPD_ORDEM=$(field "$("$KEEP" ls --json)" "','.join(w['workspace'] for w in j['workspaces'])")
check "no sidebar of the app: the daemon's order, which nothing here moves" "$KEEPD_ORDEM|False" "$(ws_ordem)"
out=$("$KEEP" workspace mover r --json); status=$?
check "so moving one fails: 1" "sem-app|1" "$(field "$out" "j['erro']")|$status"
check "and makes no sidebar of its own" "no" "$([ -e "$KEEP_STATE_DIR/windows.json" ] && echo yes || echo no)"
# The sidebar as the Mac app writes it: the daemon's workspaces backwards, and one it has not got back yet, which keeps
# its place there.
python3 - "$KEEP_STATE_DIR/windows.json" "$KEEPD_ORDEM" <<'PY'
import json, sys
nomes = sys.argv[2].split(",")[::-1]
janela = {"x": 10, "y": 20, "width": 800, "height": 600, "workspaces": nomes + ["velho"], "showing": nomes,
          "tab": {"workspace": nomes[0], "root": 1}}
json.dump({"0": janela}, open(sys.argv[1], "w"), sort_keys=True)
PY
ORDEM=$(python3 -c 'import sys; print(",".join(sys.argv[1].split(",")[::-1]))' "$KEEPD_ORDEM")
PRIMEIRO=${ORDEM%%,*}
ULTIMO=${ORDEM##*,}
check "with it, ls lists the workspaces as the sidebar shows them" "$ORDEM|True" "$(ws_ordem)"
# The memory's queue, as `keep nova` leaves it: a new tab of the last workspace asked before one of the first.
mkdir -p "$WORK/restauro"
python3 - "$WORK/restauro/fila.json" "$ULTIMO" "$PRIMEIRO" <<'PY'
import json, sys
def nova(ws, desde):
    return {"desde_ms": desde, "item": {"tipo": "nova", "pedido": {"workspace": ws, "pasta": "/tmp", "conteudo": {"Pedido": "x"},
            "nome": "de " + ws, "sem_enter": False}}}
json.dump({"itens": [nova(sys.argv[2], 1), nova(sys.argv[3], 2)]}, open(sys.argv[1], "w"))
PY
fila() { KEEP_RESTAURO_ESTADO=$WORK/restauro "$KEEP" restauro fila | python3 -c 'import json,sys; print(",".join(f["workspace"] for f in json.load(sys.stdin)["fila"]))'; }
check "the queue opens the one above first" "$PRIMEIRO,$ULTIMO" "$(fila)"
out=$("$KEEP" workspace mover "$ULTIMO" --antes "$PRIMEIRO" --json); status=$?
ESPERADA=$ULTIMO,$(python3 -c 'import sys; print(",".join(sys.argv[1].split(",")[:-1]))' "$ORDEM")
check "moved before another: the order it answers" "0|$ESPERADA" "$status|$(field "$out" "','.join(j['ordem'])")"
check "ls lists it so" "$ESPERADA|True" "$(ws_ordem)"
check "the sidebar's file has it, the one not back yet in its place, the window as it was" \
    "$ESPERADA,velho|10|800|$PRIMEIRO" \
    "$(field "$(cat "$KEEP_STATE_DIR/windows.json")" "','.join(j['0']['workspaces'])+'|'+str(j['0']['x'])+'|'+str(j['0']['width'])+'|'+j['0']['tab']['workspace']")"
check "and the queue opens that one first now" "$ULTIMO,$PRIMEIRO" "$(fila)"
"$KEEP" workspace mover "$ULTIMO" >/dev/null
check "with no other, it goes last" "$ORDEM|True" "$(ws_ordem)"
check "the queue follows" "$PRIMEIRO,$ULTIMO" "$(fila)"
check "before itself: 2" 2 "$(code "$KEEP" workspace mover r --antes r)"
check "a workspace nobody has: 3" 3 "$(code "$KEEP" workspace mover nenhum)"
check "before one nobody has: 3" 3 "$(code "$KEEP" workspace mover r --antes nenhum)"
out=$("$KEEP" api chamar workspace.mover "{\"workspace\":\"$ULTIMO\",\"antes\":\"$PRIMEIRO\"}")
check "the API's method, as the phone calls it" "True|$ESPERADA" "$(field "$out" "j['ok']")|$(ws_ordem | cut -d'|' -f1)"
# A daemon of another socket than the app's, and no KEEP_STATE_DIR: the app's sidebar is about the app's own daemon.
out=$(env -u KEEP_STATE_DIR HOME="$WORK/casa" KEEP_IA_HOME="$WORK/casa" "$KEEP" workspace mover r --json); status=$?
check "another daemon than the app's: not moved in the app's sidebar" "sem-app|1" "$(field "$out" "j['erro']")|$status"
check "nor listed in its order" "False" "$(field "$(env -u KEEP_STATE_DIR HOME="$WORK/casa" KEEP_IA_HOME="$WORK/casa" "$KEEP" ls --json)" "j['ordemDoApp']")"
check "and no file of the app's is made" "no" "$([ -e "$WORK/casa/Library/Application Support/Keep/windows.json" ] && echo yes || echo no)"

say "aba arquivos"
out=$("$KEEP" aba arquivos r 1 --json); status=$?
check "a tab with no Claude conversation: none, and nothing listed" "0|None|0|0" "$status|$(field "$out" "j['conversa']")|$(field "$out" "len(j['feitos'])")|$(field "$out" "len(j['enviados'])")"
check "a tab nobody has: 3" 3 "$(code "$KEEP" aba arquivos r 99)"
# A Codex in the tab (cat, renamed, which shows a Codex screen and stays): its conversation is the one its status line
# names, in Codex's index and rollout.
SESSAO=0199e2e0-0000-7000-8000-00000000c0de
mkdir -p "$WORK/bin" "$CODEX_HOME/sessions/2026/01/01"
cp /bin/cat "$WORK/bin/codex"
# A copy of a system program keeps its signature for its old place, and the Mac kills it: signed again here.
codesign -f -s - "$WORK/bin/codex" 2>/dev/null
printf 'a,b\n' > "$WORK/planilha-do-codex.csv"
FEITO=$(cd "$WORK" && pwd -P)/planilha-do-codex.csv
printf '{"id":"%s","thread_name":"Conversa do Codex","updated_at":"2026-01-01T00:00:00Z"}\n' "$SESSAO" > "$CODEX_HOME/session_index.jsonl"
# It added the file, and named it in its answer, as a Markdown link: what makes a file one it made for the person.
{
    printf '{"timestamp":"2026-01-01T00:00:00.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"FileChange","changes":{"%s":{"type":"add"}}}}}\n' "$FEITO"
    printf '{"timestamp":"2026-01-01T00:00:01.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","content":[{"type":"text","text":"Pronto: [planilha-do-codex.csv](%s)"}]}}}\n' "$FEITO"
} > "$CODEX_HOME/sessions/2026/01/01/rollout-2026-01-01T00-00-00-$SESSAO.jsonl"
printf '• Pronto.\n\n› \n\n  gpt-5.2-codex high · 100%% context left · ~/x · Conversa do Codex\n' > "$WORK/tela-do-codex"
"$KEEP" enviar r 1 --texto "clear; $WORK/bin/codex $WORK/tela-do-codex -" --tecla enter >/dev/null
check "the fake Codex in front of the tab" "codex" "$(until_eq codex of r 1 comando)"
out=$(until_eq "$SESSAO" sh -c "\"$KEEP\" aba arquivos r 1 --json | python3 -c 'import json,sys; print((json.load(sys.stdin)[\"conversa\"] or {}).get(\"sessao\"))'")
check "a Codex tab: the conversation its status line names" "$SESSAO" "$out"
check "and the file it made" "$FEITO" "$(field "$("$KEEP" aba arquivos r 1 --json)" "','.join(f['caminho'] for f in j['feitos'])")"
"$KEEP" enviar r 1 --tecla ctrl-c >/dev/null

say "api"
out=$("$KEEP" api listar --json)
check "listar: every method" "True" "$(field "$out" "{m['nome'] for m in j['metodos']} == {'ls','ver','enviar','esperar','rodar','dividir','aba.nova','aba.renomear','aba.mover','aba.fechar','aba.arquivos','workspace.renomear','workspace.mover','caminhos','estado','quem'}")"
check "descrever: the input's schema" "True" "$(field "$("$KEEP" api descrever rodar --json)" "j['entrada']['required'] == ['workspace','aba','comando']")"
out=$("$KEEP" api descrever nada --json); status=$?
check "a method nobody has: 2" "metodo|2" "$(field "$out" "j['erro']")|$status"
out=$("$KEEP" api chamar ver '{"workspace":"w","aba":1,"linhas":1}')
check "chamar: one line, for a program" "1" "$(printf '%s\n' "$out" | wc -l | tr -d ' ')"
check "the method's answer" "True" "$(field "$out" "j['ok'] and j['aba'] == 1")"
printf '{"workspace":"w","aba":1}' >"$WORK/pedido.json"
check "chamar @arquivo" 0 "$(code "$KEEP" api chamar ver "@$WORK/pedido.json")"
check "chamar - (standard input)" 0 "$(printf '{"workspace":"w","aba":1}' | "$KEEP" api chamar ver - >/dev/null 2>&1; echo $?)"
out=$("$KEEP" api chamar ver '{"workspace":"w","aba":1,"rodar":"ls"}'); status=$?
check "a field the method does not take: 2" "uso|2" "$(field "$out" "j['erro']")|$status"
check "input past 256 KiB: 2" 2 "$(python3 -c 'print("{\"x\": \"" + "a" * 300000 + "\"}")' | "$KEEP" api chamar ver - >/dev/null 2>&1; echo $?)"
check "not an object: 2" 2 "$(code "$KEEP" api chamar ver '[1]')"
out=$("$KEEP" api chamar ver "{\"workspace\":\"\$(touch $WORK/rodou-aqui)\",\"aba\":1}"); status=$?
check "a name is a name, never run" "sem-alvo|3|no" "$(field "$out" "j['erro']")|$status|$([ -e "$WORK/rodou-aqui" ] && echo yes || echo no)"
check "llms: the guide" "True" "$("$KEEP" api llms | python3 -c 'import sys; t = sys.stdin.read(); print("### `rodar`" in t and "### `aba.mover`" in t)')"
check "api of nothing it knows: 2" 2 "$(code "$KEEP" api nada)"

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
    out=$("$KEEP" rodar z 1 --esperar --tempo 10 --json -- '(exit 7)'); status=$?
    check "rodar --esperar ends with the command's own code" "7|7" "$(field "$out" "j['codigo']")|$status"
    check "and with 0 for one that did not fail" 0 "$(code "$KEEP" rodar z 1 --esperar --tempo 10 -- true)"
    n=$(of z 1 saidas)
    "$KEEP" rodar z 1 --esperar --tempo 10 -- true >/dev/null
    check "each command that ends is one more in saidas, the same code or not" "$((n + 1))" "$(of z 1 saidas)"
fi

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
