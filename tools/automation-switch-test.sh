#!/usr/bin/env bash
#
# The footer's Skills section and its switches, from outside the app.
#
# The Jev decides each message's model, effort and whether it takes the
# Ponytail's rules; its hooks do nothing while ~/.claude/jev/desligado is
# there. The Ponytail is the plugin ponytail@ponytail in Claude
# (`enabledPlugins` in ~/.claude/settings.json, changed by `claude plugin
# enable|disable`) and in Codex (`[plugins."ponytail@ponytail"] enabled` in
# ~/.codex/config.toml). The PR-Agent is the skill `pr-agent` the core writes
# into ~/.claude/skills and ~/.codex/skills, where the `pr-agent` command is
# installed. The Impeccable is a plugin like the Ponytail; the Segurança and
# the Engenharia are skills the core writes like the PR-Agent's (security-audit;
# diagnosing-bugs, tdd, verification-before-completion and teste-web-local), without external tools; the Keep is the skill
# `keep`, which the core always writes into both. What this checks:
#   - Skills starts collapsed, shows two aligned columns when expanded, and
#     remembers the choice after reopening the app;
#   - the Jev is an account even without a key, never a skill; its switch
#     writes and removes the Jev's "off" file;
#   - the Ponytail's switch turns the plugin off and on in both AIs, through
#     Claude Code itself and the one line of Codex's file;
#   - the PR-Agent's switch writes the skill into both AIs and takes it out;
#   - the Impeccable's turns its plugin off and on, and leaves the Ponytail;
#   - the Segurança's and the Engenharia's write their skills into both AIs
#     and take them out;
#   - the native Keep skill returns to both AIs even when an old version
#     left it disabled, and has no switch;
#   - a switch turned in a terminal (`jev auto desligar`, `keep ia automacao
#     pr-agent ligar`) shows in the footer
#     within seconds;
#   - a refusal is said, and the switch goes back to what the AI has;
#   - what is not installed has no switch, and the PR-Agent's shows when the
#     command is installed;
#   - no row of switches for Claude's models: Fable's is each account's, beside
#     its Fable bar (tools/usage-footer-test.sh), and the account's own switch
#     is the rest's.
#
#   tools/automation-switch-test.sh
#
# A home of the test's own, a `claude` that edits only that home, a daemon of
# its own on a scratch socket, KeepDev, read and pressed through the
# accessibility tree (tools/axtext.swift, tools/axpress.swift). About a minute.
#
# Your app, your daemon, your Jev and your plugins are never touched.

set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=tools/scratch.sh
. tools/scratch.sh

APP=$(dev_app)
APP_NAME=$(app_name "$APP")
export KEEP_APP_NAME=$APP_NAME
BIN=$APP/Contents/MacOS/$APP_NAME
SOCKET=/tmp/keep-auto-$$.sock
WORK=$(mktemp -d /tmp/keep-auto-XXXXXX)
AXTEXT=$WORK/axtext
AXPRESS=$WORK/axpress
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
# value <switch>: "ligado" or "desligado" as the switch says it (1 or 0), "-"
# when there is none. A model's is `model-<family>`.
value() {
    local id=$1
    case $id in jev) id=usage-switch-jev ;; model-*|automation-*) ;; *) id=automation-$id ;; esac
    case "$("$AXPRESS" "$APP_NAME" value "$id" 2>/dev/null)" in
        1|ligado) echo ligado ;;
        0|desligado) echo desligado ;;
        *) echo - ;;
    esac
}
# until_value <switch> <wanted>: wait up to 8 s for the switch to say it.
until_value() {
    local waited=0 got
    got=$(value "$1")
    while [ "$got" != "$2" ] && [ "$waited" -lt 32 ]; do
        sleep 0.25; waited=$((waited + 1)); got=$(value "$1")
    done
    printf '%s' "$got"
}
# until_true <shell test>: wait up to 8 s for it.
until_true() {
    local waited=0
    while ! eval "$1" && [ "$waited" -lt 32 ]; do sleep 0.25; waited=$((waited + 1)); done
    eval "$1" && echo yes || echo no
}
plugin_in_claude() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("enabledPlugins",{}).get(sys.argv[2]))' "$FAKE/.claude/settings.json" "${1:-ponytail@ponytail}"; }
plugin_in_codex() { grep -A1 -F '[plugins."ponytail@ponytail"]' "$FAKE/.codex/config.toml" | tail -1; }
skill_in() { [ -f "$FAKE/$1/skills/pr-agent/SKILL.md" ] && [ -x "$FAKE/$1/skills/pr-agent/pr-agent.sh" ] && echo yes || echo no; }

