#!/usr/bin/env bash
#
# The Android app in the emulator, used as a person uses it (docs/android.md): paired by the code `keep host
# parear` shows, the fingerprint checked on the screen, the list, a tab with its live screen and the keyboard, the
# network going (Wi-Fi off, then everything off) and coming back with the screen as it was, the screen kept from
# captures while the code or a password prompt is on it, and no backup.
#
#   tools/android-e2e.sh [APK]             # by default the newest dist/Keep-*-debug.apk (android-build.sh --debug)
#   tools/android-e2e.sh --release [APK]   # the signed APK (by default the newest dist/Keep-<versão>.apk): pairing,
#                                          # the list and a tab, the screen read as Android's accessibility reads it
#
# KEEP_TESTE_BIN=<pasta> takes the keep and keepd there instead of building them (as tools/android-test.sh does).
# KEEP_E2E_TELA=<arquivo.png> keeps there what the emulator showed when the test failed.
#
# The computer is this Mac: an sshd of the test's own on 127.0.0.1 (the emulator reaches it as 10.0.2.2), with this
# repository's keep and keepd on a daemon of the test's own; nothing of yours is touched. The emulator is an AVD of
# the test's own (keep-e2e, made the first time from system-images;android-35;default;arm64-v8a), run without a
# window, on the Mac's GPU (KEEP_E2E_GPU=swiftshader_indirect for a software one, where only the history's slide is
# checked, not its frames), and closed at the end (KEEP_E2E_MANTER=1 leaves it). The page is driven through the
# WebView's inspector,
# which only a debug APK opens, or through accessibility for the signed one (tools/android-e2e.mjs).
set -euo pipefail
cd "$(dirname "$0")/.."

export ANDROID_HOME=${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}
ADB="$ANDROID_HOME/platform-tools/adb"
TARGET=$(cd "${CARGO_TARGET_DIR:-target}" 2>/dev/null && pwd || echo "$PWD/target")
MODO=debug
if [ "${1:-}" = "--release" ]; then
    MODO=release
    shift
fi
if [ "$MODO" = release ]; then
    APK=${1:-$(ls -t dist/Keep-*.apk 2>/dev/null | grep -v -- -debug.apk | head -1)}
else
    APK=${1:-$(ls -t dist/Keep-*-debug.apk 2>/dev/null | head -1)}
fi
[ -f "${APK:-}" ] || { echo "falta o APK: tools/android-build.sh [--debug]"; exit 1; }
AVD=keep-e2e
AVD_HOME=${ANDROID_AVD_HOME:-$HOME/.android/avd}
IMAGEM=system-images/android-35/default/arm64-v8a
# Lower case and digits only: the test types paths under it through Android's keyboard, and a capital takes a Shift
# that a keyboard composing words once put into the next word.
T=/tmp/keep-e2e.$(od -An -N6 -tx1 /dev/urandom | tr -d ' \n')
mkdir -m 700 "$T"
PORT=$((20000 + RANDOM % 20000))
SSHD_PID="" PAREAR_PID="" EMULADOR_PID="" BIN="" ANEXO_NOME="" SO_SENHA_PID="" APP_PID=""

