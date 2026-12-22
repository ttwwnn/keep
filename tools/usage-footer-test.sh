#!/usr/bin/env bash
#
# The AI usage footer, from outside the app.
#
# The footer shows what the core (`keep ia uso`, the `keep` inside the app)
# finds and measures: the logins this Mac has — Claude Code's own, the kit's
# vault in ~/.claude/contas, Codex's ~/.codex/auth.json — and how much of each
# account's allowance is spent, a bar per window at the bottom of the
# sidebar. What this checks:
#   - every account is there, one line per login (the global login and two
#     vault slots holding the same one are one account), under the name the
#     tabs know it by and with its address written out; Codex's single login
#     is its "principal";
#   - the bars carry the figures the service answered, for Claude and Codex;
#   - an account whose access has lapsed is not asked at all (nothing here
#     renews a token) and says so, and a "too many requests" answer is said;
#   - the requests carry the account's token and a CLI's user agent, and go
#     nowhere but the stand-in;
#   - the footer sits under the last workspace and stays on the floor when
#     the list outgrows the window;
#   - each account carries its place in the order and arrows to move it: the
#     order changes on screen at once, even with the core slow to answer, is
#     what the core then writes, and is taken back, and said, when the core
#     refuses; the arrows are there folded too; and "+" asks the core for a
#     login in this window's workspace, whose account shows up within
#     seconds — and stays, though a round of readings that set out before it
#     lands after;
#   - each account wears its service's mark (Claude's ✳, Codex's ◆), said
#     aloud as "Claude" or "GPT"; the open Jev has its provider on the second
#     line, and folded it keeps just the 30-day figure and its switch;
#   - the Jev's 30-day spending is from this Keep's book, never the account's, with or
#     without a ceiling on the key, and the account's credit only a balance,
#     "saldo", under it (pedido de 05/12/2026);
#   - asked to be 200 points wide, the sidebar keeps the width its rows need
#     whole — a long workspace name, every account's line — open, folded and
#     zoomed in (pedido de 27/11/2026); CAPTURA=<file.png> saves the window
#     at its narrowest;
#   - each account has a bin beside its address, unfolded only (pedido de 04/12/2026): pressed, a sheet asks first in the core's words (`keep ia contas
#     excluir --seco`) — the account by its place and address, what leaves this Mac —, "Cancelar" changes
#     nothing, and "Excluir Conta" takes the account, its made-up login and its line of the order away, the
#     others staying (pedido de 04/12/2026);
#   - the key at the top of the window, in the zoom's row, opens the sheet of the passwords for the AI: the one of
#     before the names is listed as "Senha sem nome" and can be deleted; Guardar waits for what the password is for
#     and the password, which shows as dots and goes to the core on standard input (never on its command line), into
#     the made-up Keychain under its name; "Cancelar" keeps nothing; the kept ones are listed by name, never their
#     values; Editar renames one keeping its value, and Apagar takes one away, the sheet coming back to say so
#     (pedidos de 04/12/2026);
#   - each yellow warning has an × ("Dispensar aviso"; pedido de 04/12/2026), at the right of its first line: a
#     refusal's word goes at once; the core's warning of tabs moved without being asked goes, asks the core
#     nothing, and stays away in its next round, but a new episode of the same words, or another account and
#     reason, shows again; the trace says it was put away, never its words;
#   - each reading says how old it is, the RAM's ("lida agora") and each account's ("medido há 3 min"); a reading
#     the core wrote, by any round, shows within seconds; every click on "Medir agora" is asked of the core, none
#     dropped by the app, and while it measures the header says "medindo…"; folded, an old reading, or one a
#     failure kept, says its age beside its figures and its reason to the accessibility tree (pedido de 10/12/2026);
#   - without a `keep` to ask, there is no footer.
#
#   tools/usage-footer-test.sh
#
# Nothing real is read or asked: a home of the test's own holds made-up
# logins, a stand-in Keychain holds its global one, and a stand-in on
# 127.0.0.1 answers in the services' own format — the only kind of address
# the core accepts in place of the real ones. The core is the real one
# (the bundle's `keep`), reached through the stand-in
# tools/ia-test/fake-keep-ia.py, which plays it only where a test needs to
# make it slow, refuse or open a login. A daemon of its own on a scratch
# socket, KeepDev, read through the accessibility tree (tools/axtext.swift,
# tools/axpress.swift). About three and a half minutes.
#
# Your app, your daemon and your logins are never touched.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
SOCKET=/tmp/keep-usage-$$.sock
WORK=$(mktemp -d /tmp/keep-usage-XXXXXX)
AXTEXT=$WORK/axtext
AXPOS=$WORK/axpos
AXPRESS=$WORK/axpress
KEEP=$APP/Contents/Resources/keep   # the client and daemon the build put in the bundle
HOME_WS=$(id -un)
PASSED=0
FAILED=0

