#!/usr/bin/env bash
#
# The bar under a Claude Code conversation: the model and the effort it runs
# with, how big its context is, how many agents it has going, and a click on
# either of the first two to change it.
#
# The tab's program poses as Claude Code: it draws the prompt box and the list
# of agents the way Claude Code does, leaves the status line's file for its
# own shell (KEEP_STATUS_DIR), and writes down what it is sent. The bar is read
# and clicked through the accessibility tree (tools/axpress.swift).
#
#   tools/status-bar-test.sh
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
SOCKET=/tmp/keep-bar-$$.sock
WORK=$(mktemp -d /tmp/keep-bar-XXXXXX)
MOUSE=$WORK/mousedrag
AXPRESS=$WORK/axpress
SENDKEY=$WORK/sendkey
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

if [ -z "${SKIP_BUILD:-}" ]; then
    say "building $APP_NAME, the client, the daemon and the tools (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
fi
swiftc -O tools/axpress.swift -o "$AXPRESS" 2>/dev/null || { say "could not build axpress"; exit 1; }
swiftc -O tools/sendkey.swift -o "$SENDKEY" 2>/dev/null || { say "could not build sendkey"; exit 1; }
swiftc -O tools/mousedrag.swift -o "$MOUSE" 2>/dev/null || { say "could not build mousedrag"; exit 1; }
swiftc -O tools/drop-target.swift -o "$WORK/drop-target" 2>/dev/null || { say "could not build drop-target"; exit 1; }

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
export KEEP_STATUS_DIR=$WORK/status
mkdir -p "$KEEP_STATUS_DIR"
mkdir -p "$KEEP_STATE_DIR"
# The moved controls must be absent from a real conversation bar even when the Jev has credit and a spending history.
export KEEP_IA_BIN=$WORK/jev-helper
cat >"$KEEP_IA_BIN" <<'SH'
#!/bin/sh
[ "$1:$2" = ia:jev ] || exit 2
printf '%s\n' '{"ok":true,"versao":1,"jev":{"credit":{"total":10,"used":1},"spent30d":0.245}}'
SH
chmod +x "$KEEP_IA_BIN"
require_scratch_socket
rm -f "$SOCKET"

TARGET=$WORK/nota.txt
: >"$TARGET"
LONG=$WORK/projetos/estoque/app/Filament/Resources/relatorio_de_atendimento_completo_do_paciente.txt
mkdir -p "$(dirname "$LONG")"
: >"$LONG"


# The tab's program: poses as Claude Code, its two pickers included (as they
# were on 12/10: `/model`'s list and `/effort`'s rule, each taking "s" for
# this session only), and writes down every key it is sent.
cat >"$WORK/printer" <<'PY'
#!/usr/bin/env python3
import json, os, sys, tty
WORK = os.environ["KEEP_BAR_WORK"]
tty.setraw(0)
out = sys.stdout
LEVELS = ["low", "medium", "high", "xhigh", "max"]
MODELS = [("Default (recommended)", None), ("Opus 5.5", ("claude-opus-5-5", "Opus 5.5")),
          ("Fable 5.2", ("claude-fable-5-2", "Fable 5.2")), ("Sonnet 5.5", ("claude-sonnet-5-5", "Sonnet 5.5")),
          ("Haiku 5.5", ("claude-haiku-5-5", "Haiku 5.5"))]
effort = os.environ.get("BAR_EFFORT", "xhigh")
model = ("claude-opus-5-5[1m]", "Opus 5.5 (1M context)")
screen, typed, pointer, marker = "box", "", 1, LEVELS.index(effort)
stash = ""
def status():
    # For the tab's shell, which is the program above this one (see below).
    import subprocess
    pids = {os.getppid()}
    pids.add(int(subprocess.check_output(["ps", "-o", "ppid=", "-p", str(os.getppid())]).split()[0]))
    for pid in pids:
        with open(os.path.join(os.environ["KEEP_STATUS_DIR"], "%d.json" % pid), "w") as f:
            json.dump({"model": {"id": model[0], "display_name": model[1]}, "effort": {"level": effort},
                       "transcript_path": os.environ["KEEP_BAR_TRANSCRIPT"], "session_id": "teste-da-barra",
                       "context_window": {"current_usage": {"input_tokens": 2, "output_tokens": 1202,
                                                            "cache_creation_input_tokens": 3064,
                                                            "cache_read_input_tokens": 69531}},
                       "prompt_cache": {"ttl": "1h", "expires_at": 1}}, f)
