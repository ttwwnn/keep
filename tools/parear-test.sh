#!/usr/bin/env bash
#
# Two computers paired by a code (docs/remoto.md): `keep host parear --encaminhar` on the one reached ("lá"),
# `keep host adicionar` on the other ("aqui"), through a real sshd; then the paired host used as a person uses it —
# its list, a forward, `keep host rm` — signing in with Keep's key and trusting only the code's host key.
#
#   tools/parear-test.sh          # SKIP_BUILD=1 uses target/debug as it is
#
# Both computers are this Mac: an sshd of the test's own on 127.0.0.1, with keys of its own, stands in for the one
# reached, with a daemon of the test's own there; each side has a config folder of the test's own (XDG_CONFIG_HOME),
# and ssh reads no config file (KEEP_SSH). Nothing of yours is touched, and ~/.ssh is checked to be as it was.
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=$(cd "${CARGO_TARGET_DIR:-target}" 2>/dev/null && pwd || echo "$PWD/target")
K=$TARGET/debug/keep
T=$(mktemp -d /tmp/keep-parear.XXXXXX)
PORT=$((20000 + RANDOM % 20000))
RPORT=$((PORT + 1)) LPORT=$((PORT + 2)) LPORT2=$((PORT + 3))
EU=$(id -un)
SSHD_PID="" PAREAR_PID="" HTTP_PID="" ENC_PID="" ENC2_PID=""
passou=0 falhas=0

fecha_mestre() { # the shared connection the paired host's `keep host testar` left open
    /usr/bin/ssh -F /dev/null -O exit -o "ControlPath=/tmp/keep-ssh-$(id -u)/%C" -p "$PORT" "$EU@127.0.0.1" 2>/dev/null || true
}
acabar() {
    for pid in $PAREAR_PID $HTTP_PID $ENC_PID $ENC2_PID; do kill "$pid" 2>/dev/null || true; done
    fecha_mestre
    if [ -S "$T/k.sock" ]; then
        pid=$(KEEP_SOCKET="$T/k.sock" "$K" ls --json 2>/dev/null | python3 -c 'import json,sys; print(json.load(sys.stdin)["daemon"]["pid"])' 2>/dev/null || true)
        [ -n "$pid" ] && kill "$pid" 2>/dev/null || true
    fi
    [ -n "$SSHD_PID" ] && kill "$SSHD_PID" 2>/dev/null || true
    rm -rf "$T"
}
trap acabar EXIT

check() { # name, expected, got
    if [ "$2" = "$3" ]; then
        echo "  ok    $1"
        passou=$((passou + 1))
    else
        echo "  FAIL  $1 (esperado: $2; veio: $3)"
        falhas=$((falhas + 1))
    fi
}
sim_nao() { if "$@" >/dev/null 2>&1; then echo sim; else echo não; fi; }
# With no terminal to ask on, whatever terminal runs the test: a session of its own.
sem_terminal() { python3 -c 'import os, sys; os.setsid(); os.execvp(sys.argv[1], sys.argv[1:])' "$@"; }
# What answers on a local port, or nothing: one try of 3 s.
le_porta() { curl -s --max-time 3 "http://127.0.0.1:$1/marca" 2>/dev/null || true; }
espera_porta() { # until something listens there, 15 s at most
    for _ in $(seq 150); do
        python3 -c 'import socket, sys; socket.create_connection(("127.0.0.1", int(sys.argv[1])), 0.2)' "$1" 2>/dev/null && return 0
        sleep 0.1
    done
    return 1
}
ssh_seu() { { cat "$HOME/.ssh/known_hosts" "$HOME/.ssh/config" "$HOME/.ssh/authorized_keys" 2>/dev/null || true; } | shasum | cut -c1-16; }
SSH_ANTES=$(ssh_seu)

if [ -z "${SKIP_BUILD:-}" ]; then
    echo "==> building keep and keepd"
    cargo build -p keep -p keepd
fi