cleanup() {
    [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null
    [ -n "${DAEMON_PID:-}" ] && kill "$DAEMON_PID" 2>/dev/null
    [ -n "${SERVER_PID:-}" ] && kill "$SERVER_PID" 2>/dev/null
    [ -n "${SMTP_PID:-}" ] && kill "$SMTP_PID" 2>/dev/null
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
has() {  # has <fixed text>: yes if some line of the window's text contains it
    grep -qF -- "$1" "$WORK/ax.txt" && echo yes || echo no
}
# An account is found by its key, as the footer names its parts (usage-heading-claude:principal, usage-up-…,
# usage-switch-…): on screen every Claude account is "N · Claude", its place in the order.
frame() { "$AXPRESS" "$APP_NAME" frame "$1" 2>/dev/null; }
shown() { [ -n "$(frame "$1")" ] && echo yes || echo no; }
heading() { "$AXPRESS" "$APP_NAME" value "usage-heading-$1" 2>/dev/null; }
mid_x() { frame "$1" | awk '{ print int($1 + $3 / 2 + 0.5) }'; }
mid_y() { frame "$1" | awk '{ print int($2 + $4 / 2 + 0.5) }'; }
width() { frame "$1" | awk '{ print int($3 + 0.5) }'; }
near() {  # near <a> <b>: yes if both are numbers at most 1 point apart
    [ -n "$1" ] && [ -n "$2" ] && [ $(( $1 > $2 ? $1 - $2 : $2 - $1 )) -le 1 ] && echo yes || echo no
}
until_heading() {  # until_heading <key> <wanted> <deadline, in $SECONDS>: the account's place, once it says it
    local got
    while :; do
        got=$(heading "$1")
        [ "$got" = "$2" ] || [ "$SECONDS" -ge "$3" ] && break
        sleep 0.1
    done
    printf '%s' "$got"
}
until_shown() {  # until_shown <identifier> <deadline, in $SECONDS>
    while [ "$(shown "$1")" = no ] && [ "$SECONDS" -lt "$2" ]; do sleep 0.1; done
    shown "$1"
}

if [ -z "${SKIP_BUILD:-}" ]; then
    say "building $APP_NAME, the client, the daemon and the tools (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
fi
swiftc -O tools/axtext.swift -o "$AXTEXT" 2>/dev/null || { say "could not build axtext"; exit 1; }
swiftc -O tools/axpress.swift -o "$AXPRESS" 2>/dev/null || { say "could not build axpress"; exit 1; }
SENDKEY=$WORK/sendkey
swiftc -O tools/sendkey.swift -o "$SENDKEY" 2>/dev/null || { say "could not build sendkey"; exit 1; }
MOUSEDRAG=$WORK/mousedrag
swiftc -O tools/mousedrag.swift -o "$MOUSEDRAG" 2>/dev/null || { say "could not build mousedrag"; exit 1; }

# Where on screen a text is: the top of the first element carrying it, and
# the bottom of its window — enough to tell a footer on the floor from one
# that scrolled.
cat >"$WORK/axpos.swift" <<'SWIFT'
import AppKit
import ApplicationServices
let name = CommandLine.arguments[1], wanted = CommandLine.arguments[2]
guard let app = NSWorkspace.shared.runningApplications.first(where: { $0.localizedName == name })
else { exit(1) }
func attribute(_ e: AXUIElement, _ k: String) -> AnyObject? {
    var v: AnyObject?
    return AXUIElementCopyAttributeValue(e, k as CFString, &v) == .success ? v : nil
}
func point(_ e: AXUIElement, _ k: String) -> CGPoint {
    var p = CGPoint.zero
    if let v = attribute(e, k) { AXValueGetValue(v as! AXValue, .cgPoint, &p) }
    return p
}
func size(_ e: AXUIElement) -> CGSize {
    var s = CGSize.zero
    if let v = attribute(e, "AXSize") { AXValueGetValue(v as! AXValue, .cgSize, &s) }
    return s
}
var found: CGFloat?
func walk(_ e: AXUIElement, _ depth: Int) {
    guard found == nil, depth < 60 else { return }
    for k in ["AXValue", "AXTitle", "AXDescription"] {
        if let t = attribute(e, k) as? String, t.hasPrefix(wanted) { found = point(e, "AXPosition").y; return }
    }
    for c in attribute(e, "AXChildren") as? [AXUIElement] ?? [] { walk(c, depth + 1) }
}
let root = AXUIElementCreateApplication(app.processIdentifier)
guard let window = (attribute(root, "AXWindows") as? [AXUIElement])?.first else { exit(1) }
walk(window, 0)
let bottom = point(window, "AXPosition").y + size(window).height
print("\(Int(found ?? -1)) \(Int(bottom))")
SWIFT
swiftc -O "$WORK/axpos.swift" -o "$AXPOS" 2>/dev/null || { say "could not build axpos"; exit 1; }

# ------------------------------------------------------------ made-up logins
FAKE=$WORK/home
VAULT=$FAKE/.claude/contas
# The Jev's folder: the Jev is installed, and its switch shows.
mkdir -p "$VAULT" "$FAKE/.codex" "$FAKE/.claude/jev"
python3 - "$FAKE" <<'PY'
import base64, json, os, sys, time
home = sys.argv[1]
vault = os.path.join(home, ".claude/contas")
now = time.time()
def slot(name, uuid, token, expires_in, email):
    body = {"apelido": name, "email": email, "accountUuid": uuid,
            "credenciais": {"claudeAiOauth": {
                "accessToken": token, "refreshToken": "never-used",
                "expiresAt": int((now + expires_in) * 1000),
                "subscriptionType": "max", "rateLimitTier": "default_claude_max_20x"}}}
    json.dump(body, open(os.path.join(vault, name + ".json"), "w"))
slot("principal", "U1", "tok-principal", 5 * 3600, "um@exemplo.com")
slot("assinaturas", "U1", "tok-principal-velho", 3600, "um@exemplo.com")   # same login, older copy
slot("reserva", "U2", "tok-vencido", -3600, "dois@exemplo.com")             # access lapsed
slot("limitada", "U3", "tok-429", 5 * 3600, "tres@exemplo.com")            # the service says wait
open(os.path.join(vault, ".ativa"), "w").write("principal\n")
open(os.path.join(vault, ".preferida"), "w").write("principal\n")
# Claude Code's own login, which the tabs run on: the principal's, in the
# stand-in Keychain below.
os.makedirs(os.path.join(home, "chaveiro"), exist_ok=True)
json.dump({"claudeAiOauth": {"accessToken": "tok-principal", "refreshToken": "never-used",
                             "expiresAt": int((now + 5 * 3600) * 1000),
                             "subscriptionType": "max", "rateLimitTier": "default_claude_max_20x"}},
          open(os.path.join(home, "chaveiro", "Claude Code-credentials"), "w"))
def b64(o):
    return base64.urlsafe_b64encode(json.dumps(o).encode()).decode().rstrip("=")
claims = {"exp": int(now + 86400),
          "https://api.openai.com/profile": {"email": "jose@exemplo.com"},
          "https://api.openai.com/auth": {"chatgpt_plan_type": "pro", "chatgpt_account_id": "ACC"}}
access = "h." + b64(claims) + ".s"
json.dump({"auth_mode": "chatgpt", "OPENAI_API_KEY": None,
           "tokens": {"access_token": access, "account_id": "ACC", "refresh_token": "never-used"}},
          open(os.path.join(home, ".codex/auth.json"), "w"))
open(os.path.join(home, "codex-token"), "w").write(access)
# One purchase in the period, with older history so that it is not extrapolated.
with open(os.path.join(home, ".claude", "jev", "chamadas.jsonl"), "w") as book:
    for age, cost in [(31, 1), (1, 0.245)]:
        print(json.dumps({"quando": time.time() - age * 86400, "custo_usd": cost}), file=book)
# The Jev's key, in the stand-in Keychain: the one thing that makes the Jev's
# credit show.
open(os.path.join(home, "chaveiro", "openrouter-api-key"), "w").write("sk-or-do-teste\n")
PY

# ----------------------------------------------- the stand-in for both services
cat >"$WORK/standin.py" <<'PY'
import json, os, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
log = open(sys.argv[2], "a", buffering=1)
# While this file is there every answer takes six seconds: a round of
# readings kept in flight on purpose.
slow = os.path.join(os.path.dirname(sys.argv[2]), "slow")
codex_token = open(sys.argv[3]).read()
reset = time.strftime("%Y-%m-%dT%H:%M:%S.123456+00:00", time.gmtime(time.time() + 4 * 3600 + 600))
week = time.strftime("%Y-%m-%dT%H:%M:%S.654321+00:00", time.gmtime(time.time() + 37 * 3600))
CLAUDE = {"five_hour": {"utilization": 17.0, "resets_at": reset},
          "seven_day": {"utilization": 88.0, "resets_at": week},
          "seven_day_opus": None, "seven_day_sonnet": None,
          "extra_usage": {"is_enabled": False, "utilization": None},
          "limits": [{"kind": "weekly_scoped", "percent": 32, "resets_at": week,
                      "scope": {"model": {"display_name": "Fable"}}}]}
CODEX = {"plan_type": "pro", "rate_limit": {"limit_reached": False,
         "primary_window": {"used_percent": 2, "limit_window_seconds": 604800,
                            "reset_at": int(time.time() + 6 * 86400)},
         "secondary_window": None}}
class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        if os.path.exists(slow):
            time.sleep(6)
        auth = self.headers.get("Authorization", "")
        token = auth[len("Bearer "):] if auth.startswith("Bearer ") else ""
        who = "codex" if token == codex_token else token
        log.write(json.dumps({"path": self.path, "token": who, "ua": self.headers.get("User-Agent", ""),
                              "account": self.headers.get("ChatGPT-Account-Id")}) + "\n")
        if self.path == "/profile" and token == "tok-principal":
            status, body = 200, {"account": {"uuid": "U1", "email_address": "um@exemplo.com"}}
        elif self.path == "/claude" and token == "tok-principal":
            status, body = 200, CLAUDE
        elif self.path == "/claude" and token == "tok-429":
            status, body = 429, {"error": "rate_limited"}
        elif self.path == "/codex" and token == codex_token:
            status, body = 200, CODEX
        elif self.path.startswith("/ptax/CotacaoDolarPeriodo("):
            # The Banco Central's closings: a PTAX of 5 makes a dollar R$ 5,2785 with the spread and the IOF.
            status, body = 200, {"value": [{"cotacaoCompra": 4.9994, "cotacaoVenda": 5.0, "dataHoraCotacao": "2026-11-26 13:04:31.123"}]}
        elif self.path == "/or/credits" and token == "sk-or-do-teste":
            status, body = 200, {"data": {"total_credits": 10, "total_usage": 0.0246}}
        elif self.path == "/or/key" and token == "sk-or-do-teste":
            # Without a ceiling once this file is there: the key spends from the whole credit.
            # The key spends more than the account here on purpose: the footer must show the key's, never the account's.
            no_ceiling = os.path.exists(os.path.join(os.path.dirname(sys.argv[2]), "jev-sem-teto"))
            used = 0.61 if no_ceiling else 0.52
            status, body = 200, {"data": {"limit": None if no_ceiling else 5, "usage": used, "usage_daily": 0.0018,
                                          "usage_monthly": used}}
        else:
            status, body = 401, {"error": "unknown token"}
        data = json.dumps(body).encode()
        self.send_response(status)
        if status == 429: self.send_header("Retry-After", "120")
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
server = ThreadingHTTPServer(("127.0.0.1", 0), H)
open(sys.argv[1], "w").write(str(server.server_address[1]))
server.serve_forever()
PY
python3 "$WORK/standin.py" "$WORK/port" "$WORK/requests.jsonl" "$FAKE/codex-token" &
SERVER_PID=$!
waited=0
while [ ! -s "$WORK/port" ] && [ "$waited" -lt 40 ]; do sleep 0.25; waited=$((waited + 1)); done
PORT=$(cat "$WORK/port")

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
export KEEP_AI_USAGE_HOME=$FAKE
export KEEP_AI_USAGE_CLAUDE_URL=http://127.0.0.1:$PORT/claude
export KEEP_AI_USAGE_CODEX_URL=http://127.0.0.1:$PORT/codex
export KEEP_IA_PERFIL_URL=http://127.0.0.1:$PORT/profile
export KEEP_IA_OPENROUTER_URL=http://127.0.0.1:$PORT/or
export KEEP_IA_PTAX_URL=http://127.0.0.1:$PORT/ptax
# The Keychain the core reads Claude Code's own login from: `security` as the
# core calls it, answering out of the made-up home.
# It writes and deletes too (`add-generic-password -U … -X <hex>` on the input of `security -i`, as the core keeps
# the password for the AI).
cat >"$WORK/security" <<'SH'
#!/bin/sh
OP="$1"; S=; X=
if [ "$OP" = -i ]; then
    IFS= read -r L; OP=${L%% *}
    S=$(printf %s "$L" | sed -n 's/.* -s "\([^"]*\)".*/\1/p'); X=$(printf %s "$L" | sed -n 's/.* -X "\([0-9a-fA-F]*\)".*/\1/p')
else
    while [ $# -gt 0 ]; do case "$1" in -s) shift; S="$1";; -X) shift; X="$1";; esac; shift; done
fi
F="$KEEP_AI_USAGE_HOME/chaveiro/$S"
[ "$OP" = add-generic-password ] && { printf %s "$X" | xxd -r -p >"$F"; exit 0; }
[ -f "$F" ] || exit 44
[ "$OP" = delete-generic-password ] && { rm -f "$F"; exit 0; }
cat "$F"
SH
chmod +x "$WORK/security"
export KEEP_IA_SECURITY=$WORK/security
# The authority of the stand-in SMTP server's certificate (the e-mail accounts, below): the core takes it only in a
# made-up home.
export KEEP_IA_TESTE_EMAIL_CA=$WORK/smtp/ca.pem
# The core, the real one in the bundle, reached through a stand-in that logs
# what it is asked and plays it where the test needs it slow, refusing or
# opening a login; its logins' tabs open in this daemon.
mkdir -p "$WORK/ia"
cp tools/ia-test/fake-keep-ia.py "$WORK/fake-keep-ia.py"
chmod +x "$WORK/fake-keep-ia.py"
export KEEP_IA_BIN=$WORK/fake-keep-ia.py
export FAKE_IA_DIR=$WORK/ia
export FAKE_IA_KEEP=$KEEP
export FAKE_IA_CORE=$KEEP
# The memory the queue reads, from a file: roomy, until the queue's own line is looked at.
export KEEP_MEMORIA_TESTE=$WORK/memoria.json
echo '{"totalMb":8192,"disponivelMb":4000,"pressao":1}' >"$KEEP_MEMORIA_TESTE"
mkdir -p "$KEEP_STATE_DIR"
# Unfolded, as the checks below read it: a run cut short while it was folded
# would otherwise leave the next one reading the other form.
defaults write dev.luhw.keep.dev usageFooterFolded -bool false 2>/dev/null
defaults delete dev.luhw.keep.dev skillsFooterExpanded 2>/dev/null
require_scratch_socket
rm -f "$SOCKET"

"$APP/Contents/Resources/keepd" >>"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
waited=0
while [ ! -S "$SOCKET" ] && [ "$waited" -lt 20 ]; do sleep 0.25; waited=$((waited + 1)); done

stop_app
: >"$WORK/app.log"
KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!
waited=0
while ! grep -aqE "usage +uso devidas: " "$WORK/app.log" && [ "$waited" -lt 120 ]; do
    sleep 0.25; waited=$((waited + 1))
done
place_on_screen
sleep 2
"$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null

say ""
say "every account, one line per login"
check "the footer is there" yes "$(has "Consumo de IA")"
check "the active account, by its place in the order" "1 · Claude" "$(heading claude:principal)"
check "its duplicate slot and its global login are not more accounts" no "$(shown usage-heading-claude:assinaturas)"
check "the account whose access lapsed" yes "$(shown usage-heading-claude:reserva)"
check "the account the service is holding back" yes "$(shown usage-heading-claude:limitada)"
check "the Codex login, its only one: principal" yes "$(shown usage-heading-gpt:principal)"
check "each account's address is written out" yes "$(has "um@exemplo.com")"
check "the lapsed account's address too" yes "$(has "dois@exemplo.com")"
check "and the Codex one" yes "$(has "jose@exemplo.com")"

say ""
say "the bars carry what the services answered"
# Each bar says the account by the name the tabs know it by: IA·1 is the principal, IA·4 the Codex login.
check "Claude's five-hour window" yes "$(has "IA·1 · Claude 5h 17% reinicia em 4h10")"
check "Claude's weekly window" yes "$(has "IA·1 · Claude 7d 88% reinicia em 1d13h")"
check "Claude's weekly window for one model" yes "$(has "IA·1 · Claude Fable 32%")"
check "Codex's weekly window" yes "$(has "IA·4 · GPT 7d 2% reinicia em 6d")"
check "a lapsed access says so instead of a figure" yes "$(has "acesso vencido")"
check "a 'too many requests' says so" yes "$(has "consultas demais (HTTP 429)")"
check "and neither shows a made-up bar" "no no" "$(has "IA·2 · Claude 5h") $(has "IA·3 · Claude 5h")"

say ""
say "what was asked, and how"
asked() { python3 -c 'import json,sys; print(" ".join(sorted({r["token"] for r in map(json.loads, open(sys.argv[1])) if not r["path"].startswith(("/or/", "/ptax/"))})))' "$WORK/requests.jsonl"; }
check "each live login was asked once per round, the lapsed one never" "codex tok-429 tok-principal" "$(asked)"
check "with the fresher token of the duplicate pair" no "$(grep -qF tok-principal-velho "$WORK/requests.jsonl" && echo yes || echo no)"
check "Claude asked with a CLI's user agent" yes "$(grep -F '"token": "tok-principal"' "$WORK/requests.jsonl" | grep -qE '"ua": "claude-cli/[0-9.]+ \(external, cli\)"' && echo yes || echo no)"
check "Codex asked for its workspace" yes "$(grep -F '"token": "codex"' "$WORK/requests.jsonl" | grep -qF '"account": "ACC"' && echo yes || echo no)"
check "no token in the trace" no "$(grep -qE 'tok-|Bearer|sk-or' "$WORK/app.log" && echo yes || echo no)"

say ""
say "the Jev's credit"
# The Jev's reading can land a moment after the accounts': its block is waited for.
for _ in $(seq 1 50); do
    [ "$(shown usage-jev-spending)" = yes ] && break
    sleep 0.2
    "$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null
done
check "the Jev title says only Jev" Jev "$(heading jev)"
check "OpenRouter is written on the next line, before spending and balance" yes "$(
    j=$(mid_y usage-heading-jev); o=$(mid_y usage-provider-jev); g=$(mid_y usage-jev-spending); b=$(mid_y usage-jev-balance)
    [ "$("$AXPRESS" "$APP_NAME" value usage-provider-jev 2>/dev/null)" = OpenRouter ] &&
        [ -n "$j" ] && [ -n "$o" ] && [ -n "$g" ] && [ -n "$b" ] &&
        [ "$j" -lt "$o" ] && [ "$o" -lt "$g" ] && [ "$g" -lt "$b" ] && echo yes || echo no
)"
# In reais (pedido de 27/11/2026): the dollars × the PTAX of 5 × 1,02 (spread) × 1,035 (IOF) = × 5,2785.
check "the footer uses only the last 30 days of this Keep's book" yes "$(has "Gasto em 30 dias: R\$ 1,29")"
check "the lifetime key spend is no longer a counter" no "$(has "Jev gasto:")"
check "the account's balance: ten bought, a little spent, in reais" yes "$(has "Jev saldo: restam R\$ 52,66")"
check "the account's spending nowhere: not 0,13" no "$(grep -F "Jev" "$WORK/ax.txt" | grep -qF "R\$ 0,13" && echo yes || echo no)"
check "no counter of the account's or the key's of before" "no no" "$(has "Jev conta:") $(has "Jev chave:")"
check "the PTAX asked of the stand-in, not of the Banco Central" yes \
    "$(grep -qF '"path": "/ptax/CotacaoDolarPeriodo(' "$WORK/requests.jsonl" && echo yes || echo no)"
check "the credit was asked with the key from the Keychain, on both routes" "/or/credits /or/key" \
    "$(python3 -c 'import json,sys; print(" ".join(sorted({r["path"] for r in map(json.loads, open(sys.argv[1])) if r["token"] == "sk-or-do-teste"})))' "$WORK/requests.jsonl")"
check "and the key went to no other service" no \
    "$(python3 -c 'import json,sys; print("yes" if any(r["token"] == "sk-or-do-teste" and not r["path"].startswith("/or/") for r in map(json.loads, open(sys.argv[1]))) else "no")' "$WORK/requests.jsonl")"

right_x() { frame "$1" | awk '{ print int($1 + $3 + 0.5) }'; }
left_x() { frame "$1" | awk '{ print int($1 + 0.5) }'; }
jev_amounts_aligned() {
    [ -n "$(width usage-jev-balance)" ] && [ -n "$(width usage-jev-spending)" ] &&
        [ "$(width usage-jev-balance)" != "$(width usage-jev-spending)" ] &&
        [ "$(near "$(right_x usage-jev-balance)" "$(right_x usage-jev-spending)")" = yes ] && echo yes || echo no
}
check "Saldo and Pôr Crédito surround the balance, in that order" yes "$(
    [ "$("$AXPRESS" "$APP_NAME" value usage-jev-balance-label 2>/dev/null)" = Saldo ] &&
        [ "$(shown "Pôr Crédito")" = yes ] &&
        [ "$(right_x usage-jev-balance-label)" -lt "$(mid_x usage-jev-balance)" ] &&
        [ "$(right_x usage-jev-balance)" -lt "$(left_x usage-jev-credit)" ] &&
        [ "$(near "$(mid_y usage-jev-balance)" "$(mid_y usage-jev-credit)")" = yes ] &&
        [ "$(near "$(left_x usage-jev-credit)" "$(( $(right_x usage-jev-balance) + 5 ))")" = yes ] && echo yes || echo no
)"
check "the different amounts share the same right edge" yes "$(jev_amounts_aligned)"
before_zoom=$(width usage-jev-balance)
"$AXPRESS" "$APP_NAME" press keep.zoom.in >/dev/null 2>&1
enlarged=no
for _ in $(seq 1 25); do
    after_zoom=$(width usage-jev-balance)
    if [ -n "$after_zoom" ] && [ -n "$before_zoom" ] && [ "$after_zoom" -gt "$before_zoom" ]; then enlarged=yes; break; fi
    sleep 0.2
done
check "the values still align with a larger font" "yes yes" "$enlarged $(jev_amounts_aligned)"
"$AXPRESS" "$APP_NAME" press keep.zoom.reset >/dev/null 2>&1
sleep 1

say ""
say "the service of each account, with the Jev's switch in the accounts' column"
"$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null
check "Claude's accounts wear Claude's mark" yes "$([ -n "$(frame usage-engine-claude:principal)" ] && echo yes || echo no)"
check "and the Codex one Codex's" yes "$([ -n "$(frame usage-engine-gpt:principal)" ] && echo yes || echo no)"
check "said aloud as the service" "yes yes" \
    "$(grep -qx "Claude" "$WORK/ax.txt" && echo yes || echo no) $(grep -qx "GPT" "$WORK/ax.txt" && echo yes || echo no)"
check "Skills has its own header" yes "$(shown usage-skills)"
switch_x() { frame "$1" | awk '{ print $1 }'; }
jev_switch_column() {
    local account
    account=$(switch_x usage-switch-claude:principal)
    [ -n "$account" ] && [ "$(switch_x usage-switch-jev)" = "$account" ] && echo yes || echo no
}
jev_switch_on_spend() {
    [ "$(jev_switch_column)" = yes ] &&
        [ "$(near "$(mid_y usage-jev-spending)" "$(mid_y usage-switch-jev)")" = yes ] &&
        [ "$(mid_x usage-jev-spending)" -lt "$(mid_x usage-switch-jev)" ] && echo yes || echo no
}
check "the Jev switch is to the right of the expense, in the accounts' column" yes "$(jev_switch_on_spend)"
check "the labelled trash is beside OpenRouter, not on the title row" yes "$(
    [ "$(shown "Apagar a chave do OpenRouter")" = yes ] &&
        [ "$(near "$(mid_y usage-provider-jev)" "$(mid_y usage-remove-openrouter)")" = yes ] &&
        [ "$(mid_x usage-provider-jev)" -lt "$(mid_x usage-remove-openrouter)" ] && echo yes || echo no
)"
# Disabling the routing does not disable the connected account's counters.
touch "$FAKE/.claude/jev/desligado"
check "disabled Jev still shows its counters" "yes yes" "$(has "Gasto em 30 dias:") $(has "Jev saldo:")"

say ""
say "each Claude account's Fable switch, beside its Fable bar"
fable_value() { "$AXPRESS" "$APP_NAME" value usage-fable-switch-claude:principal 2>/dev/null; }
until_fable() {  # until_fable <ligado|desligado>: the switch's word, once it says it (8 s at most)
    local waited=0 want=1
    [ "$1" = desligado ] && want=0
    while [ "$(fable_value)" != "$want" ] && [ "$(fable_value)" != "$1" ] && [ "$waited" -lt 32 ]; do
        sleep 0.25; waited=$((waited + 1))
    done
    case "$(fable_value)" in 1|ligado) echo ligado ;; 0|desligado) echo desligado ;; *) echo "?" ;; esac
}
sem_fable() { cat "$FAKE/.keep-ia-estado/contas-sem-fable.json" 2>/dev/null; }
# The switch says the click at once (0.3.130) and the core writes a moment later: what it keeps, once it keeps that
# (8 s at most).
until_sem_fable() {
    local waited=0
    while [ "$(sem_fable)" != "$1" ] && [ "$waited" -lt 32 ]; do sleep 0.25; waited=$((waited + 1)); done
    sem_fable
}
check "the Claude account's Fable switch, on" ligado "$(until_fable ligado)"
check "in the column of the account's own switch" yes \
    "$(near "$(mid_x usage-fable-switch-claude:principal)" "$(mid_x usage-switch-claude:principal)")"
