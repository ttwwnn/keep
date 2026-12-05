#!/usr/bin/env bash
#
# The Android app's tests that run on this computer (docs/android.md):
#
#   - its core (apps/android/src-tauri/nucleo) against a real sshd of the test's own, run as you on 127.0.0.1 with
#     keys of its own, with this repository's keep and keepd behind it on a daemon of the test's own: pairing by the
#     code `keep host parear` shows, the list, a tab, the network dropping (cut, and gone quiet), a host key that is
#     not the paired one, a device key taken out of authorized_keys, a computer without keep;
#   - the page's own (vitest).
#
#   tools/android-test.sh
#
# KEEP_TESTE_BIN=<pasta> takes the keep and keepd there instead of building them.
#
# Nothing of yours is touched: not your authorized_keys (the sshd reads the test's), not your daemon (checked by its
# pid before any tab is opened). The app on a phone or an emulator: tools/android-build.sh, then docs/android.md.
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=$(cd "${CARGO_TARGET_DIR:-target}" 2>/dev/null && pwd || echo "$PWD/target")

if [ -z "${KEEP_TESTE_BIN:-}" ]; then
    echo "==> keep e keepd"
    cargo build -p keep -p keepd
fi
BIN=${KEEP_TESTE_BIN:-$TARGET/debug}

echo "==> o núcleo do app contra um sshd de verdade"
(cd apps/android/src-tauri && KEEP_TESTE_BIN="$BIN" cargo test -p keep-android-nucleo -- --test-threads=2)

echo "==> a página"
(cd apps/android && { [ -d node_modules ] || npm ci --no-audit --no-fund; } && npx tsc --noEmit && npx vitest run)

echo "OK: o app do Android neste computador"