if [ -z "${SKIP_BUILD:-}" ]; then
    say "building $APP_NAME, the client, the daemon and the tools (yours is left alone)"
    ./tools/build-dev.sh >/dev/null || { say "could not build $APP_NAME — run tools/build-dev.sh"; exit 1; }
fi
swiftc -O tools/axtext.swift -o "$AXTEXT" 2>/dev/null || { say "could not build axtext"; exit 1; }
swiftc -O tools/axpress.swift -o "$AXPRESS" 2>/dev/null || { say "could not build axpress"; exit 1; }

# ------------------------------------------------------------ a made-up home
FAKE=$WORK/home
mkdir -p "$FAKE/.claude/jev" "$FAKE/.codex" "$FAKE/.keep-ia-estado"
printf 'desligada na versão anterior\n' >"$FAKE/.keep-ia-estado/skill-keep-desligada"
cat >"$FAKE/.claude/settings.json" <<'JSON'
{
  "model": "opus[1m]",
  "enabledPlugins": {
    "ponytail@ponytail": true,
    "impeccable@impeccable": true
  }
}
JSON
cat >"$FAKE/.codex/config.toml" <<'TOML'
model = "gpt-6-astra"

[plugins."ponytail@ponytail"]
enabled = true

[projects."/x"]
trust_level = "trusted"
TOML
cp "$FAKE/.codex/config.toml" "$WORK/config.toml.before"
# Claude Code as the core calls it for the plugin: it changes enabledPlugins in
# the made-up home and nothing else; with $WORK/claude-fails there, it fails.
cat >"$WORK/claude" <<SH
#!/bin/sh
echo "\$@" >> "$WORK/claude.log"
[ -f "$WORK/claude-fails" ] && { echo "sem rede para o marketplace" >&2; exit 1; }
[ "\$2" = enable ] && V=true || V=false
sed -i '' "s/\"\$3\": *[a-z]*/\"\$3\": \$V/" "$FAKE/.claude/settings.json"
SH
chmod +x "$WORK/claude"
# The PR-Agent command, where `uv tool install` puts it (the core only looks
# for it, and only there: yours, on the PATH, is not this home's).
PR_AGENT=$FAKE/.local/bin/pr-agent
mkdir -p "$FAKE/.local/bin"
printf '#!/bin/sh\nexit 0\n' >"$PR_AGENT"
chmod +x "$PR_AGENT"

export KEEP_SOCKET=$SOCKET
export KEEP_STATE_DIR=$WORK/state
export KEEP_AI_USAGE_HOME=$FAKE
export KEEP_IA_CLAUDE_BIN=$WORK/claude
export KEEP_IA_PR_AGENT_BIN=$PR_AGENT
# The core, the real one in the bundle (scratch.sh points the tests at none).
export KEEP_IA_BIN=$APP/Contents/Resources/keep
mkdir -p "$KEEP_STATE_DIR"
defaults write dev.luhw.keep.dev usageFooterFolded -bool false 2>/dev/null
defaults delete dev.luhw.keep.dev skillsFooterExpanded 2>/dev/null
require_scratch_socket
rm -f "$SOCKET"

"$APP/Contents/Resources/keepd" >>"$WORK/daemon.log" 2>&1 &
DAEMON_PID=$!
waited=0
while [ ! -S "$SOCKET" ] && [ "$waited" -lt 20 ]; do sleep 0.25; waited=$((waited + 1)); done

launch_app() {
    KEEP_TRACE=1 "$BIN" >"$WORK/app.log" 2>&1 &
    APP_PID=$!
    local waited=0
    while ! grep -aqF "keep ia automacao" "$WORK/app.log" && [ "$waited" -lt 120 ]; do
        sleep 0.25; waited=$((waited + 1))
    done
    place_on_screen
}
skills_value() { "$AXPRESS" "$APP_NAME" value usage-skills 2>/dev/null; }
press_skills() { "$AXPRESS" "$APP_NAME" press usage-skills >/dev/null 2>&1; }
stop_app
launch_app

say "Skills opens, closes and remembers its state"
check "collapsed by default, announced by the button" recolhida "$(skills_value)"
check "no skills are exposed when collapsed" "- - - - -" \
    "$(value ponytail) $(value pr-agent) $(value impeccable) $(value seguranca) $(value engenharia)"