check "the same size as it" yes "$(near "$(width usage-fable-switch-claude:principal)" "$(width usage-switch-claude:principal)")"
check "on the Fable bar's line" yes \
    "$(near "$(mid_y usage-fable-switch-claude:principal)" "$(mid_y usage-bar-claude:principal-Fable)")"
check "the bars still one length" yes \
    "$(near "$(width usage-bar-claude:principal-Fable)" "$(width usage-bar-claude:principal-5h)")"
check "the Codex account has none" no "$(shown usage-fable-switch-gpt:principal)"
check "the account's own switch on the line of the bar of all its models" yes \
    "$(near "$(mid_y usage-switch-claude:principal)" "$(mid_y usage-bar-claude:principal-7d)")"
check "the Codex account's too" yes \
    "$(near "$(mid_y usage-switch-gpt:principal)" "$(mid_y usage-bar-gpt:principal-7d)")"
check "the bars of every account one length" yes \
    "$(near "$(width usage-bar-gpt:principal-7d)" "$(width usage-bar-claude:principal-7d)")"
"$AXPRESS" "$APP_NAME" press usage-fable-switch-claude:principal >/dev/null 2>&1
check "pressed, it says off" desligado "$(until_fable desligado)"
check "and the core keeps the account without Fable" '["claude:principal"]' "$(until_sem_fable '["claude:principal"]')"
check "the account's own switch stays on" yes \
    "$(case "$("$AXPRESS" "$APP_NAME" value usage-switch-claude:principal 2>/dev/null)" in 1|ligada) echo yes ;; *) echo no ;; esac)"
