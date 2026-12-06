#!/usr/bin/env bash
#
# The menu of a tab's AI and account, from outside the app.
#
# A chevron beside a tab's title — in the strip and on the tab's row in the
# sidebar — opens one menu: follow the order of priority, or one account of
# it. The core does the switching (`keep ia trocar`, the `keep` inside the
# app); the app offers, asks and shows. What this checks:
#   - the strip's menu and the sidebar's are the same menu, in the order's
#     order, ✓ on the account the core says the tab is on (`keep ia abas`),
#     "no limite" on the one that is, and the sidebar saying
#     "(IA·n)", the account's place in the list, for a tab fixed on one;
#   - following the order is asked as such (`--para=claude:ordem`) — the core
#     resolves it; an account asks for that account, as `trocar --ws=…
#     --aba=… --para=…`;
#   - a tab the core says is busy puts a question up, and "Interromper e
#     trocar agora" asks again with --interromper; "Cancelar" asks nothing;
#   - an account the core has to open a login of its own for first: the tab
#     that login is in is the one shown, under a note saying so;
#   - a tab running some other program says so and offers nothing;
#   - a cell of the strip reused for another tab — one before it closed —
#     acts on the tab it shows now;
#   - a real click on the chevron of the tab you are in opens the menu, and
#     does not start naming the tab;
#   - without a `keep` to ask there is no chevron at all.
#
#   tools/account-menu-test.sh          (SKIP_BUILD=1 to use the KeepDev built last)
#
# A daemon of its own on a scratch socket, whose tabs run a plain shell, a
# stand-in for Claude Code (tools/ia-test/fake-claude.c) and `sleep`
# (tools/ia-test/tab-shell.sh is its $SHELL). The core is the stand-in
# tools/ia-test/fake-keep-ia.py — what the tabs run on is a file this writes —
# except for the usage, which the real core in the bundle measures: the logins
# made up, and the usage services a stand-in on 127.0.0.1. Driven through the
# accessibility tree (tools/axpress.swift), and one real click
# (tools/mousedrag.swift) — which moves the pointer. About two minutes.
#
# Your app, your daemon, your logins and your kit are never touched.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
KEEP=$APP/Contents/Resources/keep
SOCKET=/tmp/keep-menu-$$.sock
WORK=$(mktemp -d /tmp/keep-menu-XXXXXX)
AXTEXT=$WORK/axtext
AXPRESS=$WORK/axpress
MOUSE=$WORK/mousedrag
WS=menu
PASSED=0
FAILED=0

