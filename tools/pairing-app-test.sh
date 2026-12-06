#!/usr/bin/env bash
# The actual KeepDev window and the actual pairing helper, with a scratch
# daemon, host key, and authorized_keys. No real SSH account is changed.
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/scratch.sh
[[ ${SKIP_BUILD:-} == 1 ]] || ./tools/build-dev.sh

console=$(ioreg -n Root -d1 | awk '/"IOConsoleUsers" =/ {print}')
if [[ $console != *'"kCGSSessionOnConsoleKey"=Yes'* || $console == *'"CGSSessionScreenIsLocked"=Yes'* ]]; then
    echo "Teste de interface requer tela desbloqueada."
    exit 1
fi
if pgrep -x KeepDev >/dev/null; then
    echo "KeepDev está em uso; não vou iniciar outro teste de interface."
    exit 1
fi

T=$(mktemp -d /tmp/keep-pairing-ui.XXXXXX)
app_pid="" daemon_pid="" listener_pid=""
cleanup() {
    local status=$?
    if [[ $status != 0 && -f "$T/app.log" ]]; then
        if kill -0 "$app_pid" 2>/dev/null; then echo "KeepDev ainda estava rodando."; fi
        rg 'workspace|window|sidebar|dyld|error' "$T/app.log" | tail -12 || true
    fi
    for pid in $app_pid $daemon_pid $listener_pid; do kill "$pid" 2>/dev/null || true; done
    rm -rf "$T"
}
trap cleanup EXIT

APP="$T/KeepDev.app"
ditto "$(dev_app)" "$APP"
RES="$APP/Contents/Resources"
mv "$RES/keep" "$RES/keep-real"
export KEEP_PAIRING_TEST_DIR="$T"
cat > "$RES/keep" <<'SH'
#!/bin/sh
real="${0%/*}/keep-real"
testdir="$KEEP_PAIRING_TEST_DIR"
if [ "$*" = "host parear --pela-janela" ]; then
    exec "$real" "$@" --nome teste --endereco 127.0.0.1 --porta "$(cat "$testdir/port")" \
        --chaves "$testdir/authorized_keys" --chave-do-host "$testdir/host.pub"
fi
exec "$real" "$@"
SH
chmod +x "$RES/keep"
codesign --force --sign - "$APP"
swiftc tools/axpress.swift -o "$T/axpress"
ssh-keygen -qt ed25519 -N "" -f "$T/host"
echo '# outra chave' > "$T/authorized_keys"

# The helper needs a local listener before it will issue a code; this test
# does not need to let anyone log in.
python3 - "$T" <<'PY' &
from pathlib import Path
import socket, sys, time

root = Path(sys.argv[1])
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    (root / "port").write_text(str(s.getsockname()[1]))
    while not (root / "enable-ssh").exists():
        time.sleep(0.05)
    s.listen()
    (root / "ssh-ready").touch()
    while True:
        s.accept()[0].close()
PY
listener_pid=$!
export KEEP_SOCKET="$T/keep.sock" KEEP_STATE_DIR="$T/state" XDG_CONFIG_HOME="$T/config"
require_scratch_socket
mkdir -p "$KEEP_STATE_DIR" "$XDG_CONFIG_HOME"
printf '#!/bin/sh\nexec /bin/cat\n' > "$T/shell"
chmod +x "$T/shell"
SHELL="$T/shell" "$RES/keepd" >"$T/daemon.log" 2>&1 &
daemon_pid=$!
until_() {
    for _ in $(seq 60); do
        if "$@" >/dev/null 2>&1; then return; fi
        sleep 0.25
    done
    local status=0
    "$@" >/dev/null || status=$?
    printf 'Falhou a verificação %s (saída %s)\n' "$*" "$status"
    return 1
}
until_ test -S "$KEEP_SOCKET"
until_ test -s "$T/port"
"$RES/keep-real" new teste >/dev/null
cat > "$KEEP_STATE_DIR/windows.json" <<'JSON'
{"0":{"x":40,"y":100,"width":1000,"height":660,"workspaces":["teste"],"tab":{"workspace":"teste","root":1}}}
JSON

KEEP_TRACE=1 "$APP/Contents/MacOS/KeepDev" > "$T/app.log" 2>&1 &
app_pid=$!
ax() { "$T/axpress" KeepDev "$@"; }
without_qr() { ax frame pairing-qr-image >/dev/null; [[ $? == 1 ]]; }
until_ ax frame automation-email
until_ ax frame pair-cellphone
if [[ -n ${KEEP_PAIRING_SCREENSHOT:-} ]]; then
    KEEP_APP_NAME=KeepDev place_on_screen
    swiftc tools/mousedrag.swift -o "$T/window-id"
    window=$(KEEP_APP_NAME=KeepDev "$T/window-id" id)
    screencapture -x -l "$window" "$KEEP_PAIRING_SCREENSHOT"
fi
toolbar_buttons() {
    local email qr email_x email_y email_w email_h qr_x qr_y qr_w qr_h offset
    email=$(ax frame automation-email) && qr=$(ax frame pair-cellphone) || return 1
    read -r email_x email_y email_w email_h <<< "$email"
    read -r qr_x qr_y qr_w qr_h <<< "$qr"
    offset=$((2 * (qr_y - email_y) + qr_h - email_h))
    if [[ $qr_w -gt 0 && $email_w -gt 0 && $offset -ge -2 && $offset -le 2 &&
          $qr_x -ge $((email_x + email_w)) && $qr_x -le $((email_x + email_w + 16)) ]]; then
        return 0
    fi
    printf 'Envelope [%s], QR [%s]\n' "$email" "$qr" >&2
    return 1
}
until_ toolbar_buttons
echo "KeepDev: botão de QR ao lado do envelope."

ax press pair-cellphone
remote_notice() { ax value pairing-status | rg -q 'Acesso Remoto .* desligado'; }
until_ remote_notice
until_ without_qr
touch "$T/enable-ssh"
until_ test -f "$T/ssh-ready"
can_renew() { [[ $(ax enabled "Gerar outro") == 1 ]]; }
until_ can_renew
ax button "Gerar outro"
until_ ax frame pairing-qr-image

# Renew without leaving the panel, then close it without authorizing.
cp "$T/authorized_keys" "$T/old"
renewed() { ! cmp -s "$T/old" "$T/authorized_keys" && rg -q keep-parear- "$T/authorized_keys"; }
ax button "Gerar outro"
until_ renewed
until_ ax frame pairing-qr-image
[[ $(rg -c keep-parear- "$T/authorized_keys") == 1 ]]
ax button Fechar
until_ without_qr
closed() { [[ $(cat "$T/authorized_keys") == '# outra chave' ]]; }
until_ closed

# The same private channel closes the panel automatically after acceptance.
ax menu File "Parear o celular…"
until_ ax frame pairing-qr-image
pair_dir=$(find "$XDG_CONFIG_HOME/keep/parear" -mindepth 1 -maxdepth 1 -type d)
env -u KEEP_WORKSPACE -u CLAUDECODE "$RES/keep-real" host aceitar-aparelho \
    "${pair_dir##*/}" "$pair_dir" "$T/authorized_keys" < "$T/host.pub" >/dev/null
until_ without_qr
rg -q '^restrict .* keep-aparelho:' "$T/authorized_keys"
if rg -q 'keep-parear:1' "$T/app.log" "$T/daemon.log"; then
    echo "O código foi parar no log."
    exit 1
fi
echo "KeepDev: aviso de Acesso Remoto, QR visível, renovação, cancelamento e aceite conferidos."
