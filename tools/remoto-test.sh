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

# A server that takes only a password (docs/remoto.md), through the real ssh. An sshd run as you, without PAM, cannot
# check a password and refuses every one: what is proved is this side — ssh with nobody to answer it tries no
# password, and with one linked it asks `keep` (SSH_ASKPASS, no DISPLAY), which answers the question of this host, and
# ssh sends what it answered. The password is the test's, never one of yours; the Keychain is a folder of the test's.
echo "==> a server that takes only a password"
PORT_SENHA=$((PORT + 1))
cat >"$T/sshd_senha_config" <<EOF
Port $PORT_SENHA
ListenAddress 127.0.0.1
HostKey $T/host
PidFile $T/sshd_senha.pid
UsePAM no
StrictModes no
PasswordAuthentication yes
KbdInteractiveAuthentication no
PubkeyAuthentication no
LogLevel VERBOSE
EOF
cat >>"$T/ssh_config" <<EOF
Host keep-teste-senha
  HostName 127.0.0.1
  Port $PORT_SENHA
  User $(id -un)
  PubkeyAuthentication no
  UserKnownHostsFile $T/known_hosts
  StrictHostKeyChecking accept-new
EOF
/usr/sbin/sshd -f "$T/sshd_senha_config" -E "$T/sshd_senha.log"
for _ in $(seq 50); do [ -s "$T/sshd_senha.pid" ] && break; sleep 0.1; done
SSHD_SENHA_PID=$(cat "$T/sshd_senha.pid")
trap 'kill "$SSHD_SENHA_PID" 2>/dev/null; acabar' EXIT

mkdir -p "$T/ia/.claude/contas" "$T/ia/chaveiro" "$T/config"
cat >"$T/security" <<'EOF'
#!/bin/sh
OP="$1"; S=; X=
if [ "$OP" = -i ]; then
    IFS= read -r L; OP=${L%% *}
    S=$(printf %s "$L" | sed -n 's/.* -s "\([^"]*\)".*/\1/p'); X=$(printf %s "$L" | sed -n 's/.* -X "\([0-9a-fA-F]*\)".*/\1/p')
else
    while [ $# -gt 0 ]; do case "$1" in -s) shift; S="$1";; -X) shift; X="$1";; esac; shift; done
fi
F="$KEEP_IA_TESTE_CHAVEIRO/$S"
[ "$OP" = add-generic-password ] && { printf %s "$X" | xxd -r -p >"$F"; exit 0; }
[ -f "$F" ] || exit 44
[ "$OP" = delete-generic-password ] && { rm -f "$F"; exit 0; }
cat "$F"
EOF
chmod 755 "$T/security"
K=$TARGET/debug/keep
senha() {
    XDG_CONFIG_HOME=$T/config KEEP_SSH=$T/ssh KEEP_IA_HOME=$T/ia KEEP_IA_ESTADO=$T/ia/estado KEEP_IA_SECURITY=$T/security \
        KEEP_IA_TESTE_CHAVEIRO=$T/ia/chaveiro KEEP_IA_GERENTE_EXTERNO=0 "$K" "$@"
}
erro_de() { python3 -c 'import json,sys; v=json.load(sys.stdin); print(v.get("erro"), v.get("mensagem", ""))'; }
# Every failed login, whatever the way: OpenSSH 10 logs one whose askpass refused as `Failed none`.
tentativas() { grep -cE "Failed [a-z-]+ for $(id -un) from 127.0.0.1" "$T/sshd_senha.log" || true; }
# Where the keep counts the tries of a password at a destination: from nothing, whatever an earlier run left.
CONTADAS=/tmp/keep-ssh-$(id -u)/senha-keep-teste-senha
rm -f "$CONTADAS"

senha host add teste-senha keep-teste-senha >/dev/null
SEM=$( (senha host testar teste-senha --json || true) | erro_de)
case "$SEM" in senha*) ;; *) echo "FALHOU: sem senha ligada, o testar disse: $SEM"; exit 1 ;; esac
if [ "$(tentativas)" != 0 ]; then echo "FALHOU: sem senha ligada, o ssh tentou uma"; exit 1; fi
printf 'senha-do-teste-nao-e-de-ninguem\n' | senha ia senha guardar --nome "teste do sshd" >/dev/null
senha host senha teste-senha "teste do sshd" >/dev/null
COM=$( (senha host testar teste-senha --json || true) | erro_de)
case "$COM" in *"“teste do sshd” do Keep não entrou"*) ;; *) echo "FALHOU: com a senha, o testar disse: $COM"; exit 1 ;; esac
if [ "$(tentativas)" != 1 ]; then echo "FALHOU: o ssh não mandou a senha que o keep deu ($(tentativas) tentativas)"; exit 1; fi
echo "OK: o ssh de verdade pede a senha ao keep e a manda, uma vez"
# Refused, it goes once more and then no more — and ssh is not let ask for it, as a login whose askpass refuses fails
# there all the same — until it is linked again. Nor does the sshd shut the address out (PerSourcePenalties, on by
# default since OpenSSH 9.8, after about three failed logins).
for _ in 1 2; do (senha host testar teste-senha --json >/dev/null || true); done
if [ "$(tentativas)" != 2 ]; then echo "FALHOU: depois de recusada, $(tentativas) tentativas no sshd (esperava 2)"; exit 1; fi
senha host senha teste-senha "teste do sshd" >/dev/null
(senha host testar teste-senha --json >/dev/null || true)
if [ "$(tentativas)" != 3 ]; then echo "FALHOU: ligada de novo, $(tentativas) tentativas no sshd (esperava 3)"; exit 1; fi
if grep -q "drop connection" "$T/sshd_senha.log"; then echo "FALHOU: o sshd passou a recusar este endereço"; exit 1; fi
rm -f "$CONTADAS"
echo "OK: recusada duas vezes, a senha não vai mais ao sshd, nem por outra via, até ser ligada de novo"
echo "OK: o Keep de outro computador por um ssh de verdade"