check "the Jev is already in Consumo de IA, without a key" ligado "$(until_value jev ligado)"
"$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null
check "the Jev's row says it has no key" yes "$(grep -qF 'sem chave' "$WORK/ax.txt" && echo yes || echo no)"
press_skills
check "expanded state is announced" expandida "$(skills_value)"
check "the list appears" ligado "$(until_value ponytail ligado)"
press_skills
check "the list disappears again" - "$(until_value ponytail -)"
press_skills
if ! "$AXPRESS" "$APP_NAME" menu "$APP_NAME" "Quit Keep" >/dev/null 2>&1 ||
    [ "$(until_true '! kill -0 "$APP_PID" 2>/dev/null')" != yes ]; then
    say "could not quit $APP_NAME to test reopening"
    exit 1
fi
launch_app
check "Skills is still expanded after reopening" expandida "$(skills_value)"

say ""
say "the switches, each saying whether it is on"
check "Skills never has its old Jev switch" - "$(value automation-jev)"
check "the Jev's switch is above Skills and below Consumo de IA" yes "$(
    {
        "$AXPRESS" "$APP_NAME" frame "Consumo de IA"
        "$AXPRESS" "$APP_NAME" frame usage-switch-jev
        "$AXPRESS" "$APP_NAME" frame usage-skills
    } 2>/dev/null | awk 'NR > 1 && $2 <= last { bad = 1 } { last = $2 }
                          END { print (NR == 3 && !bad ? "yes" : "no") }'
)"
check "the Jev's switch is labelled for accessibility" yes "$(
    "$AXPRESS" "$APP_NAME" frame "Jev OpenRouter" >/dev/null 2>&1 && echo yes || echo no
)"
check "the Ponytail's switch, on" ligado "$(until_value ponytail ligado)"
check "the PR-Agent's switch, off: the skill is in no AI yet" desligado "$(until_value pr-agent desligado)"
check "the native Keep skill has no accessibility switch" no "$(
    "$AXPRESS" "$APP_NAME" frame automation-keep >/dev/null 2>&1 && echo yes || echo no
)"
"$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null
check "named in the footer" yes "$(grep -qF "Ponytail" "$WORK/ax.txt" && grep -qF "PR Agent" "$WORK/ax.txt" && echo yes || echo no)"
check "the Impeccable's switch, on" ligado "$(until_value impeccable ligado)"
check "the Segurança's switch, off: nothing to install" desligado "$(until_value seguranca desligado)"
check "the Engenharia's switch, off" desligado "$(until_value engenharia desligado)"
frames=$(
    "$AXPRESS" "$APP_NAME" frame "Medir agora" 2>/dev/null
    "$AXPRESS" "$APP_NAME" frame usage-skills 2>/dev/null
    for s in ponytail pr-agent impeccable seguranca engenharia; do
        "$AXPRESS" "$APP_NAME" frame "automation-$s" 2>/dev/null
    done
)
check "the five skill switches start at two aligned columns inside the sidebar" yes \
    "$(awk '
        function abs(x) { return x < 0 ? -x : x }
        NR == 1 { right = $1 + $3 + 2; next }
        NR == 2 { left = $1; previous = $2; next }
        $1 + $3 > right || $3 <= 0 || $4 <= 0 { bad = 1 }
        NR % 2 == 1 {
            if (abs($1-left) > 1 || $2 <= previous) bad = 1
            y = $2 + $4/2
            previous = $2
        }
        NR == 4 { second = $1 }
        NR % 2 == 0 {
            if (second <= left || abs($1-second) > 1 || abs($2+$4/2-y) > 1) bad = 1
        }
        END { print (NR == 7 && !bad ? "yes" : "no") }
    ' <<< "$frames")"

say ""
say "the Jev's switch is the Jev's off file"
"$AXPRESS" "$APP_NAME" press usage-switch-jev >/dev/null 2>&1
check "pressed, the file the hooks read is written" yes "$(until_true "[ -f '$FAKE/.claude/jev/desligado' ]")"
check "and the switch says off" desligado "$(until_value jev desligado)"
"$AXPRESS" "$APP_NAME" press "Consumo de IA" >/dev/null 2>&1
check "the folded account keeps the switch when off, without a key" desligado "$(until_value jev desligado)"
"$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null
check "the folded account still says it has no key" yes "$(grep -qF 'sem chave' "$WORK/ax.txt" && echo yes || echo no)"
"$AXPRESS" "$APP_NAME" press usage-switch-jev >/dev/null 2>&1
check "pressed again, the file is gone" yes "$(until_true "[ ! -e '$FAKE/.claude/jev/desligado' ]")"
check "and the switch says on" ligado "$(until_value jev ligado)"
"$AXPRESS" "$APP_NAME" press "Consumo de IA" >/dev/null 2>&1