cleanup() {
    [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null
    [ -n "${DAEMON_PID:-}" ] && kill "$DAEMON_PID" 2>/dev/null
    [ -n "${SERVER_PID:-}" ] && kill "$SERVER_PID" 2>/dev/null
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
        say "        wanted: $(printf '%s' "$2" | tr '\n\t' '|>')"
        say "        got:    $(printf '%s' "$3" | tr '\n\t' '|>')"
        FAILED=$((FAILED + 1))
    fi
}
ax() { "$AXTEXT" "$APP_NAME" 2>/dev/null >"$WORK/ax.txt"; }
# Whether an element with this identifier is in the window.
present() { "$AXPRESS" "$APP_NAME" frame "$1" >/dev/null 2>&1 && echo yes || echo no; }
has() { grep -qF -- "$1" "$WORK/ax.txt" && echo yes || echo no; }
# Wait until the window's text has (or, with "no", has not) a line.
until_text() {  # until_text <text> [yes|no] [tenths]
    local want=${2:-yes} tries=${3:-60}
    while [ "$tries" -gt 0 ]; do
        ax
        [ "$(has "$1")" = "$want" ] && { echo "$want"; return; }
        sleep 0.1
        tries=$((tries - 1))
    done
    has "$1"
}
trace() { grep -a "$1" "$WORK/app.log"; }
calls() { python3 -c 'import json,sys
try:
    for l in open(sys.argv[1]): print(" ".join(json.loads(l)["argv"]))
except FileNotFoundError: pass' "$WORK/ia/calls.jsonl"; }
last_call() { calls | tail -1; }
count_calls() { calls | grep -c "^$1" ; }
# The helper's last call, once it has one more than `before`.
next_call() {  # next_call <count before> [tenths]
    local before=$1 tries=${2:-60}
    while [ "$(calls | wc -l | tr -d ' ')" -le "$before" ] && [ "$tries" -gt 0 ]; do
        sleep 0.1
        tries=$((tries - 1))
    done
    last_call
}
ncalls() { calls | wc -l | tr -d ' '; }
show_tab() { "$AXPRESS" "$APP_NAME" menu Window "Show Tab $1"; sleep 1; }
# A menu's items, as axpress prints them: "mark<TAB>enabled<TAB>title".
menu_of() {  # menu_of <identifier> -> the items, the menu put away again
    "$AXPRESS" "$APP_NAME" open "$1" || { echo "(no menu opened for $1)"; return; }
    "$AXPRESS" "$APP_NAME" items
    "$AXPRESS" "$APP_NAME" cancel
    sleep 0.3
}
# The accounts' part of a menu: without the notifications' switch (0.3.119), for every tab and tested apart.
accounts_part() { grep -vF "Notificar quando a IA terminar ou esperar você" | sed -e '${/^---$/d;}'; }
choose() {  # choose <identifier> <item title, or its start>
    "$AXPRESS" "$APP_NAME" open "$1" || { say "        (no menu opened for $1)"; return 1; }
    "$AXPRESS" "$APP_NAME" pick "$2" || { say "        (no item '$2')"; "$AXPRESS" "$APP_NAME" cancel; return 1; }
}

if [ -z "${SKIP_BUILD:-}" ]; then
    say "building $APP_NAME, the client, the daemon and the tools (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
fi
swiftc -O tools/axtext.swift -o "$AXTEXT" 2>/dev/null || { say "could not build axtext"; exit 1; }
swiftc -O tools/axpress.swift -o "$AXPRESS" 2>/dev/null || { say "could not build axpress"; exit 1; }
swiftc -O tools/mousedrag.swift -o "$MOUSE" 2>/dev/null || { say "could not build mousedrag"; exit 1; }
mkdir -p "$WORK/bin" "$WORK/ia" "$WORK/estado" "$WORK/state"
cc -O -o "$WORK/bin/claude" tools/ia-test/fake-claude.c 2>/dev/null || { say "could not build the stand-in claude"; exit 1; }
cp tools/ia-test/tab-shell.sh tools/ia-test/fake-keep-ia.py "$WORK/"
chmod +x "$WORK/tab-shell.sh" "$WORK/fake-keep-ia.py"

# ------------------------------------------------------------ made-up logins
# Three Claude logins and Codex's, in an order where the first is at its
# limit — so following the order means the GPT one, which the core works out.
FAKE=$WORK/home
mkdir -p "$FAKE/.claude/contas" "$FAKE/.codex"
python3 - "$FAKE" <<'PY'
import base64, json, os, sys, time
home = sys.argv[1]
vault = os.path.join(home, ".claude/contas")
now = time.time()
def slot(name, uuid, token, email):
    json.dump({"apelido": name, "email": email, "accountUuid": uuid,
               "credenciais": {"claudeAiOauth": {
                   "accessToken": token, "refreshToken": "never-used",
                   "expiresAt": int((now + 5 * 3600) * 1000),
                   "subscriptionType": "max", "rateLimitTier": "default_claude_max_20x"}}},
              open(os.path.join(vault, name + ".json"), "w"))
slot("principal", "U1", "tok-principal", "um@exemplo.com")
slot("reserva", "U2", "tok-reserva", "dois@exemplo.com")
slot("cheia", "U3", "tok-cheia", "tres@exemplo.com")
open(os.path.join(vault, ".ativa"), "w").write("principal\n")
open(os.path.join(vault, ".preferida"), "w").write("principal\n")
open(os.path.join(vault, ".ordem"), "w").write(
    "claude:cheia\ngpt:principal\nclaude:principal\nclaude:reserva\n")
def b64(o):
    return base64.urlsafe_b64encode(json.dumps(o).encode()).decode().rstrip("=")
access = "h." + b64({"exp": int(now + 86400),
                     "https://api.openai.com/profile": {"email": "jose@exemplo.com"},
                     "https://api.openai.com/auth": {"chatgpt_plan_type": "pro",
                                                     "chatgpt_account_id": "ACC"}}) + ".s"
json.dump({"auth_mode": "chatgpt",
           "tokens": {"access_token": access, "account_id": "ACC", "refresh_token": "never-used"}},
          open(os.path.join(home, ".codex/auth.json"), "w"))
open(os.path.join(home, "codex-token"), "w").write(access)
PY

# ----------------------------------------------- the stand-in for both services
cat >"$WORK/standin.py" <<'PY'
import json, sys
from http.server import BaseHTTPRequestHandler, HTTPServer
codex = open(sys.argv[2]).read()
def claude(five, week):
    return {"five_hour": {"utilization": five, "resets_at": None},
            "seven_day": {"utilization": week, "resets_at": None}}
# "cheia" at its limit — 100%, where the service refuses; an account at 95-99% still takes work (the kit's
# rule since 30/09) and is not marked
CLAUDE = {"tok-principal": claude(10, 20), "tok-reserva": claude(30, 40), "tok-cheia": claude(100, 50)}
class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        token = self.headers.get("Authorization", "")[len("Bearer "):]
        if self.path == "/claude" and token in CLAUDE:
            status, body = 200, CLAUDE[token]
        elif self.path == "/codex" and token == codex:
            status, body = 200, {"rate_limit": {"limit_reached": False, "primary_window": {
                "used_percent": 3, "limit_window_seconds": 604800}}}
        else:
            status, body = 401, {}
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
server = HTTPServer(("127.0.0.1", 0), H)
open(sys.argv[1], "w").write(str(server.server_address[1]))
server.serve_forever()
PY
python3 "$WORK/standin.py" "$WORK/port" "$FAKE/codex-token" >"$WORK/standin.log" 2>&1 &
SERVER_PID=$!
waited=0
while [ ! -s "$WORK/port" ] && [ "$waited" -lt 40 ]; do sleep 0.25; waited=$((waited + 1)); done
PORT=$(cat "$WORK/port")

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
export KEEP_AI_USAGE_HOME=$FAKE
export KEEP_AI_USAGE_CLAUDE_URL=http://127.0.0.1:$PORT/claude
export KEEP_AI_USAGE_CODEX_URL=http://127.0.0.1:$PORT/codex
export KEEP_IA_BIN=$WORK/fake-keep-ia.py
export FAKE_IA_DIR=$WORK/ia
export FAKE_IA_KEEP=$KEEP
export FAKE_IA_CORE=$KEEP
require_scratch_socket
rm -f "$SOCKET"

# ------------------------------------------------ a daemon and its four tabs
# Its $SHELL hands each new tab the next program in the queue.
SHELL=$WORK/tab-shell.sh IA_TEST_QUEUE=$WORK/queue IA_TEST_BIN=$WORK/bin \
    "$APP/Contents/Resources/keepd" >"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
waited=0
while [ ! -S "$SOCKET" ] && [ "$waited" -lt 40 ]; do sleep 0.25; waited=$((waited + 1)); done
for program in zsh claude sleep zsh; do
    echo "$program" >>"$WORK/queue"
    "$KEEP" new "$WS" >/dev/null 2>&1 || { say "could not open a tab"; exit 1; }
    waited=0
    while [ -s "$WORK/queue" ] && [ "$waited" -lt 20 ]; do sleep 0.1; waited=$((waited + 1)); done
done
sleep 1

# The names the tabs are shown under, for this daemon, which is known by the
# birth of its socket; and what the stand-in core says the tabs run on.
BIRTH=$(python3 -c 'import os, sys; print(repr(os.stat(sys.argv[1]).st_birthtime))' "$SOCKET")
python3 - "$WORK" "$WS" "$BIRTH" <<'PY'
import json, sys, time
work, ws, birth = sys.argv[1], sys.argv[2], float(sys.argv[3])
names = {"1": "concha", "2": "claude-falso", "3": "dorminhoco", "4": "concha-2"}
json.dump({"daemonStart": birth, "workspaces": {},
           "tabs": {ws + "\u001f" + tab: name for tab, name in names.items()}},
          open(work + "/state/names.json", "w"))
json.dump({"ia": [{"workspace": ws, "aba": 2, "agente": "claude", "conta": "claude:reserva",
                   "atual": "claude:reserva", "vinculo": "exato"}]},
          open(work + "/ia/abas.json", "w"))
PY

launch() {  # launch [log]: the app, its trace into $WORK/<log> (app.log)
    LOG=$WORK/${1:-app.log}
    stop_app
    : >"$LOG"
    KEEP_TRACE=1 "$BIN" >"$LOG" 2>&1 &
    APP_PID=$!
    local waited=0
    while ! grep -aqE "sidebar +order" "$LOG" && [ "$waited" -lt 120 ]; do
        sleep 0.25
        waited=$((waited + 1))
    done
    place_on_screen
    sleep 2
}
# With the sidebar showing, the strip keeps only the tab in use, and a lone tab is the window's title: its chevron
# shows only under the pointer. The strip's checks are made with the sidebar shut, the sidebar's with it shown.
SIDEBAR_SHOWN=yes
sidebar() {  # sidebar shown|shut — the state is saved, and a relaunch keeps it
    local want=no
    [ "$1" = shown ] && want=yes
    [ "$SIDEBAR_SHOWN" = "$want" ] && return
    "$AXPRESS" "$APP_NAME" menu View "Toggle Sidebar" >/dev/null 2>&1
    sleep 1
    SIDEBAR_SHOWN=$want
}
say "starting $APP_NAME on its own daemon, with the stand-in core"
launch
# Every account measured, so that the one at its limit says so.
waited=0
while ! grep -aqE "usage +uso devidas: .* 4/4 lidas" "$WORK/app.log" && [ "$waited" -lt 240 ]; do
    sleep 0.25; waited=$((waited + 1))
done
# And what the tabs run on asked of the core at least once since.
waited=0
while ! grep -aqF "(IA·4)" "$WORK/ax.txt" 2>/dev/null && [ "$waited" -lt 40 ]; do
    ax; sleep 0.25; waited=$((waited + 1))
done

say ""
say "the same menu in the strip and in the sidebar"
show_tab 2
sidebar shown
ax
check "the sidebar says the account a tab is fixed on" yes "$(has "(IA·4)")"
check "a chevron on the tab's row in the sidebar" yes "$(present "sidebar-ia-$WS/2")"
check "named for the tab it opens the menu of" yes "$(has "Escolher a IA da aba claude-falso")"
SIDEBAR=$(menu_of "sidebar-ia-$WS/2" | accounts_part)
sidebar shut
check "and beside the tab's title in the strip" yes "$(present "strip-ia-$WS/2")"
MARK=$'✓'
WANTED=$(printf '\t1\tSeguir a ordem de prioridade\n---\n\t1\tIA·1 · tres@exemplo.com — no limite\n\t1\tIA·2 · jose@exemplo.com\n\t1\tIA·3 · um@exemplo.com\n%s\t1\tIA·4 · dois@exemplo.com' "$MARK")
STRIP=$(menu_of "strip-ia-$WS/2" | accounts_part)
check "the strip's menu: the order, ✓ on the tab's account, 'no limite' on the full one" "$WANTED" "$STRIP"
check "the sidebar's menu is the same menu" "$STRIP" "$SIDEBAR"
check "opening them asked the core to change nothing" 0 "$(ncalls)"

say ""
say "choosing"
before=$(ncalls)
choose "strip-ia-$WS/2" "Seguir a ordem de prioridade"
check "following the order is asked as such; the core finds the account" \
    "trocar --ws=$WS --aba=2 --para=claude:ordem --por=menu --json" "$(next_call "$before")"
before=$(ncalls)
sidebar shown
choose "sidebar-ia-$WS/2" "IA·3"
check "an account asks for that account, from the sidebar too" \
    "trocar --ws=$WS --aba=2 --para=claude:principal --por=menu --json" "$(next_call "$before")"
check "and the sidebar says so" yes "$(until_text "(IA·3)")"
sidebar shut
before=$(ncalls)
choose "strip-ia-$WS/2" "IA·3"
sleep 1.5
check "choosing the account it is on asks nothing" "$before" "$(ncalls)"

say ""
say "a tab at work"
touch "$WORK/ia/ocupada"
before=$(ncalls)
choose "strip-ia-$WS/2" "IA·4"
next_call "$before" >/dev/null
check "the core says it is busy: a question goes up" yes "$(until_text "Interromper e trocar agora")"
before=$(ncalls)
"$AXPRESS" "$APP_NAME" button "Interromper e trocar agora"
check "and a yes asks again, allowed to interrupt" \
    "trocar --ws=$WS --aba=2 --para=claude:reserva --por=menu --interromper --json" "$(next_call "$before")"
check "the question has gone" no "$(until_text "Interromper e trocar agora" no)"
before=$(ncalls)
choose "strip-ia-$WS/2" "IA·1"
next_call "$before" >/dev/null
until_text "Interromper e trocar agora" >/dev/null
before=$(ncalls)
"$AXPRESS" "$APP_NAME" button Cancelar
check "Cancelar dismisses the question" no "$(until_text "Interromper e trocar agora" no)"
check "Cancelar asks nothing more" "$before" "$(ncalls)"
rm -f "$WORK/ia/ocupada"

say ""
say "a tab running some other program"
show_tab 3
OTHER=$(menu_of "strip-ia-$WS/3")
check "it says what is running there" "	0	Esta aba está rodando sleep" "$(printf '%s\n' "$OTHER" | head -1)"
check "and nothing in it can be chosen" 0 "$(printf '%s\n' "$OTHER" | accounts_part | grep -c "	1	")"

say ""
say "a cell of the strip given to another tab"
show_tab 4
before=$(ncalls)
choose "strip-ia-$WS/4" "IA·1"
check "the last tab's menu acts on the last tab" \
    "trocar --ws=$WS --aba=4 --para=claude:cheia --por=menu --json" "$(next_call "$before")"
# The first tab closes: every tab after it moves one cell left, and the cell
# that was showing "dorminhoco" (sleep) now shows "concha-2" (a shell).
python3 - "$SOCKET" "$WS" <<'PY'
import socket, struct, sys
def s(v): b = v.encode(); return struct.pack(">I", len(b)) + b
payload = s(sys.argv[2]) + struct.pack(">I", 1)
c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
c.connect(sys.argv[1])
c.sendall(bytes([0x07]) + struct.pack(">I", len(payload)) + payload)
c.recv(64)
PY
waited=0
while ! trace "row .*tabs=3" >/dev/null && [ "$waited" -lt 40 ]; do sleep 0.25; waited=$((waited + 1)); done
REUSED=$(menu_of "strip-ia-$WS/4")
check "its menu now is a shell's: everything can be chosen" 0 "$(printf '%s\n' "$REUSED" | grep -c "	0	")"
before=$(ncalls)
choose "strip-ia-$WS/4" "IA·4"
check "and choosing in it acts on the tab it shows now" \
    "trocar --ws=$WS --aba=4 --para=claude:reserva --por=menu --json" "$(next_call "$before")"

say ""
say "a real click on the chevron of the tab you are in"
opened_before=$(trace "menu open strip-ia-$WS/4" | wc -l | tr -d ' ')
opened() { [ "$(trace "menu open strip-ia-$WS/4" | wc -l | tr -d ' ')" -gt "$opened_before" ]; }
# A real click lands on whatever is in front: only with this app in front, and again when another app took it
# (the trace says "visible=false" when a window of somebody else's covered it at the moment of the click).
for _ in 1 2 3; do
    osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" \
        >/dev/null 2>&1
    sleep 1
    front=$(osascript -e 'tell application "System Events" to get name of first process whose frontmost is true' 2>/dev/null)
    [ "$front" = "$APP_NAME" ] || continue
    read -r CX CY CW CH < <("$AXPRESS" "$APP_NAME" frame "strip-ia-$WS/4")
    "$MOUSE" click $((CX + CW / 2)) $((CY + CH / 2))
    sleep 1
    opened && break
done
check "opens the menu" yes "$(opened && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" cancel
# Past the pause a single click on a name waits out before naming it.
sleep 1.5
check "and does not start naming the tab" no \
    "$(grep -aqE "strip +renaming 4$" "$WORK/app.log" && echo yes || echo no)"
check "nor is it a press on the tab, which selects or carries it" no \
    "$(grep -aqE "strip +press on 4 " "$WORK/app.log" && echo yes || echo no)"

say ""
say "an account with no login of its own for tabs yet"
touch "$WORK/ia/precisa-login"
before=$(ncalls)
choose "strip-ia-$WS/4" "IA·3"
check "the core is asked for it all the same" \
    "trocar --ws=$WS --aba=4 --para=claude:principal --por=menu --json" "$(next_call "$before")"
check "a note says the login waits in the browser" yes "$(until_text "Falta aprovar IA·3 no navegador")"
login_tab=$(trace "waits for a login to claude:principal in $WS/" | grep -aoE "in $WS/[0-9]+" | tail -1 | sed 's#.*/##')
check "the tab the core opened the login in is the one shown" yes \
    "$([ -n "$login_tab" ] && grep -aqE "switch +→ $WS/$login_tab " "$WORK/app.log" && echo yes || echo no)"
check "and not the failure's words" no "$(has "Não deu para trocar a IA da aba")"
"$AXPRESS" "$APP_NAME" button OK >/dev/null 2>&1
check "the note goes when read" no "$(until_text "Falta aprovar IA·3 no navegador" no)"
rm -f "$WORK/ia/precisa-login"

say ""
say "without a keep to ask"
export KEEP_IA_BIN=/var/empty
launch app-without-helper.log
check "no chevron in the strip" no "$(present "strip-ia-$WS/4")"
sidebar shown
ax
check "none in the sidebar" no "$(present "sidebar-ia-$WS/4")"
check "none anywhere" no "$(has "Escolher a IA da aba")"
check "no way to sign in from the footer" no "$(has "Entrar em outra conta")"
check "and no arrows" no "$(has "Subir ")"

say ""
say "Codex questions and the selected tab's account"
# The helper back: the part before ran without one, and the footer's accounts (and their mark) come from it.
export KEEP_IA_BIN=$WORK/fake-keep-ia.py
launch app-codex.log
waited=0
while ! grep -aqE "usage +uso devidas: .* 4/4 lidas" "$LOG" && [ "$waited" -lt 240 ]; do
    sleep 0.25; waited=$((waited + 1))
done
sidebar shut
cc -O -o "$WORK/bin/codex" tools/ia-test/fake-codex.c || exit 1
printf 'Escolha uma opção\n» 1. Continuar\n  2. Parar\nenter to submit · esc to interrupt\n' >"$WORK/bin/codex.screen"
for n in 1 2; do
    echo codex >>"$WORK/queue"
    "$KEEP" new "$WS" >/dev/null || exit 1
    sleep 1
done
python3 - "$WORK/daemon.log" "$WORK/ia/abas.json" "$WORK/codex-tabs" "$WS" "$SOCKET" <<'PYFIX'
import json,os,sys,time
# Tab ids are allocated monotonically; the existing test has exactly two new Codex tabs.
# Read them from the daemon's own List2 protocol (0x0d).
import socket,struct
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);s.connect(sys.argv[5]);s.sendall(bytes([0x0d])+struct.pack('>I',0))
def take(n):
    b=b''
    while len(b)<n:
        c=s.recv(n-len(b))
        if not c:raise RuntimeError('short list')
        b+=c
    return b
header=take(5);data=take(struct.unpack('>I',header[1:])[0]);s.close()
pos=0
def integer(n):
    global pos
    v=int.from_bytes(data[pos:pos+n],'big');pos+=n;return v
def string():
    global pos
    n=integer(4);v=data[pos:pos+n].decode();pos+=n;return v
ids=[]
for _ in range(integer(4)):
    ws=string()
    for _ in range(integer(4)):
        tab=integer(4);integer(2);integer(2);integer(4);integer(1);string();integer(1);integer(4);integer(1)
        string();integer(8);command=string()
        if ws==sys.argv[4] and command=='codex':ids.append(tab)
assert len(ids)==2,ids
p=sys.argv[2];d=json.load(open(p))
d['ia'] = [e for e in d['ia'] if not (e['workspace']==sys.argv[4] and e['aba']==2)]
d['ia'].append({'workspace':sys.argv[4],'aba':2,'agente':'claude','conta':'claude:reserva','atual':'claude:reserva','vinculo':'exato'})
d['ia'] += [{'workspace':sys.argv[4],'aba':tab,'agente':'codex','conta':'gpt:principal','atual':'gpt:principal','vinculo':'exato'} for tab in ids]
with open(p+'.tmp','w') as f:json.dump(d,f)
os.replace(p+'.tmp',p)
with open(sys.argv[3],'w') as f:f.write(' '.join(map(str,ids)))
PYFIX
read -r codex_one codex_two <"$WORK/codex-tabs"
# What the tabs run on is asked again within five seconds with the app in
# front, and within thirty behind other apps: brought to the front, and given
# the five.
osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" \
    >/dev/null 2>&1
sleep 6
"$AXPRESS" "$APP_NAME" press "strip-tab-$WS/$codex_one"
sleep 2
check "Codex question is announced as waiting" yes "$(until_text 'o Codex está esperando você')"
check "first waiting tab is selected" selecionada "$("$AXPRESS" "$APP_NAME" value "strip-tab-$WS/$codex_one")"
check "second waiting tab is not selected" "não selecionada" "$("$AXPRESS" "$APP_NAME" value "strip-tab-$WS/$codex_two")"
# The footer that marks the account is in the sidebar.
sidebar shown
check "selected Codex marks the GPT account" yes "$(present 'usage-active-gpt:principal')"
check "Claude does not keep the green mark" no "$(present 'usage-active-claude:reserva')"
sidebar shut
"$AXPRESS" "$APP_NAME" press "strip-tab-$WS/$codex_two"
sleep 1
check "another waiting Codex tab can be selected" selecionada "$("$AXPRESS" "$APP_NAME" value "strip-tab-$WS/$codex_two")"
check "previous waiting tab loses its selection" "não selecionada" "$("$AXPRESS" "$APP_NAME" value "strip-tab-$WS/$codex_one")"
window_id=$("$MOUSE" windows | awk 'NR==1 {print $1}')
if [ -n "$window_id" ]; then
    /usr/sbin/screencapture -x -l "$window_id" "$WORK/codex-questions.png" 2>/dev/null || true
fi
printf 'Working (12s • esc to interrupt)\n• Messages to be submitted after next tool call (press esc to interrupt and send immediately)\n  ↳ Minha pergunta?\n» \n' >"$WORK/bin/codex.screen"
check "a queued user question clears the orange alert" no "$(until_text 'o Codex está esperando você' no)"
printf '• Qual opção você prefere?\n» \n' >"$WORK/bin/codex.screen"
check "a subsequent Codex question restores the orange alert" yes "$(until_text 'o Codex está esperando você')"
printf '• Working (12s)\n» \n' >"$WORK/bin/codex.screen"
sleep 3
check "answered questions no longer ask for the user" no "$(until_text 'o Codex está esperando você' no)"
"$AXPRESS" "$APP_NAME" press "strip-tab-$WS/2"
sleep 2
sidebar shown
check "selecting Claude moves the mark back" yes "$(present 'usage-active-claude:reserva')"
check "unselected Codex loses the mark" no "$(present 'usage-active-gpt:principal')"

say ""
say "an account switched off in the footer (05/12/2026: \"mesmo com a IA3 desligada ela estava sendo usada\")"
# The real core in the bundle turns IA·3 off in the made-up home, as the footer's switch does, and the app reads the
# lines again when it starts: the core says `desligada`, and the menu shows the account without offering it.
KEEP_IA_HOME=$FAKE KEEP_IA_ESTADO=$FAKE/.keep-ia-estado KEEP_IA_SECURITY=/usr/bin/false \
    "$KEEP" ia ordem desligar claude:principal --json >/dev/null
launch app-desligada.log
# The relaunch brings back the tab in use (tab 2, the stand-in Claude) and the sidebar as they were saved. The tab's
# chevron in the sidebar shows on the tab in use once the app has asked the core what the tabs run on; if it does
# not come, the sidebar is shut: show it and wait again. Not "Show Tab 2": a tab before it was closed above, and the
# second place in the strip is another tab now.
chevron() {
    local waited=0
    while [ "$(present "sidebar-ia-$WS/2")" = no ] && [ "$waited" -lt 40 ]; do sleep 0.5; waited=$((waited + 1)); done
    present "sidebar-ia-$WS/2"
}
if [ "$(chevron)" = no ]; then
    "$AXPRESS" "$APP_NAME" menu View "Toggle Sidebar" >/dev/null 2>&1
    sleep 1
    chevron >/dev/null
fi
SIDEBAR_SHOWN=yes
# The lines the app reads when it starts say the account is off; until they are in, the menu has the old ones.
OFF=""
for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
    MENU=$(menu_of "sidebar-ia-$WS/2")
    OFF=$(printf '%s\n' "$MENU" | grep -F "IA·3" || printf '%s' "$MENU")
    case "$OFF" in *desligada*) break ;; esac
    sleep 1
done
check "the account switched off says so and is not offered" \
    "$(printf '\t0\tIA·3 · um@exemplo.com — desligada: nenhuma conversa a usa; o consumo segue medido')" "$OFF"
before=$(ncalls)
choose "sidebar-ia-$WS/2" "IA·3" >/dev/null 2>&1
sleep 1.5
check "and choosing it asks the core nothing" "$before" "$(ncalls)"

say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