"$AXPRESS" "$APP_NAME" press usage-fable-switch-claude:principal >/dev/null 2>&1
check "pressed again, it says on" ligado "$(until_fable ligado)"
check "and the core has it back" '[]' "$(until_sem_fable '[]')"
# Off and straight back on, with the core slow to answer (05/12/2026: seen saying "desligado" for seconds after it was
# turned on): the first answer lands after the second press, and the core is read again in between. The switch says
# what was pressed last, all the way through, and the core ends with it.
echo 1.5 >"$WORK/ia/lento"
"$AXPRESS" "$APP_NAME" press usage-fable-switch-claude:principal >/dev/null 2>&1
sleep 0.3
"$AXPRESS" "$APP_NAME" press usage-fable-switch-claude:principal >/dev/null 2>&1
said_off=$(for _ in $(seq 1 40); do fable_value; echo; sleep 0.1; done | grep -cxE "0|desligado")
rm -f "$WORK/ia/lento"
check "off and straight back on, the core slow: it never says off again" 0 "$said_off"
check "and the core ends with it on" '[]' "$(sem_fable)"

say ""
say "the order of priority, with the kit's helper"
line_of() { grep -nF -- "$1" "$WORK/ax.txt" | head -1 | cut -d: -f1; }
first_of() {  # first_of <a> <b>: whichever of the two lines comes first
    local a b
    a=$(line_of "$1"); b=$(line_of "$2")
    if [ -n "$a" ] && { [ -z "$b" ] || [ "$a" -lt "$b" ]; }; then echo "$1"
    elif [ -n "$b" ]; then echo "$2"
    else echo none; fi
}
ax() { "$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null; }
until_text() {  # until_text <text> <tenths>
    local tries=$2
    while [ "$tries" -gt 0 ]; do
        ax
        [ "$(has "$1")" = yes ] && { echo yes; return; }
        sleep 0.1
        tries=$((tries - 1))
    done
    echo no
}
# The same, but looked for only until a moment on the clock ($SECONDS): for
# what must happen before something else would do it anyway.
until_text_by() {  # until_text_by <text> <deadline, in $SECONDS>
    while [ "$SECONDS" -lt "$2" ]; do
        ax
        [ "$(has "$1")" = yes ] && { echo yes; return; }
        sleep 0.1
    done
    echo no
}
calls() { python3 -c 'import json,sys
try:
    for l in open(sys.argv[1]): print(" ".join(json.loads(l)["argv"]))
except FileNotFoundError: pass' "$WORK/ia/calls.jsonl"; }
ordem() { tr '\n' ' ' <"$FAKE/.claude/contas/.ordem" 2>/dev/null | sed 's/ $//'; }
ax
check "each account carries its place in the order" "1 · Claude" "$(heading claude:principal)"
check "the rest where they always were: the one the tabs run on, then by name, Claude before GPT" \
    "2 · Claude|3 · Claude|4 · GPT" "$(heading claude:limitada)|$(heading claude:reserva)|$(heading gpt:principal)"
check "the first can go down" yes "$(shown usage-down-claude:principal)"
check "but not up" no "$(shown usage-up-claude:principal)"
check "the last can go up" yes "$(shown usage-up-gpt:principal)"
check "but not down" no "$(shown usage-down-gpt:principal)"
check "the arrows say the account the tabs' way" yes "$(has "Descer IA·1 · Claude")"
check "and there is a way to sign in to another account" yes "$(has "Entrar em outra conta")"

# The kit takes five seconds to answer: the screen does not wait for it.
echo 5 >"$WORK/ia/lento"
"$AXPRESS" "$APP_NAME" press usage-down-claude:principal
sleep 0.5
check "down: the order changes on screen at once, the kit still at it" "1 · Claude" "$(heading claude:limitada)"
check "and the one moved says its new place" "2 · Claude" "$(heading claude:principal)"
check "the core is asked to move it, by its key" "ordem mover claude:principal baixo --por=setas --json" "$(calls | tail -1)"
check "as the app's keep: ia first" yes \
    "$(grep -qF '"grupo": "ia"' "$WORK/ia/calls.jsonl" && echo yes || echo no)"
check "and told which daemon the app is on" yes \
    "$(grep -qF "\"socket\": \"$SOCKET\"" "$WORK/ia/calls.jsonl" && echo yes || echo no)"
check "and which home it reads" yes \
    "$(grep -qF "\"casa\": \"$FAKE\"" "$WORK/ia/calls.jsonl" && echo yes || echo no)"
# Meanwhile a file the footer watches changes — the account in use written
# again — and the accounts are read afresh, the old order with them.
echo principal >"$VAULT/.ativa"
sleep 3
check "a read of the files before the kit wrote does not put the old order back" "1 · Claude" "$(heading claude:limitada)"
sleep 2.5
check "the kit wrote the order the screen showed" \
    "claude:limitada claude:principal claude:reserva gpt:principal" "$(ordem)"
# Past the ten seconds the order is held against the files: what is shown then
# is what the files say.
sleep 5
check "and after the hold the screen reads it from the file the same" "1 · Claude" "$(heading claude:limitada)"

# Now the kit says no, two seconds later.
echo 2 >"$WORK/ia/lento"
touch "$WORK/ia/falha"
"$AXPRESS" "$APP_NAME" press usage-up-claude:principal
pressed=$SECONDS
sleep 0.5
check "up, and the kit will refuse: shown at once all the same" "1 · Claude" "$(heading claude:principal)"
# Taken back when the refusal lands, two seconds after the press — not when
# the hold on the order shown runs out, ten seconds after it.
check "refused: taken back" "1 · Claude" "$(until_heading claude:limitada "1 · Claude" $((pressed + 7)))"
check "and said, in the core's words" yes \
    "$(until_text "Não deu para mudar a ordem: falha simulada do keep ia" 20)"
check "the order the kit has is untouched" \
    "claude:limitada claude:principal claude:reserva gpt:principal" "$(ordem)"
rm -f "$WORK/ia/falha" "$WORK/ia/lento"

say ""
say "each reading says how old it is, and what the core learns shows at once (pedido de 10/12/2026)"
ax
# Without its age beside the title (pedido de 22/12/2026: "agora" não serve): the RAM, and the queue's reading on its line.
check "the RAM in use, without its age" yes \
    "$(grep -qE '^Memória RAM em uso: [0-9]+,[0-9] GB / [0-9]+,[0-9] GB(;|$)' "$WORK/ax.txt" && ! grep -q 'lida agora' "$WORK/ax.txt" && echo yes || echo no)"
# Under the bar, what the queue reads and what waits on it (pedido de 11/12/2026: "muita RAM" on the bar while the
# queue held the requests back): the kernel's pressure, the swap in use, and a request that waits for it (22/12: without
# the free memory nor the swap's total; only critical pressure holds a request).
echo '{"totalMb":8192,"disponivelMb":3000,"pressao":4,"swapUsadoMb":1843,"swapTotalMb":2048}' >"$KEEP_MEMORIA_TESTE"
QUEUED_WS=$("$KEEP" ls --json 2>/dev/null | python3 -c 'import json, sys; print(json.load(sys.stdin)["abas"][0]["workspace"])')
KEEP_RESTAURO_ESTADO=$KEEP_STATE_DIR/restauro "$KEEP" nova --workspace "$QUEUED_WS" --pasta "$WORK" \
    --nome "Espera memória" --pedido "teste" >/dev/null 2>&1
check "the queue's line: pressure, swap in use, and the one waiting with why" yes \
    "$(until_text "Fila de memória: pressão crítica · swap 1,8 GB; 1 na fila: pressão de memória crítica" 150)"
rm -f "$KEEP_STATE_DIR/restauro/fila.json"
echo '{"totalMb":8192,"disponivelMb":4000,"pressao":1}' >"$KEEP_MEMORIA_TESTE"
check "an account's figures say how old they are" yes "$(grep -qE 'medido (agora|há [0-9]+ (s|min))' "$WORK/ax.txt" && echo yes || echo no)"
# A reading another round wrote — the sync's, a `keep ia uso` in a terminal — is on screen within a glance, not at
# this app's next round, a minute on: the weekly 88% of the principal becomes 97% in the core's file.
python3 - "$FAKE/.keep-ia-estado/uso.json" <<'PY'
import json, os, sys
path = sys.argv[1]
cache = json.load(open(path))
hits = 0
for record in cache["contas"].values():
    for window in (record.get("reading") or {}).get("windows", []):
        if window["label"] == "7d" and window["percent"] == 88:
            window["percent"] = 97
            hits += 1
