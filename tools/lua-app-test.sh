#!/usr/bin/env bash
#
# config.lua in the macOS app (docs/lua.md, fatia 3), from outside: KeepDev told which file to read (KEEP_CONFIG).
#   - the file's theme and font are the app's (terminal.json), and what of them is the file's (lua.json);
#   - a theme this Mac does not have is said in the sidebar's footer, one line with the file, and changes nothing;
#   - its × puts the line away, the same problem saved again stays away, and another one shows;
#   - a file that does not run is said with the file and the line, and changes nothing; fixed, the line goes;
#   - a theme the file no longer names goes back to unset;
#   - a layout makes its workspace in the app's daemon, through `keep lua rodar --com-o-app`, started by the app;
#   - a function that fails on an event is said in the footer, with the file and the line;
#   - a runner its clock stopped is started again;
#   - the runner ends with the app, even with one killed with -9.
#
#   tools/lua-app-test.sh
#
# Your app, your daemon and your config.lua are never touched: a daemon of its own on a scratch socket, and a state
# folder and a config folder of the test's own. Needs the screen unlocked (the footer is read through the
# accessibility tree, tools/axpress.swift and tools/axtext.swift) and no other KeepDev test running.
set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
SOCKET=/tmp/keep-lua-app-$$.sock
WORK=$(mktemp -d /tmp/keep-lua-app-XXXXXX)
AXPRESS=$WORK/axpress
AXTEXT=$WORK/axtext
KEEP=./target/release/keep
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
swiftc -O tools/axpress.swift -o "$AXPRESS" 2>/dev/null || { say "could not build axpress"; exit 1; }
swiftc -O tools/axtext.swift -o "$AXTEXT" 2>/dev/null || { say "could not build axtext"; exit 1; }

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
mkdir -p "$KEEP_STATE_DIR" "$WORK/config"
chmod 700 "$WORK/config"
export KEEP_CONFIG=$WORK/config/config.lua
require_scratch_socket
rm -f "$SOCKET"

# Saved as editors save: another file put in the place of the old one.
write_config() {  # write_config <text>
    printf '%s\n' "$1" >"$KEEP_CONFIG.novo"
    chmod 600 "$KEEP_CONFIG.novo"
    mv -f "$KEEP_CONFIG.novo" "$KEEP_CONFIG"
}
# A field of a JSON file of the state folder, "-" when it is not there.
field() {  # field <file> <key>
    python3 -c 'import json, sys
try:
    v = json.load(open(sys.argv[1])).get(sys.argv[2])
except Exception:
    v = None
print("-" if v is None else v)' "$KEEP_STATE_DIR/$1" "$2"
}
shown() { [ -n "$("$AXPRESS" "$APP_NAME" frame "$1" 2>/dev/null)" ] && echo yes || echo no; }
has() {  # has <fixed text>: yes if some element of the window says it
    "$AXTEXT" "$APP_NAME" 2>/dev/null | grep -qF -- "$1" && echo yes || echo no
}
wait_for() {  # wait_for <seconds> <command...>: until the command succeeds
    local seconds=$1
    shift
    for _ in $(seq $((seconds * 4))); do
        "$@" >/dev/null 2>&1 && return 0
        sleep 0.25
    done
    return 1
}
readings() { grep -c " lua .*config.lua: " "$WORK/app.log"; }
# The `keep lua rodar` the app started: a child of the app.
runners() {
    local pid
    for pid in $(descendants "$APP_PID"); do
        case "$(ps -o command= -p "$pid" 2>/dev/null)" in
            *"lua rodar --com-o-app"*) printf '%s\n' "$pid" ;;
        esac
    done
}

./target/release/keepd >"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
sleep 1
$KEEP new base >/dev/null 2>&1 || { say "could not make a workspace"; exit 1; }
cat >"$KEEP_STATE_DIR/windows.json" <<'JSON'
{"0":{"x":40,"y":160,"width":1100,"height":700,"workspaces":["base"],"tab":{"workspace":"base","root":1}}}
JSON

write_config 'keep.config.tema = "Keep Claro"
keep.config.fonte = { familia = "Menlo", tamanho = 15 }'

stop_app
KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!

say ""
say "the file's theme and font"
wait_for 30 grep -q '"Keep Claro"' "$KEEP_STATE_DIR/terminal.json"
check "the theme is the app's" "Keep Claro" "$(field terminal.json theme)"
check "and the font, its family and size" "Menlo 15" "$(field terminal.json fontFamily) $(field terminal.json fontSize)"
check "what of them is the file's, kept for the next reading" "Keep Claro Menlo 15" \
    "$(field lua.json theme) $(field lua.json fontFamily) $(field lua.json fontSize)"