acabar() {
    [ -n "$PAREAR_PID" ] && kill "$PAREAR_PID" 2>/dev/null || true
    # The app, then the sshd and its sessions, and the daemon last: an app still in a tab reconnects as soon as the
    # daemon goes, and the `keep ponte --subir` of that new session started a daemon again once the folder was gone.
    [ -n "${SERIAL:-}" ] && "$ADB" -s "$SERIAL" shell am force-stop br.ttwwnn.keep >/dev/null 2>&1 || true
    [ -n "${SERIAL:-}" ] && [ -n "${ANEXO_NOME:-}" ] &&
        "$ADB" -s "$SERIAL" shell rm -f "/sdcard/Download/$ANEXO_NOME" >/dev/null 2>&1 || true
    if [ -n "$SSHD_PID" ]; then
        pkill -P "$SSHD_PID" 2>/dev/null || true
        kill "$SSHD_PID" 2>/dev/null || true
    fi
    if [ -n "$APP_PID" ]; then
        pkill -P "$APP_PID" 2>/dev/null || true
        kill "$APP_PID" 2>/dev/null || true
    fi
    if [ -n "$SO_SENHA_PID" ]; then
        pkill -P "$SO_SENHA_PID" 2>/dev/null || true
        kill "$SO_SENHA_PID" 2>/dev/null || true
    fi
    if [ -S "$T/k.sock" ]; then
        pid=$(KEEP_SOCKET="$T/k.sock" "$BIN/keep" ls --json 2>/dev/null |
            node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{try{console.log(JSON.parse(s).daemon.pid)}catch{}})')
        [ -n "$pid" ] && [ "$pid" -gt 1 ] && kill "$pid" 2>/dev/null || true
    fi
    # The Codex's own daemon (its app server, a copy of it in the test's home for it) outlives the Codex.
    pkill -f "${T##*/}/codex-real/" 2>/dev/null || true
    # And the Claude's (its background sessions), started from the test's folder.
    pkill -f "${T##*/}/pasta-claude" 2>/dev/null || true
    if [ -n "$EMULADOR_PID" ] && [ -z "${KEEP_E2E_MANTER:-}" ]; then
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
# The keep and keepd in a bundle laid out as the Mac app's (Contents/Resources), with a stand-in for the app in
# Contents/MacOS (below): `keep ia senha usar` and the phone's `keep ls` and `decidir` talk only to an approval server
# that is a child of an executable there. Under the test folder's real path, the one the kernel names that parent by.
PACOTE_MAC="$(cd "$T" && pwd -P)/app/Contents"
mkdir -p "$PACOTE_MAC/MacOS" "$PACOTE_MAC/Resources"
cp -c "$BIN/keep" "$BIN/keepd" "$PACOTE_MAC/Resources/" 2>/dev/null || cp "$BIN/keep" "$BIN/keepd" "$PACOTE_MAC/Resources/"
BIN="$PACOTE_MAC/Resources"
KEEP="$BIN/keep"

echo "==> o emulador"
[ -d "$ANDROID_HOME/$IMAGEM" ] || { echo "falta a imagem $IMAGEM em $ANDROID_HOME"; exit 1; }
if [ ! -f "$AVD_HOME/$AVD.ini" ]; then
    mkdir -p "$AVD_HOME/$AVD.avd"
    printf 'avd.ini.encoding=UTF-8\npath=%s\npath.rel=avd/%s.avd\ntarget=android-35\n' \
        "$AVD_HOME/$AVD.avd" "$AVD" > "$AVD_HOME/$AVD.ini"
    cat > "$AVD_HOME/$AVD.avd/config.ini" <<EOF
AvdId=$AVD
avd.ini.displayname=$AVD
abi.type=arm64-v8a
hw.cpu.arch=arm64
hw.cpu.ncore=2
hw.ramSize=2048
disk.dataPartition.size=6G
hw.keyboard=yes
hw.camera.back=emulated
hw.lcd.width=1080
hw.lcd.height=2400
hw.lcd.density=420
hw.gpu.enabled=yes
hw.gpu.mode=swiftshader_indirect
image.sysdir.1=$IMAGEM/
tag.id=default
PlayStore.enabled=false
fastboot.forceColdBoot=yes
EOF
fi
# The emulator raises API 35's data partition to 6 GB and will not make it with less than 1.2 times that free on the
# disk; made here, sparse, by Android's own mke2fs (the one fastboot formats with), it takes only what Android writes.
DADOS="$AVD_HOME/$AVD.avd/userdata-qemu.img"
if [ ! -f "$DADOS" ]; then
    MKE2FS_CONFIG="$ANDROID_HOME/platform-tools/mke2fs.conf" "$ANDROID_HOME/platform-tools/mke2fs" -q -t ext4 \
        -L data "$DADOS" 6G
fi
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
"$ADB" -s "$SERIAL" shell svc wifi enable >/dev/null 2>&1 || true
"$ADB" -s "$SERIAL" shell cmd connectivity airplane-mode disable >/dev/null 2>&1 || true
"$ADB" -s "$SERIAL" shell svc data enable >/dev/null 2>&1 || true
# The network up before pairing: a fresh emulator, or one an earlier run left in airplane mode, takes a moment.
for _ in $(seq 60); do
    "$ADB" -s "$SERIAL" shell ping -c 1 -W 1 10.0.2.2 >/dev/null 2>&1 && break
    sleep 1
done
echo "    $SERIAL"

echo "==> o computador: sshd de teste em 127.0.0.1:$PORT"
ssh-keygen -q -t ed25519 -N '' -C teste -f "$T/host"
ssh-keygen -q -t ed25519 -N '' -C portao -f "$T/portao"
cp "$T/portao.pub" "$T/authorized_keys"
chmod 600 "$T/authorized_keys"
# What the sessions there get (the sshd's SetEnv, and the password server's below): the test's daemon and files.
AMBIENTE="KEEP_SOCKET=$T/k.sock KEEPD_BIN=$BIN/keepd SHELL=/bin/sh HISTFILE=$T/historico KEEP_ANEXOS=$T/anexos \
KEEP_RESTAURO_ESTADO=$T/restauro KEEP_STATE_DIR=$T/estado KEEP_STATUS_DIR=$T/status XDG_CACHE_HOME=$T/cache \
KEEP_IA_HOME=$T/ia KEEP_IA_SECURITY=$T/security KEEP_AUTHORIZED_KEYS=$T/authorized_keys KEEP_CHAVE_DO_HOST=$T/host.pub \
XDG_CONFIG_HOME=$T/config CODEX_HOME=$T/codex _ZO_DATA_DIR=$T/zoxide KEEP_CONTINUAR_OCIOSO_S=$T/ocioso"
# How long the computer has been idle, for the bridges there, in place of yours: somebody at it.
echo 0 >"$T/ocioso"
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
# The AI's home and Keychain there, the test's (the passwords and e-mail sheets): `keep ia` refuses the real
# Keychain in a home of a test's, and this `security` keeps one file per item.
mkdir -p "$T/ia" "$T/chaveiro"
cat >"$T/security" <<SH
#!/bin/sh
OP="\$1"; S=; X=
if [ "\$OP" = -i ]; then
    IFS= read -r L; OP=\${L%% *}
    S=\$(printf %s "\$L" | sed -n 's/.* -s "\\([^"]*\\)".*/\\1/p')
    X=\$(printf %s "\$L" | sed -n 's/.* -X "\\([0-9a-fA-F]*\\)".*/\\1/p')
else
    while [ \$# -gt 0 ]; do case "\$1" in -s) shift; S="\$1";; -X) shift; X="\$1";; esac; shift; done
fi
F="$T/chaveiro/\$S"
if [ "\$OP" = add-generic-password ]; then printf %s "\$X" | xxd -r -p > "\$F"; exit 0; fi
[ -f "\$F" ] || exit 44
[ "\$OP" = delete-generic-password ] && { rm -f "\$F"; exit 0; }
cat "\$F"
SH
chmod +x "$T/security"
/usr/sbin/sshd -f "$T/sshd_config" -E "$T/sshd.log"
for _ in $(seq 50); do [ -s "$T/sshd.pid" ] && break; sleep 0.1; done
SSHD_PID=$(cat "$T/sshd.pid")
# The gate: a session there names the test's socket, never yours, before the app is let near it.
VISTO=$(ssh -F /dev/null -i "$T/portao" -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null \
    -o StrictHostKeyChecking=no -o LogLevel=ERROR -p "$PORT" "$(id -un)@127.0.0.1" 'printf %s "$KEEP_SOCKET"')
[ "$VISTO" = "$T/k.sock" ] || { echo "FALHOU: o sshd de teste vê KEEP_SOCKET=\"$VISTO\", não o do teste"; exit 1; }
: >"$T/authorized_keys"

# A computer whose sshd takes only a password (docs/android.md, "Parear"), paired at the end of the test: the tests'
# russh server (nucleo/examples/so_senha.rs) with a host key and an authorized_keys of its own, before the same daemon,
# with a password of the test's own.
PORTA_SENHA="" SENHA_TESTE=""
if [ "$MODO" = debug ]; then
    (cd apps/android/src-tauri && cargo build -q -p keep-android-nucleo --example so_senha)
    ssh-keygen -q -t ed25519 -N '' -C senha -f "$T/host-senha"
    : >"$T/authorized_keys-senha"
    chmod 600 "$T/authorized_keys-senha"
    PORTA_SENHA=$((20000 + RANDOM % 20000))
    [ "$PORTA_SENHA" = "$PORT" ] && PORTA_SENHA=$((PORT + 1))
    SENHA_TESTE="senha-$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n')"
    # shellcheck disable=SC2086 # AMBIENTE is one word per variable.
    env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin HOME="$HOME" USER="$(id -un)" LOGNAME="$(id -un)" $AMBIENTE \
        "${CARGO_TARGET_DIR:-$PWD/apps/android/src-tauri/target}/debug/examples/so_senha" \
        --porta "$PORTA_SENHA" --chave "$T/host-senha" --senha "$SENHA_TESTE" >"$T/so-senha.log" 2>&1 &
    SO_SENHA_PID=$!
    for _ in $(seq 100); do nc -z 127.0.0.1 "$PORTA_SENHA" 2>/dev/null && break; sleep 0.1; done
    kill -0 "$SO_SENHA_PID" 2>/dev/null && nc -z 127.0.0.1 "$PORTA_SENHA" 2>/dev/null \
        || { echo "o servidor de senha do teste não abriu a porta $PORTA_SENHA:"; cat "$T/so-senha.log"; exit 1; }
fi

export KEEP_SOCKET="$T/k.sock" KEEPD_BIN="$BIN/keepd" SHELL=/bin/sh HISTFILE="$T/historico" \
    XDG_CONFIG_HOME="$T/config" KEEP_RESTAURO_ESTADO="$T/restauro" KEEP_STATE_DIR="$T/estado" \
    KEEP_IA_HOME="$T/ia" KEEP_IA_SECURITY="$T/security" KEEP_AUTHORIZED_KEYS="$T/authorized_keys" CODEX_HOME="$T/codex" \
    _ZO_DATA_DIR="$T/zoxide"
# The Mac app's stand-in: it starts `keep ia senha aprovar` as the app does and keeps its input open without ever
# answering there, so the window the app would show waits on the phone; what it would show goes to $T/perguntas.
cat >"$T/app.c" <<'C'
#include <sys/wait.h>
#include <unistd.h>
int main(int argc, char **argv) {
    int entrada[2];
    if (argc < 2 || pipe(entrada)) return 1;
    pid_t filho = fork();
    if (filho == 0) {
        dup2(entrada[0], 0);
        close(entrada[0]);
        close(entrada[1]);
        execv(argv[1], argv + 1);
        _exit(127);
    }
    close(entrada[0]);
    int status;
    waitpid(filho, &status, 0);
    return 0;
}
C
xcrun clang -O -o "$PACOTE_MAC/MacOS/Keep" "$T/app.c"
"$PACOTE_MAC/MacOS/Keep" "$KEEP" ia senha aprovar >"$T/perguntas" 2>"$T/aprovar.log" &
APP_PID=$!
for _ in $(seq 50); do [ -S "$T/ia/.claude/contas/.senha.sock" ] && break; sleep 0.1; done
[ -S "$T/ia/.claude/contas/.senha.sock" ] || { echo "o aprovar do teste não subiu:"; cat "$T/aprovar.log"; exit 1; }
# A folder zoxide knows there (the test's database, never yours), for the palette's folders: none without zoxide here.
PASTA_ZOXIDE=
ZOXIDE=$(command -v zoxide || ls /opt/homebrew/bin/zoxide /usr/local/bin/zoxide 2>/dev/null | head -1)
if [ -n "$ZOXIDE" ]; then
    PASTA_ZOXIDE="$T/zoxide-e2e"
    mkdir -p "$PASTA_ZOXIDE"
    "$ZOXIDE" add "$PASTA_ZOXIDE"
fi
# The Claude Code and the Codex of this Mac, as they are, for their own questions in a tab: each started by a script of
# the test's, with a clean environment (nothing of this one's: no account of a tab, no socket), in a folder, a home and
# a configuration of the test's (a Codex key that is no key). Neither spends a token: the Claude is not trusted with the
# folder, and the Codex's only command is a local one. Without them here, the test says so and goes on.
CLAUDE_DE_VERDADE= CODEX_DE_VERDADE=
# The node of this Mac too: a Claude or a Codex installed by npm is a script that `env node` starts. Quoted for the
# scripts it goes into: node's folder may have a space ("Application Support").
CAMINHO=/usr/bin:/bin:/usr/sbin:/sbin
if NODE=$(command -v node); then CAMINHO="$CAMINHO:$(dirname "$NODE")"; fi
LIMPO="env -i PATH=$(printf %q "$CAMINHO") LANG=en_US.UTF-8"
if CLAUDE=$(command -v claude); then
    mkdir -p "$T/claude-real" "$T/casa-claude" "$T/pasta-claude"
    printf '{"theme":"dark","hasCompletedOnboarding":true}\n' >"$T/claude-real/.claude.json"
    CLAUDE_DE_VERDADE="$T/claude-real.sh"
    printf 'cd %s && exec %s HOME=%s TERM="$TERM" CLAUDE_CONFIG_DIR=%s CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 %s\n' \
        "$T/pasta-claude" "$LIMPO" "$T/casa-claude" "$T/claude-real" "$CLAUDE" >"$CLAUDE_DE_VERDADE"
fi
if CODEX=$(command -v codex); then
    mkdir -p "$T/codex-real" "$T/casa-codex" "$T/pasta-codex"
    printf '{"OPENAI_API_KEY":"sk-teste-sem-valor","tokens":null,"last_refresh":null}\n' >"$T/codex-real/auth.json"
    chmod 600 "$T/codex-real/auth.json"
    CODEX_DE_VERDADE="$T/codex-real.sh"
    printf 'cd %s && exec %s HOME=%s TERM="$TERM" CODEX_HOME=%s %s\n' \
        "$T/pasta-codex" "$LIMPO" "$T/casa-codex" "$T/codex-real" "$CODEX" >"$CODEX_DE_VERDADE"
fi
# A person in a terminal outside the Keep: `keep host parear` refuses a tab's or an AI's environment.
unset KEEP_WORKSPACE CLAUDECODE
WORKSPACE="e2e-$RANDOM$RANDOM"
"$KEEP" new "$WORKSPACE" </dev/null
if [ "$MODO" = debug ]; then
    "$KEEP" aba nova "$WORKSPACE" --pasta "$T" >/dev/null
fi

"$KEEP" host parear --sem-qr --porta "$PORT" --endereco 10.0.2.2 --chaves "$T/authorized_keys" \
    --chave-do-host "$T/host.pub" --nome computador-de-teste </dev/null >"$T/parear.log" 2>&1 &
PAREAR_PID=$!
for _ in $(seq 50); do grep -q '^keep-parear:' "$T/parear.log" && break; sleep 0.1; done
CODIGO=$(grep -m1 '^keep-parear:' "$T/parear.log")
IMPRESSAO=$(ssh-keygen -lf "$T/host.pub" | awk '{print $2}')

# A file of the phone for the compose box to send: in its Downloads, where Android's picker shows it.
ANEXO_NOME="anexo-$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n').bin"
head -c 300000 /dev/urandom >"$T/anexo.bin"
# Android mounts the shared storage seconds after the boot says it ended: the push is tried until it takes.
i=0
until "$ADB" -s "$SERIAL" push "$T/anexo.bin" "/sdcard/Download/$ANEXO_NOME" >/dev/null 2>&1; do
    i=$((i + 1))
    if [ "$i" -ge 30 ]; then
        echo "o Downloads do emulador não aceitou o arquivo em 60 s:" >&2
        "$ADB" -s "$SERIAL" shell ls -ld /sdcard/Download >&2 || true
        exit 1
    fi
    sleep 2
done
"$ADB" -s "$SERIAL" shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE \
    -d "file:///sdcard/Download/$ANEXO_NOME" >/dev/null 2>&1 || true

echo "==> o app: $APK"
# The font size a test that died midway left larger (android-e2e.mjs, aFonteMuda), back to Android's own.
"$ADB" -s "$SERIAL" shell settings put system font_scale 1.0
# And the screen upright, as a test that died sideways (android-e2e.mjs, the panes side by side) left it.
"$ADB" -s "$SERIAL" shell settings put system user_rotation 0
"$ADB" -s "$SERIAL" uninstall br.ttwwnn.keep >/dev/null 2>&1 || true
"$ADB" -s "$SERIAL" install -r "$APK" >/dev/null
# The app opens in touch mode, as on a phone just touched (a tap on the status bar, not on the app): the first key
# the test types then takes Android out of it, which once moved the page's focus off the terminal.
"$ADB" -s "$SERIAL" shell input tap 540 10
sleep 1
"$ADB" -s "$SERIAL" shell am start -W -n br.ttwwnn.keep/.MainActivity >/dev/null

# An image put in Android's clipboard as an app that copies one puts it there (tools/CopiaImagem.java), for Colar.
COPIA_IMAGEM=""
if [ "$MODO" = debug ]; then
    JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}
    FERRAMENTAS=$(ls -d "$ANDROID_HOME"/build-tools/* | tail -1)
    mkdir -p "$T/imagem"
    "$JAVA_HOME/bin/javac" -nowarn --release 11 -cp "$ANDROID_HOME/platforms/android-35/android.jar" -d "$T/imagem" \
        tools/CopiaImagem.java
    PATH="$JAVA_HOME/bin:$PATH" "$FERRAMENTAS/d8" --min-api 28 --output "$T/imagem" "$T/imagem/CopiaImagem.class"
    COPIA_IMAGEM=/data/local/tmp/keep-copia-imagem.dex
    "$ADB" -s "$SERIAL" push "$T/imagem/classes.dex" "$COPIA_IMAGEM" >/dev/null
fi

# The QR the app draws for another device, read as a camera reads it.
xcrun swiftc -O -o "$T/le-qr" tools/le-qr.swift
ADB="$ADB" SERIAL="$SERIAL" APK="$APK" CODIGO="$CODIGO" IMPRESSAO="$IMPRESSAO" WORKSPACE="$WORKSPACE" MODO="$MODO" \
    MARCA="$T/marca" ANEXO_NOME="$ANEXO_NOME" ANEXO_LOCAL="$T/anexo.bin" KEEP="$KEEP" LE_QR="$T/le-qr" \
    COPIA_IMAGEM="$COPIA_IMAGEM" PASTA_ZOXIDE="$PASTA_ZOXIDE" CLAUDE_DE_VERDADE="$CLAUDE_DE_VERDADE" CODEX_DE_VERDADE="$CODEX_DE_VERDADE" \
    PORTA_SENHA="$PORTA_SENHA" CHAVE_SENHA="$T/host-senha" CHAVES_SENHA="$T/authorized_keys-senha" SENHA_TESTE="$SENHA_TESTE" \
    PERGUNTAS="$T/perguntas" node tools/android-e2e.mjs

echo "==> o computador depois"
wait "$PAREAR_PID" || true
PAREAR_PID=""
grep -q '^Pareado: keep-aparelho:' "$T/parear.log" || { echo "FALHOU: keep host parear não viu o aparelho"; cat "$T/parear.log"; exit 1; }
[ "$(grep -c . "$T/authorized_keys")" = 1 ] && grep -q '^restrict ecdsa-sha2-nistp256 .* keep-aparelho:' "$T/authorized_keys" \
    || { echo "FALHOU: authorized_keys"; cat "$T/authorized_keys"; exit 1; }
# The pairing by the password puts the device's key there too, in place of the one-use one, as the code does.
if [ "$MODO" = debug ]; then
    [ "$(grep -c . "$T/authorized_keys-senha")" = 1 ] &&
        grep -q '^restrict ecdsa-sha2-nistp256 .* keep-aparelho:' "$T/authorized_keys-senha" \
        || { echo "FALHOU: authorized_keys do servidor de senha"; cat "$T/authorized_keys-senha"; exit 1; }
fi
echo "OK: o app do Android no emulador ($MODO)"