echo "==> lá: sshd de teste em 127.0.0.1:$PORT"
ssh-keygen -q -t ed25519 -N '' -C teste -f "$T/host"
ssh-keygen -q -t ed25519 -N '' -C portao -f "$T/portao"
ssh-keygen -q -t ed25519 -N '' -C outro -f "$T/outro"
cp "$T/portao.pub" "$T/authorized_keys"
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
AllowTcpForwarding yes
SetEnv KEEP_SOCKET=$T/k.sock KEEPD_BIN=$TARGET/debug/keepd SHELL=/bin/sh HISTFILE=$T/historico
LogLevel ERROR
EOF
/usr/sbin/sshd -f "$T/sshd_config" -E "$T/sshd.log"
for _ in $(seq 50); do [ -s "$T/sshd.pid" ] && break; sleep 0.1; done
SSHD_PID=$(cat "$T/sshd.pid")
# The gate: a session there names the test's socket, never yours, before anything is let near it.
VISTO=$(ssh -F /dev/null -i "$T/portao" -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null \
    -o StrictHostKeyChecking=no -o LogLevel=ERROR -p "$PORT" "$EU@127.0.0.1" 'printf %s "$KEEP_SOCKET"')
[ "$VISTO" = "$T/k.sock" ] || { echo "FALHOU: o sshd de teste vê KEEP_SOCKET=\"$VISTO\", não o do teste"; exit 1; }
: >"$T/authorized_keys"

LA=(env XDG_CONFIG_HOME="$T/la" KEEP_SOCKET="$T/k.sock" KEEPD_BIN="$TARGET/debug/keepd" SHELL=/bin/sh HISTFILE="$T/historico")
"${LA[@]}" "$K" new trabalho-de-la </dev/null >/dev/null
printf %s marca-de-la >"$T/marca"
(cd "$T" && exec python3 -m http.server --bind 127.0.0.1 "$RPORT" >/dev/null 2>&1) &
HTTP_PID=$!

parear() { # log, then the options of keep host parear: the code it shows in CODIGO, the process in PAREAR_PID
    local log=$1
    shift
    "${LA[@]}" "$K" host parear --sem-qr --porta "$PORT" --endereco nao-existe.invalid --endereco 127.0.0.1 \
        --chaves "$T/authorized_keys" --chave-do-host "$T/host.pub" --nome servidor-teste "$@" </dev/null >"$log" 2>&1 &
    PAREAR_PID=$!
    for _ in $(seq 100); do grep -q '^keep-parear:' "$log" && break; sleep 0.1; done
    CODIGO=$(grep -m1 '^keep-parear:' "$log")
}
parear "$T/parear.log" --encaminhar
echo "==> o código: ${CODIGO:0:60}…"

AQUI=(env XDG_CONFIG_HOME="$T/aqui" KEEP_SSH="$T/ssh" KEEP_SOCKET="$T/aqui.sock")
printf '#!/bin/sh\nexec /usr/bin/ssh -F /dev/null "$@"\n' >"$T/ssh"
chmod 755 "$T/ssh"
HOSTS=$T/aqui/keep/hosts.json

echo "==> aqui: o que não pareia"
set +e
sem_terminal "${AQUI[@]}" "$K" host adicionar "$CODIGO" >"$T/a0.log" 2>&1
check "sem terminal para confirmar e sem --sim: recusado" 2 $?
# A code whose host key is another's: no address of it has that key, and nothing is written.
OUTRO_HK=$(awk '{print $2}' "$T/outro.pub" | tr '+/' '-_' | tr -d '=')
"${AQUI[@]}" "$K" host adicionar "$(printf %s "$CODIGO" | sed "s/hk=[^&]*/hk=$OUTRO_HK/")" --sim >"$T/a1.log" 2>&1
check "um código com a chave de outro computador não pareia" 5 $?
set -e
check "e diz por quê" sim "$(sim_nao grep -q 'quem respondeu não tem a chave do código' "$T/a1.log")"
check "nada gravado aqui" não "$(sim_nao test -e "$HOSTS")"
check "nada entrou lá" 1 "$(grep -c . "$T/authorized_keys")"

echo "==> aqui: keep host adicionar"
set +e
printf '%s\n' "$CODIGO" | "${AQUI[@]}" "$K" host adicionar - --sim >"$T/a2.log" 2>&1
check "pareado, pelo código na entrada" 0 $?
set -e
cat "$T/a2.log" | sed 's/^/        /'
set +e
wait "$PAREAR_PID"
check "lá, o keep host parear terminou bem" 0 $?
set -e
PAREAR_PID=""
check "pelo endereço que respondeu, depois do que não existe" sim \
    "$(sim_nao grep -q "^Pareado: servidor-teste → $EU@127.0.0.1, porta $PORT" "$T/a2.log")"