drawing, resized = False, False
def draw():
    global drawing, resized
    drawing = True
    # As wide as the terminal, as Claude Code draws it: a fixed width wraps
    # in a narrower pane, and the box is not found.
    rule = "─" * os.get_terminal_size(0).columns
    out.write("\x1b]2;✳ teste\x07\x1b[2J\x1b[H")
    if screen == "models":
        out.write("   Select model\r\n")
        for i, (label, _m) in enumerate(MODELS):
            out.write(("   ❯ " if i == pointer else "     ") + "%d.  %s\r\n" % (i + 1, label))
        out.write("   Enter to set as default · s to use this session only · Esc to cancel\r\n")
    elif screen == "effort":
        cols = [29, 37, 48, 57, 68]
        line = [" "] * 29 + ["─"] * 42
        line[cols[marker] + 1] = "▲"
        out.write("   Effort\r\n" + "".join(line) + "\r\n")
        out.write(" " * 29 + "low     medium     high     xhigh      max\r\n")
        out.write("   ←/→ to adjust · Enter to confirm · s for this session only · Esc to cancel\r\n")
    else:
        out.write("\r\n" * 3 + rule + "\r\n❯ " + typed + "\r\n" + rule + "\r\n")
        out.write("  ⏵⏵ bypass permissions on (shift+tab to cycle) · ← for agents\r\n\r\n")
        out.write("  ⏺ main\r\n  ◯ general-purpose  Reading files\r\n  ◯ Explore  Scanning\r\n  ◯ Plan  Thinking\r\n")
        out.write("\x1b[5;%dH" % (3 + len(typed)))
    out.flush()
    drawing = False
    if resized:
        resized = False
        draw()
def on_resize(*_):
    # A resize in the middle of a draw waits for it to end, or the two screens interleave.
    global resized
    if drawing:
        resized = True
    else:
        draw()
status()
draw()
# Redrawn at each resize, as Claude Code is: the window settles its sidebar after the first draw.
import signal
signal.signal(signal.SIGWINCH, on_resize)
open(os.path.join(WORK, "ready"), "w").close()
raw = b""
while True:
    data = os.read(0, 256)
    if not data:
        break
    # The test empties the file to start a new count; what came before is
    # not carried into the next check.
    mark = os.path.join(WORK, "bytes")
    if raw and os.path.exists(mark) and os.path.getsize(mark) == 0:
        raw = b""
    raw += data
    with open(os.path.join(WORK, "bytes"), "w") as f:
        f.write(raw.decode("utf-8", "replace").replace("\r", "<CR>").replace("\x1b", "<ESC>"))
    text = data.decode("utf-8", "replace")
    i = 0
    while i < len(text):
        seq = text[i:i + 3]
        if seq in ("\x1b[A", "\x1b[B", "\x1b[C", "\x1b[D"):
            if screen == "models":
                pointer = max(0, min(len(MODELS) - 1, pointer + (1 if seq == "\x1b[B" else -1 if seq == "\x1b[A" else 0)))
            elif screen == "effort":
                marker = max(0, min(4, marker + (1 if seq == "\x1b[C" else -1 if seq == "\x1b[D" else 0)))
            i += 3
            continue
        ch = text[i]
        i += 1
        if ch == "\x1b":
            # Backing out of a picker gives the stashed draft back.
            screen, typed, stash = "box", stash, ""
        elif screen == "box":
            if ch == "\x13":
                # Ctrl+S: the draft is set aside, the box left empty.
                stash, typed = typed, ""
            elif ch == "\r":
                if typed == "/model":
                    screen = "models"
                elif typed == "/effort":
                    screen = "effort"
                elif typed.startswith("/model "):
                    model = (typed[7:], typed[7:])
                    status()
                typed = ""
                if screen == "box":
                    typed, stash = stash, ""
            else:
                typed += ch
        elif ch == "s" and screen == "models" and MODELS[pointer][1]:
            model, screen = MODELS[pointer][1], "box"
            typed, stash = stash, ""
            status()
        elif ch == "s" and screen == "effort":
            effort, screen = LEVELS[marker], "box"
            typed, stash = stash, ""
            status()
    draw()
    with open(os.path.join(WORK, "box"), "w") as f:
        f.write(typed)
