#!/usr/bin/env bash
#
# The Keep of another computer through a real ssh (docs/remoto.md): an sshd of the test's own, run as you on
# 127.0.0.1 with keys of its own, stands in for the server, and crates/keep/tests/remoto.rs runs through it — the
# real OpenSSH on both ends, the shared connection (ControlMaster), your login shell reading the command line.
#
#   tools/remoto-test.sh
#
# Nothing of yours is touched: the ssh reads only the test's config, and the daemon "there" is the test's own
# (SetEnv KEEP_SOCKET in the sshd's config), which is checked before anything is attached.
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=$(cd "${CARGO_TARGET_DIR:-target}" 2>/dev/null && pwd || echo "$PWD/target")
T=$(mktemp -d /tmp/keep-sshd.XXXXXX)
PORT=$((20000 + RANDOM % 20000))
SSHD_PID=""

acabar() {
    "$T/ssh" -O exit -o "ControlPath=/tmp/keep-ssh-$(id -u)/%C" keep-teste 2>/dev/null || true
    [ -n "$SSHD_PID" ] && kill "$SSHD_PID" 2>/dev/null || true
    rm -rf "$T"
}
trap acabar EXIT

echo "==> building keep and keepd"
cargo build -p keep -p keepd

ssh-keygen -q -t ed25519 -N '' -f "$T/host"
ssh-keygen -q -t ed25519 -N '' -f "$T/cliente"
cp "$T/cliente.pub" "$T/authorized_keys"
chmod 600 "$T/authorized_keys"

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
SetEnv KEEP_SOCKET=$T/remoto.sock KEEPD_BIN=$TARGET/debug/keepd SHELL=/bin/sh
LogLevel ERROR
EOF

cat >"$T/ssh_config" <<EOF
Host keep-teste
  HostName 127.0.0.1
  Port $PORT
  User $(id -un)
  IdentityFile $T/cliente
  IdentitiesOnly yes
  UserKnownHostsFile $T/known_hosts
  StrictHostKeyChecking accept-new
  BatchMode yes
EOF

# The pid of each connection is noted, as the test's own ssh notes it: killing one drops that connection.
cat >"$T/ssh" <<EOF
#!/bin/sh
printf '%s %s\n' "\$\$" "\$*" >> "\${KEEP_TESTE_LOG:-/dev/null}"
exec /usr/bin/ssh -F "$T/ssh_config" "\$@"
EOF
chmod 755 "$T/ssh"

echo "==> sshd on 127.0.0.1:$PORT"
/usr/sbin/sshd -f "$T/sshd_config" -E "$T/sshd.log"
for _ in $(seq 50); do [ -s "$T/sshd.pid" ] && break; sleep 0.1; done
SSHD_PID=$(cat "$T/sshd.pid")

# The gate: a session there must name the test's socket, never yours, before the test attaches to anything.
VISTO=$("$T/ssh" -o ControlMaster=no keep-teste 'printf %s "$KEEP_SOCKET"')
if [ "$VISTO" != "$T/remoto.sock" ]; then
    echo "FALHOU: a sessão do sshd de teste vê KEEP_SOCKET=\"$VISTO\", não o do teste; nada foi anexado"
    exit 1
fi

echo "==> crates/keep/tests/remoto.rs through it"
KEEP_TESTE_SSH="$T/ssh" KEEP_TESTE_HOST=keep-teste KEEP_TESTE_SOCKET_REMOTO="$T/remoto.sock" \
    cargo test -p keep --test remoto -- --test-threads=1
echo "OK: o Keep de outro computador por um ssh de verdade"
