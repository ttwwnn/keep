#!/usr/bin/env bash
#
# Tailscale on and off with the app (docs/android.md, "O Tailscale abre e fecha com o app") in the emulator, with a
# stand-in for it (tools/tailscale-de-mentira): a VPN that takes its time to come up and to go down, and a log of what
# it was asked. The computer, the emulator and the pairing are tools/android-e2e-controle.sh's.
#
#   tools/android-e2e-tailscale.sh [APK]    # by default the newest dist/Keep-*-debug.apk (android-build.sh --debug)
set -euo pipefail
cd "$(dirname "$0")/.."

export ANDROID_HOME=${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}
JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}
BT=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
JAR="$ANDROID_HOME/platforms/android-35/android.jar"
M=$(mktemp -d)
trap 'rm -rf "$M"' EXIT
export PATH="$JAVA_HOME/bin:$PATH"
"$BT/aapt2" link -o "$M/base.apk" -I "$JAR" --manifest tools/tailscale-de-mentira/AndroidManifest.xml
javac -nowarn --release 11 -cp "$JAR" -d "$M/classes" tools/tailscale-de-mentira/*.java
"$BT/d8" --min-api 28 --lib "$JAR" --output "$M" "$M"/classes/com/tailscale/ipn/*.class
(cd "$M" && zip -q base.apk classes.dex)
"$BT/zipalign" -f 4 "$M/base.apk" "$M/tailscale.apk"
keytool -genkeypair -keystore "$M/chave" -storepass mentira -alias m -keyalg RSA -dname CN=mentira 2>/dev/null
"$BT/apksigner" sign --ks "$M/chave" --ks-pass pass:mentira "$M/tailscale.apk"

TAILSCALE_APK="$M/tailscale.apk" KEEP_E2E_ENDERECO=100.64.9.9 KEEP_E2E_ROTEIRO=tools/android-e2e-tailscale.mjs \
    tools/android-e2e-controle.sh "$@"