sleep 3  # what nothing shows: a line or a runner would be there by now (the app looks every 2 s)
check "nothing wrong, nothing said" no "$(shown usage-config-problem)"
check "no layout nor function: no runner" "" "$(runners)"

say ""
say "a theme this Mac does not have"
write_config 'keep.config.tema = "Tema Que Nao Existe"
keep.config.fonte = { familia = "Menlo", tamanho = 15 }'
wait_for 20 test "$(shown usage-config-problem)" = yes
check "said in the footer, with the file" yes \
    "$(has 'config.lua: keep.config.tema: não há Tema Que Nao Existe neste Mac')"
check "and the theme stays" "Keep Claro" "$(field terminal.json theme)"
check "beside it, its ×" yes "$(shown usage-dismiss-config)"
"$AXPRESS" "$APP_NAME" press usage-dismiss-config >/dev/null 2>&1
wait_for 5 test "$(shown usage-config-problem)" = no
check "the × puts it away" no "$(shown usage-config-problem)"
before=$(readings)
write_config 'keep.config.tema = "Tema Que Nao Existe"
keep.config.fonte = { familia = "Menlo", tamanho = 15 }  -- de novo'
wait_for 20 test "$(readings)" -gt "$before"
sleep 1
check "the same problem saved again stays away" no "$(shown usage-config-problem)"

say ""
say "a file that does not run"
write_config 'keep.config.tema = "Keep Escuro"
local x = nil
x()'
wait_for 20 test "$(shown usage-config-problem)" = yes
check "said with the file and the line" yes "$(has "config.lua:3: attempt to call a nil value (local 'x')")"
check "and nothing of it is taken" "Keep Claro" "$(field terminal.json theme)"
write_config 'keep.config.fonte = { familia = "Menlo", tamanho = 15 }'
wait_for 20 test "$(shown usage-config-problem)" = no
check "fixed, the line goes" no "$(shown usage-config-problem)"
wait_for 10 test "$(field terminal.json theme)" = -
check "a theme the file no longer names goes back to unset" "- -" \
    "$(field terminal.json theme) $(field lua.json theme)"
check "the font it still names stays" "Menlo 15" "$(field terminal.json fontFamily) $(field terminal.json fontSize)"

say ""
say "layouts and events: keep lua rodar"
write_config 'keep.layout("lua-app", { abas = { { nome = "um", rodar = "echo lua-app-ok" } } })
keep.ao("aba_nova", function(ev)
  if ev.workspace == "erro" then error("falhou de propósito") end
  if ev.workspace == "laco" then string.find(string.rep("a", 100000), ".-.-.-.-.-.-b") end
end)'
wait_for 30 sh -c "$KEEP ls 2>/dev/null | grep -q lua-app"
check "the layout's workspace, in the app's daemon" yes "$($KEEP ls 2>/dev/null | grep -q lua-app && echo yes || echo no)"
RUNNER=$(runners)
check "made by one keep lua rodar, a child of the app" 1 "$(printf '%s' "$RUNNER" | grep -c .)"
$KEEP new erro >/dev/null 2>&1
wait_for 20 test "$(shown usage-config-problem)" = yes
check "a function that fails is said, with the file and the line" yes \
    "$(has 'config.lua:3: falhou de propósito (ao aba_nova)')"
$KEEP new laco >/dev/null 2>&1
wait_for 20 test "$(has 'config.lua: passou de 5 s rodando (ao aba_nova)')" = yes
check "a runner its clock stopped says so, by the file's name" yes "$(has 'config.lua: passou de 5 s rodando (ao aba_nova)')"
wait_for 15 sh -c "[ -n \"\$(ps -o pid= -p $RUNNER 2>/dev/null)\" ] && exit 1; exit 0"
AGAIN=
for _ in $(seq 40); do
    AGAIN=$(runners)
    [ -n "$AGAIN" ] && [ "$AGAIN" != "$RUNNER" ] && break
    sleep 0.25
done
check "and is started again" "yes" "$([ -n "$AGAIN" ] && [ "$AGAIN" != "$RUNNER" ] && echo yes || echo no)"

say ""
say "the runner ends with the app"
kill -9 "$APP_PID" 2>/dev/null
APP_PID=
gone=no
for _ in $(seq 20); do
    if [ -z "$(ps -o pid= -p "$AGAIN" 2>/dev/null)" ]; then gone=yes; break; fi
    sleep 0.25
done
check "the app killed with -9, the runner is gone too" yes "$gone"

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