assert hits == 1, hits
json.dump(cache, open(path + ".teste", "w"))
os.replace(path + ".teste", path)
PY
check "a reading the core wrote shows within four seconds" yes "$(until_text "Claude 7d 97%" 40)"
# Two clicks in a row are both asked of the core, the second not dropped by the app: the core keeps its own 15 s,
# and each account says how old what it gave is.
clicks() { grep -acE "usage +uso agora: " "$WORK/app.log"; }
until_clicks() {  # until_clicks <count> <tenths>
    local tries=$2
    while [ "$(clicks)" -lt "$1" ] && [ "$tries" -gt 0 ]; do sleep 0.1; tries=$((tries - 1)); done
    clicks
}
asked_before=$(clicks)
"$AXPRESS" "$APP_NAME" press "Medir agora"
check "a click is asked of the core" $((asked_before + 1)) "$(until_clicks $((asked_before + 1)) 150)"
"$AXPRESS" "$APP_NAME" press "Medir agora"
check "and one right after it too" $((asked_before + 2)) "$(until_clicks $((asked_before + 2)) 150)"
check "the click measured again: the figure is the service's" yes "$(until_text "Claude 7d 88%" 40)"
# A click with the services slow says it is measuring until the answer lands.
sleep 16
touch "$WORK/slow"
"$AXPRESS" "$APP_NAME" press "Medir agora"
check "and while it measures, says so" yes "$(until_shown usage-measuring $((SECONDS + 3)))"
until_clicks $((asked_before + 3)) 200 >/dev/null
rm -f "$WORK/slow"
sleep 0.5
check "and stops saying it when the answer lands" no "$(shown usage-measuring)"
# The core's 15 s between clicks run out, so the next section's click measures.
sleep 16

say ""
say "signing in to another account"
# A round of readings set out now, and kept in flight past the login: when it
# lands it must not take away an account it had not heard of.
touch "$WORK/slow"
slow_rounds=$(grep -acE "usage +uso agora: [0-9]{4,}ms" "$WORK/app.log")
"$AXPRESS" "$APP_NAME" press "Medir agora"
sleep 0.5
"$AXPRESS" "$APP_NAME" open "Entrar em outra conta"
check "+ offers a login to either service, and the Jev's connection apart" \
    "$(printf '\t1\tEntrar em outra conta do Claude…\n\t1\tEntrar em outra conta do GPT…\n---\n\t1\tReconectar o Jev ao OpenRouter…')" \
    "$("$AXPRESS" "$APP_NAME" items)"
"$AXPRESS" "$APP_NAME" pick "Entrar em outra conta do GPT…"
sleep 1
check "the core is asked for a GPT login in this window's workspace" \
    "entrar gpt --ws=$HOME_WS --json" "$(calls | tail -1)"
check "the login's account shows up within five seconds" yes "$(until_shown usage-heading-gpt:nova $((SECONDS + 5)))"
check "at the end of the order" "5 · GPT" "$(heading gpt:nova)"
# The round lands when its slowest answer does: six seconds on (the limited
# account is not asked again before its Retry-After).
waited=0
while [ "$(grep -acE "usage +uso agora: [0-9]{4,}ms" "$WORK/app.log")" -le "$slow_rounds" ] && [ "$waited" -lt 60 ]; do
    sleep 0.25; waited=$((waited + 1))
done
rm -f "$WORK/slow"
sleep 1
ax
check "a round of readings that set out before it landed without taking it away" yes "$(shown usage-heading-gpt:nova)"
login_tab=$(grep -aoE "login in $HOME_WS/[0-9]+" "$WORK/app.log" | tail -1 | sed 's#.*/##')
check "and the tab the login is in is the one shown" yes \
    "$([ -n "$login_tab" ] && grep -aqE "switch +→ $HOME_WS/$login_tab " "$WORK/app.log" && echo yes || echo no)"

say ""
say "folded"
"$AXPRESS" "$APP_NAME" press "Consumo de IA"
sleep 1
ax
check "one line an account, and the arrows still beside each" "yes yes yes" \
    "$(shown usage-up-gpt:nova) $(shown usage-down-claude:limitada) $(shown usage-up-claude:reserva)"
check "folded for real: no bars" "no no" "$(has "· Claude 5h") $(has "· Claude 7d")"
# Folded, only the 5h and the weekly, never Fable's window (pedido de 22/12/2026: the row showed "5h · Fable").
check "folded, the 5h and the weekly, without Fable" "yes no" "$(has " 17% · 88%") $(has " 17% · 32%")"
check "folded, no bin: it is the open footer's" "no no no" \
    "$(shown usage-remove-claude:principal) $(shown usage-remove-claude:reserva) $(shown usage-remove-gpt:nova)"
check "folded, the Jev title and 30-day figure share one line with the switch" yes "$(
    title_y=$(mid_y usage-heading-jev); spend_y=$(mid_y usage-jev-compact-spending); switch_y=$(mid_y usage-switch-jev)
    [ "$(heading jev)" = "Jev · OpenRouter" ] && [ "$(has "Gasto em 30 dias: R\$ 1,29")" = yes ] &&
        [ "$(near "$title_y" "$spend_y")" = yes ] && [ "$(near "$spend_y" "$switch_y")" = yes ] &&
        [ "$(jev_switch_column)" = yes ] &&
        [ "$(mid_x usage-heading-jev)" -lt "$(mid_x usage-jev-compact-spending)" ] &&
        [ "$(mid_x usage-jev-compact-spending)" -lt "$(mid_x usage-switch-jev)" ] && echo yes || echo no
)"
check "folded, no provider row, trash, spending bar, balance or credit button" "no no no no no" \
    "$(shown usage-provider-jev) $(shown usage-remove-openrouter) $(shown usage-jev-spending) $(shown usage-jev-balance) $(shown usage-jev-credit)"
check "the connected Jev still says off when folded" yes "$(
    case "$("$AXPRESS" "$APP_NAME" value usage-switch-jev 2>/dev/null)" in 0|desligado) echo yes ;; *) echo no ;; esac
)"
# Folded, an old reading kept through a failure is not shown as new (pedido de 10/12/2026): the principal's measured
# an hour ago, the service holding it back past this section; its line says how old, and why, the fresh ones do not.
cp "$FAKE/.keep-ia-estado/uso.json" "$WORK/uso.antes.json"
python3 - "$FAKE/.keep-ia-estado/uso.json" <<'PY'
import json, os, sys, time
path = sys.argv[1]
cache = json.load(open(path))
hits = 0
for record in cache["contas"].values():
    if any(w["label"] == "7d" and w["percent"] == 88 for w in (record.get("reading") or {}).get("windows", [])):
        record.update(measuredAt=time.time() - 3700, problem="consultas demais (HTTP 429); tenta de novo às 23:59",
                      pausaAte=time.time() + 600, pausaFirme=True)
        hits += 1
assert hits == 1, hits
json.dump(cache, open(path + ".teste", "w"))
os.replace(path + ".teste", path)
PY
check "folded, an old reading says its age beside its figures" yes "$(until_shown usage-age-claude:principal $((SECONDS + 5)))"
ax
check "and how old it is" yes "$(grep -qx "há 1h" "$WORK/ax.txt" && echo yes || echo no)"
check "and why it is old, to the accessibility tree" yes \
    "$(grep -qE '^Claude um [0-9]+% · [0-9]+%, Medido há 1h, consultas demais \(HTTP 429\)' "$WORK/ax.txt" && echo yes || echo no)"
check "a fresh reading needs no age beside it" no "$(shown usage-age-gpt:principal)"
cp "$WORK/uso.antes.json" "$WORK/uso.volta.json"
mv "$WORK/uso.volta.json" "$FAKE/.keep-ia-estado/uso.json"
check "and the reading back, the age goes" no "$(sleep 4; shown usage-age-claude:principal)"
rm -f "$FAKE/.claude/jev/desligado"
"$AXPRESS" "$APP_NAME" press "Consumo de IA"
sleep 1
# The refusal's word is said for a few seconds and then goes, and the footer
# is measured below without it.
gone=no
for _ in $(seq 1 150); do
    ax
    [ "$(has "Não deu para mudar a ordem")" = no ] && { gone=yes; break; }
    sleep 0.1
done
check "the refusal's word goes away by itself" yes "$gone"

say ""
say "the yellow warnings, and the × that puts each away"
# The word of a refusal, again: its × takes it now, not in twelve seconds.
touch "$WORK/ia/falha"
"$AXPRESS" "$APP_NAME" press usage-up-claude:principal
check "a refusal said again" yes "$(until_text "Não deu para mudar a ordem: falha simulada do keep ia" 60)"
rm -f "$WORK/ia/falha"
check "beside it, an × named for what it does" "yes yes" "$(shown usage-dismiss-notice) $(has "Dispensar aviso")"
on_first_line() {  # on_first_line <×> <words>: yes if the × stands right of the words, by their first line
    local words
    words=$(frame "$2")
    frame "$1" | awk -v w="$words" '{ split(w, f, " ")
        print ($1 >= f[1] + f[3] - 1 && $2 + $4 / 2 >= f[2] && $2 + $4 / 2 <= f[2] + 24) ? "yes" : "no" }'
}
check "the × at the right of the warning's first line" yes "$(on_first_line usage-dismiss-notice usage-notice)"
asked=$(calls | wc -l)
"$AXPRESS" "$APP_NAME" press usage-dismiss-notice
check "pressed, the refusal's word goes at once" no "$(sleep 0.5; ax; has "Não deu para mudar a ordem")"
check "and its × with it" no "$(shown usage-dismiss-notice)"

# The core's warning of tabs moved without being asked, said every round for an hour (`keep ia sincronizar`).
rounds() { cat "$WORK/ia/reads.jsonl" 2>/dev/null | grep -c '"sincronizar"'; }
next_round() {  # next_round: wait for a round of the core after this moment, and a moment for its answer
    local before deadline=$((SECONDS + 45))
    before=$(rounds)
    while [ "$(rounds)" -le "$before" ] && [ "$SECONDS" -lt "$deadline" ]; do sleep 0.25; done
    sleep 1
    ax
}
WARNING="1 aba saiu da IA·2 para a IA·1 sem pedido seu: a fila de prioridade foi reordenada. Para desfazer: suba a IA·2."
printf '{"aviso": "%s", "aviso_ate": 1796440000.5}\n' "$WARNING" >"$WORK/ia/aviso.json"
check "the core's warning of tabs moved without being asked shows" yes "$(until_text_by "$WARNING" $((SECONDS + 45)))"
check "with its own ×, at the right of its first line" "yes yes" \
    "$(shown usage-dismiss-account-warning) $(on_first_line usage-dismiss-account-warning usage-account-warning)"