PY
chmod +x "$WORK/printer"
export KEEP_BAR_WORK=$WORK

# The conversation's transcript, for the files panel: the person sent a file,
# the conversation wrote another and named it in its answer (a step it never showed is left out).
SENT=$WORK/enviado-pela-pessoa.pdf
MADE=$WORK/gerado-pela-conversa.html
: >"$SENT"
: >"$MADE"
export KEEP_BAR_TRANSCRIPT=$WORK/transcript.jsonl
python3 - "$SENT" "$MADE" >"$KEEP_BAR_TRANSCRIPT" <<'PY'
import json, sys
# Compact, as Claude Code writes it.
dumps = lambda d: json.dumps(d, separators=(",", ":"))
print(dumps({"type": "user", "timestamp": "2026-01-01T00:00:00.000Z", "origin": {"kind": "human"},
                  "message": {"role": "user", "content": "veja " + sys.argv[1]}}))
print(dumps({"type": "assistant", "timestamp": "2026-01-01T00:00:01.000Z", "message": {"role": "assistant",
                  "content": [{"type": "tool_use", "name": "Write", "input": {"file_path": sys.argv[2], "content": ""}},
                              {"type": "text", "text": "Pronto: " + sys.argv[2]}]}}))
PY

# Claude Code's process is called after its version, which is how Keep knows
# what runs in the tab: a program of that name holds the terminal and runs the
# printer, and is the shell the status file is named after.
cat >"$WORK/fake.c" <<C
#include <stdlib.h>
int main(void) { return system("$WORK/printer"); }
C
cc -o "$WORK/2.1.296" "$WORK/fake.c" || { say "could not build the stand-in"; exit 1; }
SHELL="$WORK/2.1.296" ./target/release/keepd >"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
sleep 1
./target/release/keep new link >/dev/null 2>&1 || { say "could not make a workspace"; exit 1; }
cat >"$KEEP_STATE_DIR/windows.json" <<'JSON'
{"0":{"x":40,"y":160,"width":1100,"height":700,"workspaces":["link"],"tab":{"workspace":"link","root":1}}}
JSON

stop_app
KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
APP_PID=$!
waited=0
while [ ! -e "$WORK/ready" ] && [ "$waited" -lt 60 ]; do sleep 0.25; waited=$((waited + 1)); done
sleep 3
place_on_screen
osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" \
    >/dev/null 2>&1
sleep 1

# The window may still be taking its final size (the grid reflows, and rows
# move): wait until the app has said nothing about layout for two seconds.
for _ in $(seq 40); do
    before=$(grep -c ' layout ' "$WORK/app.log")
    sleep 2
    [ "$(grep -c ' layout ' "$WORK/app.log")" = "$before" ] && break
done


say ""
say "the bar under the conversation"
bar() {  # bar <identifier> <what> -> the element's title or value
    "$AXPRESS" "$APP_NAME" "$2" "$1" 2>/dev/null
}
for _ in $(seq 20); do
    [ -n "$(bar claude-model title)" ] && break
    sleep 1
done
check "the model" "Opus 5.5 (1M) ▾" "$(bar claude-model title)"
check "the effort" "esforço xhigh ▾" "$(bar claude-effort title)"
check "the agents" "3 agentes" "$(bar claude-agents value)"
check "the context, its cache run out long ago" "contexto 73 mil, cache vencido" "$(bar claude-context value)"

for _ in $(seq 20); do [ -n "$(bar usage-jev-spending frame)" ] && break; sleep 0.5; done
check "the spending and credit button are in the footer" yes \
    "$([ -n "$(bar usage-jev-spending frame)" ] && [ -n "$(bar usage-jev-credit frame)" ] && echo yes || echo no)"
