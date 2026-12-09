#!/usr/bin/env bash
#
# The Android app's APK (docs/android.md), one for every phone: arm64-v8a (every recent one), armeabi-v7a (the 32-bit
# ones) and x86_64 (the emulator of a PC with Intel or AMD). The debug one only for arm64-v8a: the emulator of an Apple
# Silicon Mac, where the tests run, runs nothing else.
#
#   tools/android-build.sh            # dist/Keep-<versão>.apk, signed for release, and its .sha256
#   tools/android-build.sh --debug    # dist/Keep-<versão>-debug.apk: the debug key, the WebView open to the
#                                     # inspector (tools/android-e2e.sh drives it); never published
#
# Each APK's libraries are read before it is kept (tools/android-abis.sh): one that fails never lands in dist/.
#
# The release key lives only on this Mac, outside the repository and its history: ~/.local/share/keep-android/
# assinatura.jks, its password in the login Keychain (service keep-android-assinatura). The first release build makes
# both. Lose them and the next APK no longer installs over this one: the app has to be removed first.
set -euo pipefail
cd "$(dirname "$0")/.."

DEBUG=""
[ "${1:-}" = "--debug" ] && DEBUG=1
ALVOS=(aarch64 armv7 x86_64)
ABIS=(arm64-v8a armeabi-v7a x86_64)
if [ -n "$DEBUG" ]; then
    ALVOS=(aarch64)
    ABIS=(arm64-v8a)
fi

export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}
export ANDROID_HOME=${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}
export NDK_HOME=${NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1)}
[ -d "$NDK_HOME" ] || { echo "falta o NDK (ANDROID_HOME/ndk/<versão>, ou NDK_HOME)"; exit 1; }
BT=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)

# The Keep's version, from the one place every PR raises it (as crates/keep-proto/build.rs reads it).
VERSAO=$(node -p 'require("./apps/windows/package.json").version')
mkdir -p dist
# Made and read under a name of its own, and put in its place only once read whole.
trap 'rm -f "dist/Keep-$VERSAO-debug.apk.novo" "dist/Keep-$VERSAO.apk.novo" "dist/Keep-$VERSAO.apk.novo.alinhado" "dist/Keep-$VERSAO.apk.novo.idsig"' EXIT

(
    cd apps/android
    [ -d node_modules ] || npm ci --no-audit --no-fund
    npx tauri android build --apk --target "${ALVOS[@]}" ${DEBUG:+--debug} --config "{\"version\":\"$VERSAO\"}"
)
SAIDA=apps/android/src-tauri/gen/android/app/build/outputs/apk/universal

if [ -n "$DEBUG" ]; then
    APK="dist/Keep-$VERSAO-debug.apk"
    cp "$SAIDA/debug/app-universal-debug.apk" "$APK.novo"
    tools/android-abis.sh "$APK.novo" "${ABIS[@]}"
    mv "$APK.novo" "$APK"
    echo "OK: $APK"
    exit 0
fi

CHAVES=$HOME/.local/share/keep-android
LOJA=$CHAVES/assinatura.jks
SERVICO=keep-android-assinatura
if [ ! -f "$LOJA" ]; then
    echo "==> a chave de assinatura, a primeira vez: $LOJA, a senha no Chaveiro ($SERVICO)"
    mkdir -p "$CHAVES"
    chmod 700 "$CHAVES"
    # Through security's input, not its command line, where any process could read it. Base64: no quote nor space.
    printf 'add-generic-password -U -a "%s" -s "%s" -w "%s"\n' "$USER" "$SERVICO" "$(openssl rand -base64 30)" |
        security -i
    KEEP_ASSINATURA=$(security find-generic-password -a "$USER" -s "$SERVICO" -w) \
        "$JAVA_HOME/bin/keytool" -genkeypair -keystore "$LOJA" -storetype PKCS12 -alias keep \
        -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Keep" \
        -storepass:env KEEP_ASSINATURA -keypass:env KEEP_ASSINATURA
    chmod 600 "$LOJA"
fi
KEEP_ASSINATURA=$(security find-generic-password -a "$USER" -s "$SERVICO" -w)
export KEEP_ASSINATURA

APK="dist/Keep-$VERSAO.apk"
NOVO="$APK.novo"
# Each library at a 16 KB boundary in the zip: Android maps it from the APK as it is, on phones of 16 KB pages too.
"$BT/zipalign" -f -P 16 4 "$SAIDA/release/app-universal-release-unsigned.apk" "$NOVO.alinhado"
"$BT/apksigner" sign --ks "$LOJA" --ks-pass env:KEEP_ASSINATURA --ks-key-alias keep --out "$NOVO" "$NOVO.alinhado"
rm -f "$NOVO.alinhado" "$NOVO.idsig"
"$BT/apksigner" verify --print-certs "$NOVO" | grep -E 'Signer #1 certificate (DN|SHA-256)'
tools/android-abis.sh "$NOVO" "${ABIS[@]}"
mv "$NOVO" "$APK"
(cd dist && shasum -a 256 "Keep-$VERSAO.apk" > "Keep-$VERSAO.apk.sha256")
echo "OK: $APK ($(cut -d' ' -f1 "$APK.sha256"))"