"$AXPRESS" "$APP_NAME" press usage-dismiss-account-warning
check "pressed, the warning goes" no "$(sleep 0.5; ax; has "$WARNING")"
check "the × asks nothing of the core: it hides words, the tabs stay where they are" "$asked" "$(calls | wc -l)"
next_round
check "and the core's next round, the same episode, does not bring it back" no "$(has "$WARNING")"
check "nor its ×" no "$(shown usage-dismiss-account-warning)"
check "the trace says it was put away, never its words" "yes no" \
    "$(grep -aqF "aviso de troca de conta dispensado" "$WORK/app.log" && echo yes || echo no) \
$(grep -aqF "sem pedido seu" "$WORK/app.log" && echo yes || echo no)"
# The same words, from another episode (another move, after the first was resolved): back.
printf '{"aviso": "%s", "aviso_ate": 1796447200.5}\n' "$WARNING" >"$WORK/ia/aviso.json"
next_round
check "a new episode of the same words shows again" yes "$(has "$WARNING")"
OTHER="1 aba saiu da IA·1 para a IA·3 sem pedido seu: a IA·1 passou do teto de 80% da semana."
"$AXPRESS" "$APP_NAME" press usage-dismiss-account-warning
printf '{"aviso": "%s", "aviso_ate": 1796447300.5}\n' "$OTHER" >"$WORK/ia/aviso.json"
next_round
check "another account and another reason show again" "yes no" "$(has "$OTHER") $(has "$WARNING")"
rm -f "$WORK/ia/aviso.json"
next_round
check "the core with nothing to say: no warning, no ×" "no no" "$(has "$OTHER") $(shown usage-dismiss-account-warning)"

say ""
say "under the list, and on the floor"
order=$(awk -v ws="$HOME_WS" '$0 ~ "^" ws && !w { w = NR } /^Consumo de IA/ && !f { f = NR } END { print (w && f && w < f) ? "yes" : "no" }' "$WORK/ax.txt")
check "the footer comes after the workspaces" yes "$order"
read -r before bottom <<<"$("$AXPOS" "$APP_NAME" "Consumo de IA")"
for i in $(seq 1 30); do "$KEEP" new "Espaco$i" >/dev/null 2>&1; done
sleep 4
# The app can still be busy with thirty new rows, and a question put to it
# meanwhile goes unanswered: asked again for a few seconds.
after=""
for _ in 1 2 3 4 5; do
    read -r after bottom_after <<<"$("$AXPOS" "$APP_NAME" "Consumo de IA")"
    [ -n "$after" ] && break
    sleep 1
done
check "thirty more workspaces do not move it" "$before" "$after"
check "and it is still in the window" yes "$([ "$after" -gt 0 ] && [ "$after" -lt "$bottom_after" ] && echo yes || echo no)"

say ""
say "the Jev's key without a ceiling"
touch "$WORK/jev-sem-teto"
sleep 15
"$AXPRESS" "$APP_NAME" press "Medir agora"
ax
check "a changed key ceiling or key spend does not replace the 30-day figure" yes "$(has "Gasto em 30 dias: R\$ 1,29")"
check "and the account's balance still under it" yes "$(has "Jev saldo: restam R\$ 52,66")"
check "the account's spending nowhere" no "$(grep -F "Jev" "$WORK/ax.txt" | grep -qF "R\$ 0,13" && echo yes || echo no)"
rm -f "$WORK/jev-sem-teto"

say ""
say "connecting the Jev from the +"
"$AXPRESS" "$APP_NAME" open "Entrar em outra conta"
"$AXPRESS" "$APP_NAME" pick "Reconectar o Jev ao OpenRouter…"
sleep 1
check "the core is asked for the OpenRouter login in this window's workspace" \
    "entrar openrouter --ws=$HOME_WS --json" "$(calls | tail -1)"

say ""
say "the Jev is disconnected only after confirmation"
# The same command the app sends, refused when it comes from an AI tab.
blocked=$(KEEP_WORKSPACE=scratch KEEP_IA_HOME="$FAKE" "$KEEP" ia jev desconectar --confirmar --json)
check "an AI tab cannot disconnect OpenRouter" pessoa "$(python3 -c 'import json,sys; print(json.load(sys.stdin)["motivo"])' <<< "$blocked")"
check "refusal keeps the saved key" yes "$([ -f "$FAKE/chaveiro/openrouter-api-key" ] && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press usage-remove-openrouter
check "the trash asks what it will remove" yes "$(until_text "Apagar a chave do OpenRouter?" 100)"
check "asking has not removed the key" yes "$([ -f "$FAKE/chaveiro/openrouter-api-key" ] && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" button "Cancelar"
check "cancel keeps the figures and saved key" "yes yes" \
    "$(shown usage-jev-spending) $([ -f "$FAKE/chaveiro/openrouter-api-key" ] && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press usage-remove-openrouter
until_text "Apagar a chave do OpenRouter?" 100 >/dev/null
"$AXPRESS" "$APP_NAME" button "Apagar chave"
check "without a key, the installed Jev stays and says it has no key" yes "$(until_text_by "sem chave" $((SECONDS + 15)))"
check "only the saved credential was removed, not the book" "no yes" \
    "$([ -e "$FAKE/chaveiro/openrouter-api-key" ] && echo yes || echo no) $([ -f "$FAKE/.claude/jev/chamadas.jsonl" ] && echo yes || echo no)"
check "the switch stays and figures, credit button and trash go" "yes no no no no" \
    "$(shown usage-switch-jev) $(shown usage-jev-spending) $(shown usage-jev-balance) $(shown usage-jev-credit) $(shown usage-remove-openrouter)"
check "the accounts stay" yes "$(shown usage-switch-claude:principal)"
"$AXPRESS" "$APP_NAME" open "Entrar em outra conta"
check "the + offers a new connection, not reconnecting" yes \
    "$("$AXPRESS" "$APP_NAME" items | grep -qF 'Conectar o Jev ao OpenRouter…' && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" cancel

say ""
say "the sidebar at its narrowest: no workspace name and no account line cut"
LONG="Workspace de nome comprido"
"$KEEP" new "$LONG" >/dev/null 2>&1
stop_app
python3 - "$KEEP_STATE_DIR/sidebar-state.json" <<'PY'
import json, os, sys
state = (json.load(open(sys.argv[1])) if os.path.exists(sys.argv[1])
         else {"0": {"folded": [], "isCollapsed": False, "verticalTabs": False}})
for window in state.values():
    window["width"] = 200
    window["isCollapsed"] = False
json.dump(state, open(sys.argv[1], "w"))
PY
NARROW_LOG=$WORK/app-narrow.log
: >"$NARROW_LOG"
KEEP_TRACE=1 "$BIN" >"$NARROW_LOG" 2>&1 &
APP_PID=$!
waited=0
while ! grep -aqE "usage +uso devidas: " "$NARROW_LOG" && [ "$waited" -lt 120 ]; do
    sleep 0.25; waited=$((waited + 1))
done
place_on_screen
sleep 3
# The restored narrow window can start with the sidebar hidden.
if [ "$(shown "Consumo de IA")" = no ]; then
    "$AXPRESS" "$APP_NAME" press "Toggle Sidebar" >/dev/null 2>&1
fi
# The app's word on its sidebar: "mínimo N (topo T, linhas L), largura W, falta F" — F the most any row is
# still short of being whole.
said() { grep -a "sidebar  *mínimo" "$NARROW_LOG" | tail -1; }
field() { said | sed -E "s/.*$1 (-?[0-9]+).*/\1/"; }
settled() {  # settled: the last word, once it has stopped changing for a second
    local last now
    for _ in $(seq 1 20); do
        last=$(said); sleep 1; now=$(said)
        [ "$now" = "$last" ] && [ -n "$now" ] && return
    done
}
settled
ax
check "the long workspace is there" yes "$(has "$LONG")"
check "asked for 200, the sidebar takes what its rows need, more than its top row" yes \
    "$([ -n "$(field mínimo)" ] && [ "$(field mínimo)" -gt "$(field topo)" ] && echo yes || echo no)"
check "and stands at that minimum" yes "$(near "$(field largura)" "$(field mínimo)")"
check "every name and account line whole (short by $(field falta))" yes "$([ "$(field falta)" -le 0 ] && echo yes || echo no)"
narrow=$(field mínimo)
"$AXPRESS" "$APP_NAME" press "Consumo de IA"
settled
check "folded, still every line whole (short by $(field falta))" yes "$([ "$(field falta)" -le 0 ] && echo yes || echo no)"
if [ -n "${CAPTURA:-}" ]; then
    cat >"$WORK/janela.swift" <<'SWIFT'
import CoreGraphics
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in list where (w[kCGWindowOwnerName as String] as? String) == CommandLine.arguments[1]
    && (w[kCGWindowLayer as String] as? Int) == 0 {
    print(w[kCGWindowNumber as String] as? Int ?? 0)
    break
}
SWIFT
    swiftc -O "$WORK/janela.swift" -o "$WORK/janela" 2>/dev/null \
        && screencapture -x -o -l "$("$WORK/janela" "$APP_NAME")" "$CAPTURA" && say "  captured: $CAPTURA"
fi
# One step: at 120% the long name would need more than the widest the sidebar may be on a small screen.
"$AXPRESS" "$APP_NAME" press keep.zoom.in >/dev/null 2>&1
settled
check "zoomed in, the minimum grows with the text ($narrow → $(field mínimo))" yes \
    "$([ "$(field mínimo)" -gt "$narrow" ] && echo yes || echo no)"
check "and every line is still whole (short by $(field falta))" yes "$([ "$(field falta)" -le 0 ] && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press keep.zoom.reset >/dev/null 2>&1
"$AXPRESS" "$APP_NAME" press "Consumo de IA"
sleep 1

say ""
say "deleting an account, from its bin"
# The account whose access lapsed, a slot of the made-up vault and nothing else: nothing real is there to lose.
check "every account has a bin, beside its address" yes \
    "$(near "$(mid_y usage-remove-claude:reserva)" "$(mid_y usage-email-claude:reserva)")"
check "on the right of it" yes \
    "$([ "$(mid_x usage-remove-claude:reserva)" -gt "$(mid_x usage-email-claude:reserva)" ] && echo yes || echo no)"
check "and not on the name's line, by the arrows" no \
    "$(near "$(mid_y usage-remove-claude:reserva)" "$(mid_y usage-down-claude:reserva)")"
check "said aloud by the account's name" yes "$(has "Excluir IA·3 · Claude")"
"$AXPRESS" "$APP_NAME" press usage-remove-claude:reserva
check "pressed, it asks first, naming the account by its place and address" yes \
    "$(until_text "Excluir a conta IA·3 do Claude (dois@exemplo.com)?" 100)"