check "no spending or credit button under the conversation" "" \
    "$(bar claude-jev-average frame)$(bar claude-jev-credit frame)"

say ""
say "clicking the effort"
"$AXPRESS" "$APP_NAME" open claude-effort >/dev/null 2>&1
sleep 1
ITEMS=$("$AXPRESS" "$APP_NAME" items 2>/dev/null | cut -f3 | tr '\n' '|')
check "it offers the five levels" "low|medium|high|xhigh|max|" "$ITEMS"
"$AXPRESS" "$APP_NAME" pick max >/dev/null 2>&1
for _ in $(seq 20); do [ "$(bar claude-effort title)" = "esforço max ▾" ] && break; sleep 1; done
check "Claude's effort picker is walked: one right, then s (this session only)" "/effort<CR><ESC>[Cs" "$(cat "$WORK/bytes" 2>/dev/null)"
check "the bar follows" "esforço max ▾" "$(bar claude-effort title)"

say ""
say "clicking the model"
ITEMS=
for _ in 1 2 3; do
    "$AXPRESS" "$APP_NAME" open claude-model >/dev/null 2>&1
    sleep 1
    ITEMS=$("$AXPRESS" "$APP_NAME" items 2>/dev/null | cut -f3 | tr '\n' '|')
    [ -n "$ITEMS" ] && break
done
check "it offers the models" "Fable 5.2|Opus 5.5|Opus 5.5 (1M)|Sonnet 5.5|Haiku 5.5|" "$ITEMS"
: > "$WORK/bytes"
"$AXPRESS" "$APP_NAME" pick "Sonnet 5.5" >/dev/null 2>&1
for _ in $(seq 20); do [ "$(bar claude-model title)" = "Sonnet 5.5 ▾" ] && break; sleep 1; done
check "Claude's model picker is walked: down to Sonnet 5.5, then s" "/model<CR><ESC>[B<ESC>[Bs" "$(cat "$WORK/bytes" 2>/dev/null)"
check "the bar follows" "Sonnet 5.5 ▾" "$(bar claude-model title)"

say ""
say "the 1M-context Opus, which the picker does not list"
ITEMS=
for _ in 1 2 3; do
    "$AXPRESS" "$APP_NAME" open claude-model >/dev/null 2>&1
    sleep 1
    ITEMS=$("$AXPRESS" "$APP_NAME" items 2>/dev/null | cut -f3 | tr '\n' '|')
    [ -n "$ITEMS" ] && break
done
: > "$WORK/bytes"
"$AXPRESS" "$APP_NAME" pick "Opus 5.5 (1M)" >/dev/null 2>&1
for _ in $(seq 20); do [ "$(bar claude-model title)" = "claude-opus-5-5[1m] ▾" ] && break; sleep 1; done
check "it is asked for by its id" "/model claude-opus-5-5[1m]<CR>" "$(cat "$WORK/bytes" 2>/dev/null)"

say ""
say "with a draft in the prompt"
: > "$WORK/bytes"
"$SENDKEY" "$APP_PID" text "rascunho" >/dev/null 2>&1
for _ in $(seq 20); do [ "$(cat "$WORK/box" 2>/dev/null)" = "rascunho" ] && break; sleep 1; done
check "the draft is in the box" "rascunho" "$(cat "$WORK/box" 2>/dev/null)"
for _ in $(seq 10); do sleep 1; "$AXPRESS" "$APP_NAME" open claude-effort >/dev/null 2>&1; sleep 1
    ITEMS=$("$AXPRESS" "$APP_NAME" items 2>/dev/null | cut -f3 | tr '\n' '|'); [ -n "$ITEMS" ] && break; done
check "the effort menu is open to a draft" "low|medium|high|xhigh|max|" "$ITEMS"
: > "$WORK/bytes"
"$AXPRESS" "$APP_NAME" pick high >/dev/null 2>&1
for _ in $(seq 20); do [ "$(bar claude-effort title)" = "esforço high ▾" ] && break; sleep 1; done
check "the draft is set aside (Ctrl+S) before the picker" "<C-S>/effort<CR>" "$(sed 's/\x13/<C-S>/' "$WORK/bytes" 2>/dev/null | cut -c1-16)"
check "the effort changed" "esforço high ▾" "$(bar claude-effort title)"
check "the draft is back" "rascunho" "$(cat "$WORK/box" 2>/dev/null)"

