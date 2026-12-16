#!/usr/bin/env bash
#
# The control of the phone by a computer (docs/android.md, "Controle pelo computador") in the emulator: the debug APK
# paired with a computer of the test's own (an sshd on 127.0.0.1 with this repository's keep, as tools/android-e2e.sh
# makes it), the key sent there by the app, the accessibility service turned on, and `keep celular` here reading the
# screen, capturing it, pressing home, opening an app and touching; closed on a Wi-Fi that is not private and open once
# it is, open on mobile data, a request with another key refused, and closed when turned off.
#
#   tools/android-e2e-controle.sh [APK]     # by default the newest dist/Keep-*-debug.apk (android-build.sh --debug)
#
# KEEP_TESTE_BIN=<pasta> takes the keep and keepd there instead of building them. The emulator is the AVD of
# tools/android-e2e.sh (keep-e2e), which makes it; one already running is used and left running. A debug APK has no
# Tailscale in the emulator: its channel listens on the emulator's loopback, which adb's forwarding reaches here.
# tools/android-e2e-tailscale.sh runs steps of its own here (KEEP_E2E_ROTEIRO), with one more address for the computer.
set -euo pipefail
cd "$(dirname "$0")/.."

export ANDROID_HOME=${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}
ADB="$ANDROID_HOME/platform-tools/adb"
TARGET=$(cd "${CARGO_TARGET_DIR:-target}" 2>/dev/null && pwd || echo "$PWD/target")
APK=${1:-$(ls -t dist/Keep-*-debug.apk 2>/dev/null | head -1)}
[ -f "${APK:-}" ] || { echo "falta o APK: tools/android-build.sh --debug"; exit 1; }
AVD=keep-e2e
[ -f "${ANDROID_AVD_HOME:-$HOME/.android/avd}/$AVD.ini" ] || { echo "falta o AVD $AVD: rode tools/android-e2e.sh uma vez"; exit 1; }
T=/tmp/keep-ctl.$(od -An -N6 -tx1 /dev/urandom | tr -d ' \n')
mkdir -m 700 "$T"
PORT=$((20000 + RANDOM % 20000))
SSHD_PID="" PAREAR_PID="" EMULADOR_PID="" BIN=""

acabar() {
    local saida=$?
    [ "$saida" != 0 ] && [ -s "$T/sshd.log" ] && { echo "o sshd de teste:"; tail -20 "$T/sshd.log"; }
    [ "$saida" != 0 ] && [ -s "$T/parear.log" ] && { echo "o keep host parear:"; grep -v '^keep-parear:' "$T/parear.log" | tail -20; }
    [ -n "$PAREAR_PID" ] && kill "$PAREAR_PID" 2>/dev/null || true
    if [ -n "${SERIAL:-}" ]; then
        "$ADB" -s "$SERIAL" forward --remove tcp:27185 >/dev/null 2>&1 || true
        "$ADB" -s "$SERIAL" shell settings delete secure enabled_accessibility_services >/dev/null 2>&1 || true
        "$ADB" -s "$SERIAL" shell svc wifi enable >/dev/null 2>&1 || true
        "$ADB" -s "$SERIAL" shell am force-stop br.ttwwnn.keep >/dev/null 2>&1 || true
    fi
    if [ -n "$SSHD_PID" ]; then
        pkill -P "$SSHD_PID" 2>/dev/null || true
        kill "$SSHD_PID" 2>/dev/null || true
    fi
    if [ -S "$T/k.sock" ]; then
        pid=$(KEEP_SOCKET="$T/k.sock" "$BIN/keep" ls --json 2>/dev/null |
            node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{try{console.log(JSON.parse(s).daemon.pid)}catch{}})')
        [ -n "$pid" ] && [ "$pid" -gt 1 ] && kill "$pid" 2>/dev/null || true
    fi
    if [ -n "$EMULADOR_PID" ]; then
        "$ADB" -s "$SERIAL" emu kill >/dev/null 2>&1 || kill "$EMULADOR_PID" 2>/dev/null || true
    fi
    rm -rf "$T"
}
trap acabar EXIT

if [ -z "${KEEP_TESTE_BIN:-}" ]; then
    echo "==> keep e keepd"
    cargo build -p keep -p keepd
fi
BIN=${KEEP_TESTE_BIN:-$TARGET/debug}
KEEP="$BIN/keep"

echo "==> o emulador"
# The one of this test's own AVD: another project's emulator may be up on this Mac.
nosso_emulador() {
    for s in $("$ADB" devices | awk '/^emulator-[0-9]+\tdevice/ {print $1}'); do
        if [ "$("$ADB" -s "$s" emu avd name 2>/dev/null | head -1 | tr -d '\r')" = "$AVD" ]; then echo "$s"; return; fi
    done
}
SERIAL=$(nosso_emulador)
if [ -z "$SERIAL" ]; then
    "$ANDROID_HOME/emulator/emulator" -avd "$AVD" -no-window -no-audio -no-boot-anim -no-snapshot \
        -gpu "${KEEP_E2E_GPU:-host}" >"$T/emulador.log" 2>&1 &
    EMULADOR_PID=$!
    for _ in $(seq 120); do
        SERIAL=$(nosso_emulador)
        [ -n "$SERIAL" ] && break
        sleep 1
    done
    [ -n "$SERIAL" ] || { echo "o emulador não apareceu"; tail -20 "$T/emulador.log"; exit 1; }