say ""
say "the Ponytail's switch is the plugin in both AIs"
"$AXPRESS" "$APP_NAME" press automation-ponytail >/dev/null 2>&1
check "off in Claude, by Claude Code itself" yes "$(until_true "[ \"\$(plugin_in_claude)\" = False ]")"
check "off in Codex" "enabled = false" "$(plugin_in_codex)"
check "Claude Code was asked once" "plugin disable ponytail@ponytail" "$(cat "$WORK/claude.log" 2>/dev/null)"
check "the switch says off" desligado "$(until_value ponytail desligado)"
"$AXPRESS" "$APP_NAME" press automation-ponytail >/dev/null 2>&1
check "on again in Claude" yes "$(until_true "[ \"\$(plugin_in_claude)\" = True ]")"
check "and Codex's file is as it was, line for line" yes "$(until_true "cmp -s '$FAKE/.codex/config.toml' '$WORK/config.toml.before'")"
check "the switch says on" ligado "$(until_value ponytail ligado)"

say ""
say "the PR-Agent's switch is the skill in both AIs"
"$AXPRESS" "$APP_NAME" press automation-pr-agent >/dev/null 2>&1
check "pressed, the skill is in Claude" yes "$(until_true "[ \"\$(skill_in .claude)\" = yes ]")"
check "and in Codex" yes "$(skill_in .codex)"
check "the switch says on" ligado "$(until_value pr-agent ligado)"
"$AXPRESS" "$APP_NAME" press automation-pr-agent >/dev/null 2>&1
check "pressed again, it is gone from Claude" yes "$(until_true "[ ! -e '$FAKE/.claude/skills/pr-agent' ]")"
check "and from Codex" yes "$([ ! -e "$FAKE/.codex/skills/pr-agent" ] && echo yes || echo no)"
check "the switch says off" desligado "$(until_value pr-agent desligado)"

say ""
say "the native Keep skill returns even with the old disabled marker"
check "Claude received it on startup" yes "$(until_true "[ -f '$FAKE/.claude/skills/keep/SKILL.md' ]")"
check "Codex received it on startup" yes "$(until_true "[ -f '$FAKE/.codex/skills/keep/SKILL.md' ]")"
check "the legacy disable command is harmless" yes "$(
    KEEP_IA_HOME=$FAKE "$KEEP_IA_BIN" ia automacao keep desligar --json |
        python3 -c 'import json,sys; a=json.load(sys.stdin); print("yes" if a["ok"] and a["keep"]["claude"] and a["keep"]["codex"] else "no")'
)"
rm -f "$FAKE/.codex/skills/keep/SKILL.md"
check "the app restores a missing native skill" yes "$(until_true "[ -f '$FAKE/.codex/skills/keep/SKILL.md' ]")"

say ""
say "the Impeccable's switch is its plugin, and the Ponytail stays"
: >"$WORK/claude.log"
"$AXPRESS" "$APP_NAME" press automation-impeccable >/dev/null 2>&1
check "off in Claude, by Claude Code itself" yes "$(until_true "[ \"\$(plugin_in_claude impeccable@impeccable)\" = False ]")"
check "Claude Code was asked for it alone" "plugin disable impeccable@impeccable" "$(cat "$WORK/claude.log" 2>/dev/null)"
check "the Ponytail still on" True "$(plugin_in_claude)"
check "the switch says off" desligado "$(until_value impeccable desligado)"
"$AXPRESS" "$APP_NAME" press automation-impeccable >/dev/null 2>&1
check "on again" ligado "$(until_value impeccable ligado)"