check "o Keep de lá responde pela chave do Keep" sim "$(sim_nao grep -q '^servidor-teste: o Keep de lá responde' "$T/a2.log")"
check "lá, o keep host parear viu" sim "$(sim_nao grep -q '^Pareado: keep-aparelho:' "$T/parear.log")"
MINHA=$(awk '{print $2}' "$T/aqui/keep/ssh/id_ed25519.pub")
check "lá, só a chave do Keep daqui, com encaminhamento e sem a de uso único" \
    "restrict,port-forwarding ssh-ed25519 $MINHA" "$(awk '{print $1, $2, $3}' "$T/authorized_keys")"
check "a chave do Keep daqui, só do usuário" "700 600" \
    "$(stat -f %Lp "$T/aqui/keep/ssh") $(stat -f %Lp "$T/aqui/keep/ssh/id_ed25519")"
check "o known_hosts do Keep tem a chave do código, pelo nome do host" \
    "keep.servidor-teste ssh-ed25519 $(awk '{print $2}' "$T/host.pub")" "$(cat "$T/aqui/keep/ssh/known_hosts")"
check "o host guarda a porta e o keep de lá" "$PORT $K" \
    "$(python3 -c 'import json,sys; h=json.load(open(sys.argv[1]))["hosts"][0]; print(h["pareado"]["porta"], h["pareado"]["keep"])' "$HOSTS")"
check "keep host ls diz que é pareado" sim "$(sim_nao sh -c "\"\${0}\" \"\$@\" | grep -q 'pareado, porta $PORT'" "${AQUI[@]}" "$K" host ls)"
set +e
"${AQUI[@]}" "$K" host adicionar "$CODIGO" --sim >"$T/a3.log" 2>&1
check "o código já usado não vale de novo" 1 $?
set -e

echo "==> aqui: o host pareado em uso"
fecha_mestre
check "a lista de lá" sim \
    "$(sim_nao sh -c "\"\${0}\" \"\$@\" | grep -q trabalho-de-la" "${AQUI[@]}" "$K" ls --host servidor-teste --json)"
"${AQUI[@]}" "$K" encaminhar -L "$LPORT:127.0.0.1:$RPORT" servidor-teste >"$T/enc.log" 2>&1 &
ENC_PID=$!
espera_porta "$LPORT" || true
check "uma porta de lá encaminhada para cá" marca-de-la "$(le_porta "$LPORT")"
kill "$ENC_PID" 2>/dev/null || true
ENC_PID=""

echo "==> outro computador, pareado sem --encaminhar"
fecha_mestre
parear "$T/parear2.log"
AQUI2=(env XDG_CONFIG_HOME="$T/aqui2" KEEP_SSH="$T/ssh" KEEP_SOCKET="$T/aqui2.sock")
set +e
"${AQUI2[@]}" "$K" host adicionar "$CODIGO" --sim >"$T/b.log" 2>&1
check "pareado" 0 $?
set -e
wait "$PAREAR_PID" || true
PAREAR_PID=""
check "lá, a chave dele só com restrict" "restrict ssh-ed25519 $(awk '{print $2}' "$T/aqui2/keep/ssh/id_ed25519.pub")" \
    "$(awk 'NR == 2 {print $1, $2, $3}' "$T/authorized_keys")"
"${AQUI2[@]}" "$K" encaminhar -L "$LPORT2:127.0.0.1:$RPORT" servidor-teste >"$T/enc2.log" 2>&1 &
ENC2_PID=$!
espera_porta "$LPORT2" || true
check "e nada se encaminha por ele" "" "$(le_porta "$LPORT2")"
kill "$ENC2_PID" 2>/dev/null || true
ENC2_PID=""

echo "==> aqui: keep host rm"
"${AQUI[@]}" "$K" host rm servidor-teste
check "o host e a chave dele saem do Keep" "0 0" \
    "$(grep -c servidor-teste "$HOSTS" || true) $(grep -c . "$T/aqui/keep/ssh/known_hosts" || true)"
check "o ~/.ssh de quem roda o teste ficou como estava" "$SSH_ANTES" "$(ssh_seu)"

echo "$passou passed, $falhas failed"
exit "$falhas"