fi
for _ in $(seq 180); do
    [ "$("$ADB" -s "$SERIAL" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break
    sleep 1
done
"$ADB" -s "$SERIAL" shell cmd connectivity airplane-mode disable >/dev/null 2>&1 || true
"$ADB" -s "$SERIAL" shell svc wifi enable >/dev/null 2>&1 || true
"$ADB" -s "$SERIAL" shell svc data enable >/dev/null 2>&1 || true
REDE=""
for _ in $(seq 180); do
    "$ADB" -s "$SERIAL" shell ping -c 1 -W 1 10.0.2.2 >/dev/null 2>&1 && { REDE=1; break; }
    sleep 1
done
[ -n "$REDE" ] || { echo "a rede do emulador não subiu em 3 min"; exit 1; }
echo "    $SERIAL"

echo "==> o computador: sshd de teste em 127.0.0.1:$PORT"
ssh-keygen -q -t ed25519 -N '' -C teste -f "$T/host"
ssh-keygen -q -t ed25519 -N '' -C portao -f "$T/portao"
cp "$T/portao.pub" "$T/authorized_keys"
chmod 600 "$T/authorized_keys"
AMBIENTE="KEEP_SOCKET=$T/k.sock KEEPD_BIN=$BIN/keepd SHELL=/bin/sh HISTFILE=$T/historico \
KEEP_RESTAURO_ESTADO=$T/restauro KEEP_STATE_DIR=$T/estado KEEP_STATUS_DIR=$T/status XDG_CACHE_HOME=$T/cache \
KEEP_IA_HOME=$T/ia KEEP_AUTHORIZED_KEYS=$T/authorized_keys KEEP_CHAVE_DO_HOST=$T/host.pub XDG_CONFIG_HOME=$T/config"
cat >"$T/sshd_config" <<EOF
Port $PORT
ListenAddress 127.0.0.1
HostKey $T/host
AuthorizedKeysFile $T/authorized_keys
PidFile $T/sshd.pid
UsePAM no
StrictModes no
PasswordAuthentication no
KbdInteractiveAuthentication no
PubkeyAuthentication yes
SetEnv $AMBIENTE
LogLevel ERROR
EOF
/usr/sbin/sshd -f "$T/sshd_config" -E "$T/sshd.log"
for _ in $(seq 50); do [ -s "$T/sshd.pid" ] && break; sleep 0.1; done
SSHD_PID=$(cat "$T/sshd.pid")
# The gate: a session there names the test's socket and config, never yours, before the app is let near it.
VISTO=$(ssh -F /dev/null -i "$T/portao" -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null \
    -o StrictHostKeyChecking=no -o LogLevel=ERROR -p "$PORT" "$(id -un)@127.0.0.1" 'printf %s "$KEEP_SOCKET $XDG_CONFIG_HOME"')
[ "$VISTO" = "$T/k.sock $T/config" ] || { echo "FALHOU: o sshd de teste vê \"$VISTO\", não o do teste"; exit 1; }
: >"$T/authorized_keys"

export KEEP_SOCKET="$T/k.sock" KEEPD_BIN="$BIN/keepd" SHELL=/bin/sh HISTFILE="$T/historico" XDG_CONFIG_HOME="$T/config" \
    KEEP_RESTAURO_ESTADO="$T/restauro" KEEP_STATE_DIR="$T/estado" KEEP_IA_HOME="$T/ia" KEEP_AUTHORIZED_KEYS="$T/authorized_keys"
# A person in a terminal outside the Keep: `keep host parear` refuses a tab's or an AI's environment.
unset KEEP_WORKSPACE CLAUDECODE
"$KEEP" new "controle-$RANDOM" </dev/null
"$KEEP" host parear --sem-qr --porta "$PORT" ${KEEP_E2E_ENDERECO:+--endereco "$KEEP_E2E_ENDERECO"} --endereco 10.0.2.2 --chaves "$T/authorized_keys" \
    --chave-do-host "$T/host.pub" --nome computador-de-teste </dev/null >"$T/parear.log" 2>&1 &
PAREAR_PID=$!
for _ in $(seq 50); do grep -q '^keep-parear:' "$T/parear.log" && break; sleep 0.1; done
CODIGO=$(grep -m1 '^keep-parear:' "$T/parear.log")

echo "==> o app: $APK"
"$ADB" -s "$SERIAL" uninstall br.ttwwnn.keep >/dev/null 2>&1 || true
"$ADB" -s "$SERIAL" install -r "$APK" >/dev/null
"$ADB" -s "$SERIAL" shell input keyevent KEYCODE_WAKEUP
"$ADB" -s "$SERIAL" shell wm dismiss-keyguard >/dev/null 2>&1 || true
"$ADB" -s "$SERIAL" shell am start -W -n br.ttwwnn.keep/.MainActivity >/dev/null

ADB="$ADB" SERIAL="$SERIAL" CODIGO="$CODIGO" KEEP="$KEEP" PASTA="$T" PORTA="$PORT" \
    node "${KEEP_E2E_ROTEIRO:-tools/android-e2e-controle.mjs}"
echo "OK: ${KEEP_E2E_ROTEIRO:-o controle pelo computador} no emulador"