check "and saying what leaves this Mac" yes "$(has "a cópia da conta no cofre do kit")"
check "and what stays" yes "$(has "As conversas e as outras contas ficam como estão")"
check "the core was asked what it would do, and only that" "contas excluir claude:reserva --seco --json" \
    "$(calls | grep -F "contas excluir" | tail -1)"
check "return does not answer it: no default button" "" "$("$AXPRESS" "$APP_NAME" default 2>/dev/null)"
"$AXPRESS" "$APP_NAME" button "Cancelar"
sleep 2
ax
check "no: the question goes" no "$(has "Excluir a conta IA·3 do Claude")"
check "and the account stays, with its login" "yes yes" \
    "$(shown usage-heading-claude:reserva) $([ -f "$VAULT/reserva.json" ] && echo yes || echo no)"
check "nothing was deleted" 1 "$(calls | grep -cF "contas excluir")"
"$AXPRESS" "$APP_NAME" press usage-remove-claude:reserva
until_text "Excluir a conta IA·3 do Claude (dois@exemplo.com)?" 100 >/dev/null
"$AXPRESS" "$APP_NAME" button "Excluir Conta"
gone=no
for _ in $(seq 1 200); do
    [ "$(shown usage-heading-claude:reserva)" = no ] && { gone=yes; break; }
    sleep 0.1
done
check "yes: the account leaves the footer" yes "$gone"
check "the core was asked to delete it" "contas excluir claude:reserva --json" "$(calls | grep -F "contas excluir" | tail -1)"
check "its login left the made-up home" no "$([ -f "$VAULT/reserva.json" ] && echo yes || echo no)"
check "and the order" no "$(ordem | grep -qF claude:reserva && echo yes || echo no)"
check "the other accounts and their logins stay" "yes yes yes yes" \
    "$(shown usage-heading-claude:principal) $(shown usage-heading-claude:limitada) $([ -f "$VAULT/principal.json" ] && echo yes || echo no) $([ -f "$FAKE/chaveiro/Claude Code-credentials" ] && echo yes || echo no)"
check "and the footer says what was done" yes "$(until_text "A IA·3 (dois@exemplo.com) saiu do Keep." 50)"

say ""
say "passwords for the AI, from the key at the top of the window"
CHAVEIRO="$FAKE/chaveiro"
mid_y() { frame "$1" | awk '{ print int($2 + $4 / 2 + 0.5) }'; }
check "the key, at the top, in the zoom's row" yes \
    "$([ -n "$(mid_y keep.zoom.in)" ] && [ "$(mid_y automation-senha)" = "$(mid_y keep.zoom.in)" ] && echo yes || echo no)"
ax
check "said aloud" yes "$(has "Senha para a IA")"
# The one password of before the names (0.3.114), left by an older Keep.
printf '{"senha":"antiga"}' >"$CHAVEIRO/Keep: senha para a IA"
printf '{"desde":"04/12 17:30"}' >"$FAKE/.claude/contas/.senha.json"
# What the app says lies under them, without a pointer: the titlebar's empty stretch once took these points for
# itself, and a click there died in it.
for control in automation-senha automation-email pair-cellphone; do
    check "$control is what lies under its own centre" "$control" "$("$AXPRESS" "$APP_NAME" under "$control" 2>/dev/null)"
done
# A real click, through the window server: under the titlebar, the key has to be the one that gets it.
osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" >/dev/null 2>&1
sleep 0.5
"$MOUSEDRAG" click $(frame automation-senha | awk '{ print int($1 + $3 / 2), int($2 + $4 / 2) }')
check "clicked, a sheet asks what the password is for" yes "$(until_text "De que é esta senha" 100)"
check "the one of before, listed as Senha sem nome" yes "$(has "Senha sem nome")"
"$AXPRESS" "$APP_NAME" press "Apagar “Senha sem nome”"
check "Apagar takes it away, and the sheet comes back to say so" yes "$(until_text "“Senha sem nome” foi apagada." 100)"
check "out of the Keychain, the old item too" "no no" \
    "$([ -f "$CHAVEIRO/Keep: senha para a IA" ] && echo yes || echo no) $([ -f "$CHAVEIRO/Keep: senha para a IA (Senha sem nome)" ] && echo yes || echo no)"
check "nothing kept now: nothing listed" no "$(has "Guardadas")"
check "Guardar waits for a name and a password" 0 "$("$AXPRESS" "$APP_NAME" enabled Guardar 2>/dev/null)"
"$AXPRESS" "$APP_NAME" button "Cancelar"
sleep 1
"$AXPRESS" "$APP_NAME" press automation-senha
until_text "De que é esta senha" 100 >/dev/null
sleep 0.5
"$SENDKEY" "$APP_PID" text 'GitHub'
check "a name alone is not enough" 0 "$("$AXPRESS" "$APP_NAME" enabled Guardar 2>/dev/null)"
"$SENDKEY" "$APP_PID" key 48
"$SENDKEY" "$APP_PID" text 'p4ss w0rd'
sleep 0.3
ax
check "the field shows dots, not the password" no "$(has "p4ss w0rd")"
check "Return is Guardar's" Guardar "$("$AXPRESS" "$APP_NAME" default 2>/dev/null)"
check "with both, Guardar can be pressed" 1 "$("$AXPRESS" "$APP_NAME" enabled Guardar 2>/dev/null)"
# The core writes the new item, then the list of names, and only then takes an old item away: what it did is looked
# at once the app has its answer (the trace's "senha: guardar feito"), never as soon as the new item shows up.
saved() { # $1: how many saves the app has had answered by now
    for _ in $(seq 1 100); do
        [ "$(grep -acF "senha: guardar feito" "$NARROW_LOG")" -ge "$1" ] && { echo yes; return; }
        sleep 0.1
    done
    echo no
}
# A Return posted to an app behind others never presses the default button: pressed by accessibility.
"$AXPRESS" "$APP_NAME" button "Guardar"
KEPT="$CHAVEIRO/Keep: senha para a IA (GitHub)"
check "Guardar keeps it, in the Keychain, under its name" "yes yes" \
    "$(saved 1) $([ -f "$KEPT" ] && echo yes || echo no)"
check "the password itself, and nothing else" '{"senha":"p4ss w0rd"}' "$(cat "$KEPT" 2>/dev/null)"
check "the core was asked to keep it, by name" "senha guardar --nome=GitHub --json" "$(calls | grep -F "senha guardar" | tail -1)"
check "never on a command line" no "$(grep -qF "p4ss" "$FAKE_IA_DIR/calls.jsonl" "$FAKE_IA_DIR/reads.jsonl" 2>/dev/null && echo yes || echo no)"
check "and the AI is told its name, not its value" "yes no" \
    "$(grep -qF '"GitHub"' "$FAKE/.claude/contas/.senha.json" && echo yes || echo no) $(grep -qF p4ss "$FAKE/.claude/contas/.senha.json" && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press automation-senha
check "asked again, the kept one is listed" yes "$(until_text "Guardadas" 100)"
check "by name, never its value" "yes no" "$(has "GitHub") $(has "p4ss")"
"$AXPRESS" "$APP_NAME" press "Editar “GitHub”"
sleep 0.3
check "Editar puts its name in the field" GitHub "$("$AXPRESS" "$APP_NAME" value "De que é esta senha" 2>/dev/null)"
check "and an empty password keeps the one kept" 1 "$("$AXPRESS" "$APP_NAME" enabled Guardar 2>/dev/null)"
# Back to the name (Shift-Tab), all of it chosen (⌘A), and a new one typed over it.
"$SENDKEY" "$APP_PID" key 48 shift
"$SENDKEY" "$APP_PID" key 0 cmd
"$SENDKEY" "$APP_PID" text 'GitHub pessoal'
sleep 0.3
"$AXPRESS" "$APP_NAME" button "Guardar"
RENAMED="$CHAVEIRO/Keep: senha para a IA (GitHub pessoal)"
check "renamed, the password goes with it" "yes {\"senha\":\"p4ss w0rd\"}" "$(saved 2) $(cat "$RENAMED" 2>/dev/null)"
check "and the old name leaves the Keychain" no "$([ -f "$KEPT" ] && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press automation-senha
until_text "GitHub pessoal" 100 >/dev/null
"$AXPRESS" "$APP_NAME" press "Apagar “GitHub pessoal”"
check "Apagar says it was taken away" yes "$(until_text "“GitHub pessoal” foi apagada." 100)"
check "out of the Keychain, and nothing left to tell the AI" "no no" \
    "$([ -f "$RENAMED" ] && echo yes || echo no) $([ -f "$FAKE/.claude/contas/.senha.json" ] && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" button "Cancelar"
sleep 0.5

say ""
say "e-mail accounts for the AI, from the envelope beside the key"
EMAILS="$FAKE/.claude/keep/emails"
MAILKEPT="$CHAVEIRO/Keep: e-mail para a IA (Trabalho)"
# Where the two are ("x y w h" each): the envelope's middle level with the key's, and right of it. Asked until both
# answer, and said as measured when they do not agree. What the window server reports for a button of a bare symbol
# is the symbol's own box (the key's is 19 high, the envelope's 24), so the middles may stand half a point apart.
pair="no: not found"
for _ in $(seq 1 30); do
    k=$(frame automation-senha); m=$(frame automation-email)
    if [ -n "$k" ] && [ -n "$m" ]; then
        pair=$(awk -v k="$k" -v m="$m" 'BEGIN { split(k, a, " "); split(m, b, " ")
            d = (a[2] + a[4] / 2) - (b[2] + b[4] / 2); if (d < 0) d = -d
            print (d <= 2 && b[1] > a[1]) ? "yes" : "no: key " k ", envelope " m }')
        [ "$pair" = yes ] && break
    fi
    sleep 0.1