say ""
say "the Segurança's and the Engenharia's switches are their skills in both AIs"
"$AXPRESS" "$APP_NAME" press automation-seguranca >/dev/null 2>&1
check "pressed, security-audit is in Claude" yes "$(until_true "[ -f '$FAKE/.claude/skills/security-audit/SKILL.md' ]")"
check "and in Codex" yes "$(until_true "[ -f '$FAKE/.codex/skills/security-audit/SKILL.md' ]")"
check "the switch says on" ligado "$(until_value seguranca ligado)"
"$AXPRESS" "$APP_NAME" press automation-seguranca >/dev/null 2>&1
check "pressed again, it is gone from both" yes "$(until_true "[ ! -e '$FAKE/.claude/skills/security-audit' ] && [ ! -e '$FAKE/.codex/skills/security-audit' ]")"
check "the switch says off" desligado "$(until_value seguranca desligado)"
"$AXPRESS" "$APP_NAME" press automation-engenharia >/dev/null 2>&1
check "pressed, diagnosing-bugs and tdd are in Claude" yes "$(until_true "[ -f '$FAKE/.claude/skills/diagnosing-bugs/SKILL.md' ] && [ -f '$FAKE/.claude/skills/tdd/SKILL.md' ]")"
check "and in Codex" yes "$(until_true "[ -f '$FAKE/.codex/skills/diagnosing-bugs/SKILL.md' ] && [ -f '$FAKE/.codex/skills/tdd/SKILL.md' ]")"
check "the verification skill is in both" yes "$(until_true "[ -f '$FAKE/.claude/skills/verification-before-completion/SKILL.md' ] && [ -f '$FAKE/.codex/skills/verification-before-completion/SKILL.md' ]")"
check "the web test skill is in both" yes "$(until_true "[ -f '$FAKE/.claude/skills/teste-web-local/SKILL.md' ] && [ -f '$FAKE/.codex/skills/teste-web-local/SKILL.md' ]")"
check "the switch says on" ligado "$(until_value engenharia ligado)"
"$AXPRESS" "$APP_NAME" press automation-engenharia >/dev/null 2>&1
check "pressed again, both are gone" yes "$(until_true "[ ! -e '$FAKE/.claude/skills/tdd' ] && [ ! -e '$FAKE/.codex/skills/diagnosing-bugs' ]")"
check "the verification skill is gone from both" yes "$(until_true "[ ! -e '$FAKE/.claude/skills/verification-before-completion' ] && [ ! -e '$FAKE/.codex/skills/verification-before-completion' ]")"
check "the web test skill is gone from both" yes "$(until_true "[ ! -e '$FAKE/.claude/skills/teste-web-local' ] && [ ! -e '$FAKE/.codex/skills/teste-web-local' ]")"
check "the switch says off" desligado "$(until_value engenharia desligado)"

say ""
say "a switch turned in a terminal shows"
date >"$FAKE/.claude/jev/desligado"   # what `jev auto desligar` writes
check "the Jev turned off outside the app" desligado "$(until_value jev desligado)"
rm -f "$FAKE/.claude/jev/desligado"
check "and back on" ligado "$(until_value jev ligado)"
KEEP_IA_HOME=$FAKE "$KEEP_IA_BIN" ia automacao pr-agent ligar --json >/dev/null
check "the PR-Agent turned on outside the app" ligado "$(until_value pr-agent ligado)"
KEEP_IA_HOME=$FAKE "$KEEP_IA_BIN" ia automacao pr-agent desligar --json >/dev/null
check "and off" desligado "$(until_value pr-agent desligado)"
say ""
say "a refusal is said and taken back"
touch "$WORK/claude-fails"
rm -f "$FAKE/.codex/config.toml"   # only Claude has it now: nothing else can turn it off
check "the Ponytail, in Claude only, still a switch" ligado "$(until_value ponytail ligado)"
"$AXPRESS" "$APP_NAME" press automation-ponytail >/dev/null 2>&1
press_skills
sleep 1
"$AXTEXT" "$APP_NAME" >"$WORK/ax.txt" 2>/dev/null
check "the footer says why even with Skills collapsed" yes "$(grep -qF "Não deu para desligar o Ponytail" "$WORK/ax.txt" && echo yes || echo no)"
press_skills
check "and the switch is back on, as Claude has it" ligado "$(until_value ponytail ligado)"
rm -f "$WORK/claude-fails"

say ""
say "no row of switches for the models: Fable's is each account's, beside its bar"
check "no model switch below the accounts" - "$(value model-fable)"

say ""
say "what is not installed has no switch"
printf '{\n  "model": "opus[1m]"\n}\n' >"$FAKE/.claude/settings.json"
check "the Ponytail gone from both AIs, its switch goes" - "$(until_value ponytail -)"
check "and the Impeccable's" - "$(until_value impeccable -)"
check "the Jev's stays" ligado "$(value jev)"
rmdir "$FAKE/.claude/jev"
check "uninstalled and without a key, the account goes" - "$(until_value jev -)"
mkdir -p "$FAKE/.claude/skills/jev"
touch "$FAKE/.claude/skills/jev/ganchos.py"
check "installed by its hook alone, the account comes back" ligado "$(until_value jev ligado)"
mv "$PR_AGENT" "$WORK/pr-agent.fora"
check "the PR-Agent uninstalled, its switch goes" - "$(until_value pr-agent -)"
mv "$WORK/pr-agent.fora" "$PR_AGENT"
check "installed again, the switch is back, off" desligado "$(until_value pr-agent desligado)"
press_skills

say ""
say "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
