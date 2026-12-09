#!/usr/bin/env bash
#
# The native library of each ABI an APK carries, read as Android will load it (docs/android.md, "Compilar e
# instalar"): the right class and machine, its segments aligned to 16 KB on 64 bits and its place in the zip too
# (phones with 16 KB pages map it from the APK as it is), and nothing needed but the NDK's own libraries.
# tools/android-build.sh runs it on every APK it makes.
#
#   tools/android-abis.sh <apk> <abi>...    # e.g. dist/Keep-0.3.241.apk arm64-v8a armeabi-v7a x86_64
set -euo pipefail

APK=$1
shift
export ANDROID_HOME=${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}
NDK_HOME=${NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1)}
READELF=$(ls "$NDK_HOME"/toolchains/llvm/prebuilt/*/bin/llvm-readelf | head -1)
ZIPALIGN=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)/zipalign
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
unzip -q "$APK" 'lib/*' -d "$T"

# What every ABI's library may need: the NDK's stable libraries, there on every Android the app installs on.
DO_NDK=" libandroid.so libc.so libdl.so liblog.so libm.so "
falhas=0
falha() { echo "FALHOU: $*"; falhas=$((falhas + 1)); }

"$ZIPALIGN" -c -P 16 4 "$APK" >/dev/null || falha "$APK não alinha as bibliotecas a 16 KB no zip"
esperadas=" $* "
for pasta in "$T"/lib/*/; do
    abi=$(basename "$pasta")
    case $esperadas in *" $abi "*) ;; *) falha "$APK traz $abi, que não foi pedida" ;; esac
done
for abi in "$@"; do
    case $abi in
        arm64-v8a) classe=ELF64 maquina=AArch64 ;;
        armeabi-v7a) classe=ELF32 maquina=ARM ;;
        x86_64) classe=ELF64 maquina="Advanced Micro Devices X86-64" ;;
        *) falha "ABI desconhecida: $abi"; continue ;;
    esac
    antes=$falhas
    so="$T/lib/$abi/libkeep_android_lib.so"
    [ -f "$so" ] || { falha "$APK sem lib/$abi/libkeep_android_lib.so"; continue; }
    cabecalho=$("$READELF" -h "$so")
    grep -q "Class: *$classe\$" <<<"$cabecalho" || falha "$abi: não é $classe"
    grep -q "Machine: *$maquina\$" <<<"$cabecalho" || falha "$abi: a máquina não é $maquina"
    if [ "$classe" = ELF64 ]; then
        for alinhamento in $("$READELF" -lW "$so" | awk '$1 == "LOAD" { print $NF }'); do
            [ $((alinhamento)) -ge 16384 ] || { falha "$abi: um segmento alinhado a $alinhamento, não a 16 KB"; break; }
        done
    fi
    for lib in $("$READELF" -dW "$so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'); do
        case $DO_NDK in *" $lib "*) ;; *) falha "$abi: precisa de $lib, que não é do NDK" ;; esac
    done
    [ "$falhas" = "$antes" ] && echo "ok: $abi ($classe, $maquina, $(du -k "$so" | cut -f1) KB)"
done
[ "$falhas" = 0 ] || exit 1