say ""
say "the files of the conversation"
check "the button at the bar's end" "Arquivos" "$(bar claude-files title)"
"$AXPRESS" "$APP_NAME" press claude-files >/dev/null 2>&1
found() {  # found <label> -> yes when the panel shows it
    for _ in $(seq 10); do
        "$AXPRESS" "$APP_NAME" frame "$1" >/dev/null 2>&1 && { echo yes; return; }
        sleep 1
    done
    echo no
}
check "the panel lists the file sent" "yes" "$(found chat-file-enviado-pela-pessoa.pdf)"
check "and the one the conversation made" "yes" "$(found chat-file-gerado-pela-conversa.html)"
# Dragged from the panel onto the conversation, a file arrives as a dropped one does: its path typed.
read -r RX RY RW RH <<<"$("$AXPRESS" "$APP_NAME" frame chat-file-enviado-pela-pessoa.pdf 2>/dev/null)"
read -r FX FY FW FH <<<"$("$MOUSE" frame)"
for _ in 1 2; do
    osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" >/dev/null 2>&1
    sleep 1
    : > "$WORK/bytes"
    "$MOUSE" drag "$(( ${RX%.*} + 20 ))" "$(( ${RY%.*} + ${RH%.*} / 2 ))" "$(( ${FX%.*} + ${FW%.*} / 2 ))" "$(( ${FY%.*} + ${FH%.*} / 2 ))" 60 25
    sleep 2
    grep -q "enviado-pela-pessoa.pdf" "$WORK/bytes" 2>/dev/null && break
done
check "dragged onto the conversation, its path is typed" "yes" \
    "$(grep -q "enviado-pela-pessoa.pdf" "$WORK/bytes" 2>/dev/null && echo yes || echo no)"
check "the path typed is the file's own, not a copy in a drag cache" "no" \
    "$(grep -q "com.apple.SwiftUI.Drag" "$WORK/bytes" 2>/dev/null && echo yes || echo no)"
# Dragged out to another app's window (the Finder, Mail), the file goes along, as a copy only: the Finder moves
# a file dropped on the same volume when the source lets it.
TX=$(( ${FX%.*} + 20 )); TY=$(( ${FY%.*} + 120 ))
for _ in 1 2; do
    rm -f "$WORK/dropped.ready"
    "$WORK/drop-target" "$TX" "$TY" 220 220 "$WORK/dropped" 15 &
    TARGET_PID=$!
    for _ in $(seq 20); do [ -e "$WORK/dropped.ready" ] && break; sleep 0.25; done
    # Never let go of a file over somebody else's window.
    [ -e "$WORK/dropped.ready" ] || { kill "$TARGET_PID" 2>/dev/null; continue; }
    sleep 1
    osascript -e "tell application \"System Events\" to set frontmost of process \"$APP_NAME\" to true" >/dev/null 2>&1
    sleep 1
    "$MOUSE" drag "$(( ${RX%.*} + 20 ))" "$(( ${RY%.*} + ${RH%.*} / 2 ))" "$(( TX + 110 ))" "$(( TY + 110 ))" 60 25
    sleep 2
    kill "$TARGET_PID" 2>/dev/null
    [ -s "$WORK/dropped" ] && break
done
check "dragged to another app, the file arrives" "enviado-pela-pessoa.pdf" \
    "$(basename "$(head -1 "$WORK/dropped" 2>/dev/null)")"
check "and the other app may only copy it, never move it" "move=no" "$(tail -1 "$WORK/dropped" 2>/dev/null)"
"$AXPRESS" "$APP_NAME" press claude-files >/dev/null 2>&1
sleep 1
check "pressed again, the panel goes" "no" "$("$AXPRESS" "$APP_NAME" frame chat-file-gerado-pela-conversa.html >/dev/null 2>&1 && echo yes || echo no)"

stop_app
say ""
say "passed $PASSED, failed $FAILED"
[ "$FAILED" -eq 0 ]