done
check "the envelope, right of the key, in the same row" yes "$pair"
ax
check "said aloud" yes "$(has "E-mail para a IA")"
# The SMTP server the account names: a stand-in on 127.0.0.1 with a certificate of an authority only this run knows
# (KEEP_IA_TESTE_EMAIL_CA, which the core honours only in a made-up home). Nothing leaves this Mac.
python3 tools/email-test/smtp-falso.py certs "$WORK/smtp" >/dev/null 2>&1
python3 tools/email-test/smtp-falso.py servir "$WORK/smtp" >/dev/null 2>&1 &
SMTP_PID=$!
waited=0
while [ ! -s "$WORK/smtp/porta" ] && [ "$waited" -lt 60 ]; do sleep 0.25; waited=$((waited + 1)); done
SMTP_PORT=$(cat "$WORK/smtp/porta" 2>/dev/null)
# A real click, as on the key: under the titlebar, the envelope has to be the one that gets it.
osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" >/dev/null 2>&1
sleep 0.5
"$MOUSEDRAG" click $(frame automation-email | awk '{ print int($1 + $3 / 2), int($2 + $4 / 2) }')
check "clicked, a sheet asks for an account" yes "$(until_text "Nova conta" 100)"
check "Return is Guardar's" Guardar "$("$AXPRESS" "$APP_NAME" default 2>/dev/null)"
"$AXPRESS" "$APP_NAME" button "Guardar"
check "Guardar with nothing filled in says what is missing, and the sheet stays" yes "$(until_text "Dê um nome à conta" 50)"
check "nothing kept" no "$([ -f "$EMAILS/contas.json" ] && echo yes || echo no)"
# A service picked fills its server in.
"$AXPRESS" "$APP_NAME" open "Provedor" >/dev/null 2>&1
"$AXPRESS" "$APP_NAME" pick "iCloud" >/dev/null 2>&1
# The menu blinks the item before it sends it: the server comes in some half a second after the pick.
for _ in $(seq 50); do
    [ "$("$AXPRESS" "$APP_NAME" value "Servidor SMTP" 2>/dev/null)" = smtp.mail.me.com ] && break
    sleep 0.1
done
check "iCloud picked: its server, port and advice" "smtp.mail.me.com 587 yes" \
    "$("$AXPRESS" "$APP_NAME" value "Servidor SMTP" 2>/dev/null) $("$AXPRESS" "$APP_NAME" value "Porta" 2>/dev/null) $(ax; has "senha específica de app")"
# The test's own server instead, and the rest of the account.
"$AXPRESS" "$APP_NAME" set "Nome da conta" "Trabalho"
"$AXPRESS" "$APP_NAME" set "Endereço do remetente" "eu@example.com"
"$AXPRESS" "$APP_NAME" set "Servidor SMTP" "localhost"
"$AXPRESS" "$APP_NAME" set "Porta" "$SMTP_PORT"
"$AXPRESS" "$APP_NAME" set "Pode escrever para" "colega@example.org, @example.net"
"$AXPRESS" "$APP_NAME" button "Guardar"
check "without the password, Guardar says so" yes "$(until_text "Digite a senha de aplicativo" 50)"
# Clicked and typed, as a person would (a secure field takes no value from outside): the app in front first, or the
# keys go nowhere. Clicked, not focused through accessibility: the question is a window of its own over the main one,
# and the keyboard can stay in the main one (F6 goes between them), where a focus asked from outside left the keys.
osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" >/dev/null 2>&1
"$MOUSEDRAG" click $(frame "Senha de aplicativo" | awk '{ print int($1 + $3 / 2), int($2 + $4 / 2) }')
sleep 0.3
"$SENDKEY" "$APP_PID" text 's3nh@ de app'
sleep 0.3
ax
check "the field shows dots, not the password" no "$(has "s3nh@")"
emailed() { # $1: how many of the trace's "email: $2 feito" by now
    for _ in $(seq 1 150); do
        [ "$(grep -acF "email: $2 feito" "$NARROW_LOG")" -ge "$1" ] && { echo yes; return; }
        sleep 0.1
    done
    echo no
}
"$AXPRESS" "$APP_NAME" button "Guardar"
check "Guardar keeps it: the password in the Keychain, under the account's name" "yes yes" \
    "$(emailed 1 guardar) $([ -f "$MAILKEPT" ] && echo yes || echo no)"
check "the password itself, and nothing else" '{"senha":"s3nh@ de app"}' "$(cat "$MAILKEPT" 2>/dev/null)"
check "the account beside it, without the password" "yes no" \
    "$(grep -qF '"servidor": "localhost"' "$EMAILS/contas.json" && echo yes || echo no) $(grep -qF s3nh@ "$EMAILS/contas.json" && echo yes || echo no)"
check "the core was asked to keep it, the account on standard input" "email guardar --json" "$(calls | grep -F "email guardar" | tail -1)"
check "never on a command line" no "$(grep -qF "s3nh@" "$FAKE_IA_DIR/calls.jsonl" "$FAKE_IA_DIR/reads.jsonl" 2>/dev/null && echo yes || echo no)"
check "the sheet comes back to say so, the account listed" "yes yes" \
    "$(until_text "“Trabalho” guardada." 100) $(has "para eu@example.com, colega@example.org, @example.net")"
check "the only one is the default" 0 "$("$AXPRESS" "$APP_NAME" enabled "Usar “Trabalho” como padrão" 2>/dev/null)"
# Testar: a message to the account's own address, through the stand-in server, with the sheet up.
"$AXPRESS" "$APP_NAME" press "Testar “Trabalho”"
check "Testar says how it went, with the sheet up" yes "$(until_text "o servidor aceitou" 300)"
check "the server had the login after TLS, and the message to the account's own address" \
    'true s3nh@ de app ["eu@example.com"]' \
    "$(python3 -c 'import json,sys; m = json.load(open(sys.argv[1])); print(str(m["tls"]).lower(), m["senha"], json.dumps(m["para"]))' "$WORK/smtp/msg-1.json" 2>/dev/null)"
check "and the record has it, without the body" "yes no" \
    "$(grep -qF '"resultado":"enviado"' "$EMAILS/enviados.jsonl" 2>/dev/null && echo yes || echo no) $(grep -qF "Mensagem de teste do Keep" "$EMAILS/enviados.jsonl" 2>/dev/null && echo yes || echo no)"
# The switch, in place.
"$AXPRESS" "$APP_NAME" press "Ligar “Trabalho”"
check "switched off in place: the core keeps it off" "yes 0 yes" \
    "$(emailed 1 desligar) $("$AXPRESS" "$APP_NAME" value "Ligar “Trabalho”" 2>/dev/null) $(grep -qF '"ligada": false' "$EMAILS/contas.json" && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press "Ligar “Trabalho”"
check "and on again" "yes 1" "$(emailed 1 ligar) $("$AXPRESS" "$APP_NAME" value "Ligar “Trabalho”" 2>/dev/null)"
# Editar: the account in the form, the password field empty, which keeps the one kept.
"$AXPRESS" "$APP_NAME" press "Editar “Trabalho”"
sleep 0.3
check "Editar puts the account in the form" "Trabalho localhost" \
    "$("$AXPRESS" "$APP_NAME" value "Nome da conta" 2>/dev/null) $("$AXPRESS" "$APP_NAME" value "Servidor SMTP" 2>/dev/null)"
"$AXPRESS" "$APP_NAME" set "Por hora" "5"
"$AXPRESS" "$APP_NAME" button "Guardar"
check "kept again, the password as it was and the limit new" "yes {\"senha\":\"s3nh@ de app\"} yes" \
    "$(emailed 2 guardar) $(cat "$MAILKEPT" 2>/dev/null) $(grep -qF '"por_hora": 5' "$EMAILS/contas.json" && echo yes || echo no)"
until_text "“Trabalho” guardada." 100 >/dev/null
"$AXPRESS" "$APP_NAME" press "Apagar “Trabalho”"
check "Apagar says it was taken away" yes "$(until_text "“Trabalho” foi apagada" 100)"
check "out of the Keychain and of the list" "no no" \
    "$([ -f "$MAILKEPT" ] && echo yes || echo no) $(grep -qF Trabalho "$EMAILS/contas.json" && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" button "Cancelar"
kill "$SMTP_PID" 2>/dev/null
sleep 0.5

say ""
say "the Claude's global reserve pace and an account's override"
# The editor opens on the key window; AXPress alone doesn't activate KeepDev. Brought up, never launched: `open -a`
# on an app that died starts another, outside this test's daemon.
osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" >/dev/null 2>&1
sleep 1
ax
check "the global default is visible" yes "$(has 'Tempo de 1% do Claude · 120 min')"
check "there is a control for Claude, not for GPT" "yes no" "$(shown usage-pace-claude:principal) $(shown usage-pace-gpt:principal)"
"$AXPRESS" "$APP_NAME" press usage-pace-global
check "the global editor opens" yes "$(until_shown usage-pace-value $((SECONDS + 8)))"
check "the field announces its unit" "120" "$("$AXPRESS" "$APP_NAME" value 'Tempo de 1% (minutos)' 2>/dev/null)"
"$AXPRESS" "$APP_NAME" set usage-pace-value "1h20"
"$AXPRESS" "$APP_NAME" button "Guardar"
check "the new global value comes back from the core" yes "$(until_text 'Tempo de 1% do Claude · 80 min' 24)"
"$AXPRESS" "$APP_NAME" press usage-pace-claude:principal
check "the account inherits the global value in minutes" "80" "$("$AXPRESS" "$APP_NAME" value usage-pace-value 2>/dev/null)"
"$AXPRESS" "$APP_NAME" set usage-pace-value "0"
"$AXPRESS" "$APP_NAME" button "Guardar"
check "the account can disable its own reserve" yes "$(until_text 'Tempo de 1% · 0 min' 24)"
check "both settings are written to the same order" "yes yes" \
    "$(grep -qx 'tempo1pct=80' "$FAKE/.claude/contas/.ordem" && echo yes || echo no) $(grep -q '^claude:principal .*tempo1pct=0$' "$FAKE/.claude/contas/.ordem" && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press usage-pace-claude:principal
"$AXPRESS" "$APP_NAME" button "Herdar global"
check "the account's override disappears" yes "$(until_text 'Tempo de 1% · 80 min (global)' 24)"

say ""
say "without a keep to ask, no footer"
stop_app
: >"$WORK/app-without-helper.log"
KEEP_IA_BIN=/var/empty KEEP_TRACE=1 "$BIN" >"$WORK/app-without-helper.log" 2>&1 &
APP_PID=$!
waited=0
while ! grep -aqE "sidebar +order" "$WORK/app-without-helper.log" && [ "$waited" -lt 120 ]; do
    sleep 0.25; waited=$((waited + 1))
done
place_on_screen
sleep 4
ax
check "no accounts: the app reads no login itself" no "$(shown usage-switch-claude:principal)"
check "no arrows" no "$(has "Subir Claude")"
check "no way to sign in" no "$(has "Entrar em outra conta")"
check "and no footer at all" no "$(has "Consumo de IA")"
check "the core was never asked" no \
    "$(grep -aqE "usage +uso " "$WORK/app-without-helper.log" && echo yes || echo no)"

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
