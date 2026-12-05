#!/usr/bin/env bash
#
# The shared mode of a Linux server (docs/modos-do-servidor.md) in a container: `keepd --sistema` as root, two users
# of the keep group, one out of it, and root.
#
#   tools/servidor-test.sh                 # builds dist/linux-<arch of this machine> first (tools/build-linux.sh)
#   SKIP_BUILD=1 tools/servidor-test.sh    # with the dist/linux-<arch> there is
#
# Needs docker (OrbStack on a Mac). What it proves: each user of the group gets a keepd of their own, running as
# them, with an environment of their own, in a folder only they enter, that nobody else reaches; one out of the group
# is refused by the service and keeps the personal mode, and so does root; a folder the service did not make is
# refused, not used. About a minute.
set -euo pipefail
cd "$(dirname "$0")/.."

ARCH=$(uname -m)
[ "$ARCH" = arm64 ] && ARCH=aarch64
DIST="dist/linux-$ARCH"
[ "${SKIP_BUILD:-0}" = 1 ] || tools/build-linux.sh "$ARCH"
[ -x "$DIST/keepd" ] || { echo "no $DIST/keepd"; exit 1; }
command -v docker >/dev/null || { echo "docker is required (OrbStack)"; exit 1; }

# The script goes as an argument, the container's input empty: nothing started in it can read the script's lines.
# SYS_PTRACE lets root read another user's /proc/<pid>/environ, which docker otherwise denies.
ROTEIRO=$(cat <<'EOF'
set -u
passou=0 falhas=0
check() { # name, expected, got
    if [ "$2" = "$3" ]; then echo "  ok    $1"; passou=$((passou + 1)); else echo "  FAIL  $1 (esperado: $2; veio: $3)"; falhas=$((falhas + 1)); fi
}
como() { su "$1" -s /bin/sh -c "$2" 2>&1; }
pid_do_daemon() { # the keepd that answers this user, as its list says
    como "$1" 'keep ls --json' | grep -o '"daemon":{[^}]*}' | grep -o '"pid":[0-9]*' | cut -d: -f2
}
dono_do_daemon() { # the user it runs as
    pid=$(pid_do_daemon "$1")
    [ -n "$pid" ] && stat -c %U "/proc/$pid"
}
filhos() { # the users the children of a process run as
    for p in /proc/[0-9]*; do
        [ "$(awk '/^PPid:/ {print $2}' "$p/status" 2>/dev/null)" = "$1" ] && stat -c %U "$p"
    done | sort -u | tr '\n' ' ' | sed 's/ $//'
}
install -m 755 /keep/keep /keep/keepd /usr/local/bin/
groupadd keep
useradd -m -s /bin/bash -G keep ana
useradd -m -s /bin/bash -G keep bia
useradd -m -s /bin/bash -G keep davi
useradd -m -s /bin/bash caio
ANA=$(id -u ana)
DAVI=$(id -u davi)

keepd --sistema >/tmp/sistema.log 2>&1 &
for _ in $(seq 100); do [ -S /run/keep/sistema.sock ] && break; sleep 0.05; done
check "the service socket: root's, for the group only" "root keep 660" "$(stat -c '%U %G %a' /run/keep/sistema.sock)"
check "u/: root's, crossed but not listed" "root 711" "$(stat -c '%U %a' /run/keep/u)"

como ana 'cd && keep new trabalho-da-ana' >/dev/null
check "ana's keepd runs as ana" ana "$(dono_do_daemon ana)"
check "in a folder only ana enters" "ana 700" "$(stat -c '%U %a' /run/keep/u/$ANA)"
check "listening there" yes "$([ -S /run/keep/u/$ANA/keep.sock ] && echo yes || echo no)"
check "ana sees her workspace" yes "$(como ana 'keep ls' | grep -q trabalho-da-ana && echo yes || echo no)"
pid=$(pid_do_daemon ana)
check "every uid of it ana's, none left of root" "$ANA $ANA $ANA $ANA" "$(awk '/^Uid:/ {print $2, $3, $4, $5}' /proc/$pid/status)"
check "its environment is ana's, made from the passwd" "HOME=/home/ana USER=ana" \
    "$(tr '\0' '\n' </proc/$pid/environ | grep -E '^(HOME|USER)=' | sort | tr '\n' ' ' | sed 's/ $//')"
check "and no root's group is left on it" no "$(grep -E '^Groups:.*\b0\b' /proc/$pid/status >/dev/null && echo yes || echo no)"
sleep 1
check "the shell of her tab runs as ana" ana "$(filhos "$pid")"

como bia 'keep new trabalho-da-bia' >/dev/null
check "bia gets another keepd, as bia" bia "$(dono_do_daemon bia)"
check "bia does not see ana's workspace" no "$(como bia 'keep ls' | grep -q trabalho-da-ana && echo yes || echo no)"
check "nor reaches ana's keepd" no \
    "$(como bia "KEEP_SOCKET=/run/keep/u/$ANA/keep.sock keep ls" | grep -q trabalho-da-ana && echo yes || echo no)"
check "nor lists u/" no "$(como bia 'ls /run/keep/u' >/dev/null 2>&1 && echo yes || echo no)"

check "caio, out of the group, cannot ask the service" no "$(como caio 'test -w /run/keep/sistema.sock' && echo yes || echo no)"
como caio 'keep new trabalho-do-caio' >/dev/null
check "and keeps the personal mode, his keepd as caio" caio "$(dono_do_daemon caio)"
check "with its socket in /tmp, not in the service's folder" yes \
    "$(ls /tmp/keep-caio.sock >/dev/null 2>&1 && [ ! -e /run/keep/u/$(id -u caio) ] && echo yes || echo no)"

keep new trabalho-do-root >/dev/null 2>&1
check "root keeps the personal mode too" root "$(pid=$(keep ls --json | grep -o '"daemon":{[^}]*}' | grep -o '"pid":[0-9]*' | cut -d: -f2); stat -c %U "/proc/$pid")"

# A folder the service did not make, there before davi asks: refused, and nothing started in it.
mkdir -m 755 /run/keep/u/$DAVI
check "a folder of somebody else's in u/ is refused" yes \
    "$(como davi 'keep ls' | grep -q 'não é uma pasta só de davi' && echo yes || echo no)"
check "and no keepd started for davi" no "$(for p in /proc/[0-9]*; do [ "$(stat -c %U $p 2>/dev/null)" = davi ] && echo $p; done | grep -q . && echo yes || echo no)"

echo "$passou passed, $falhas failed"
exit "$falhas"
EOF
)
docker run --rm --cap-add SYS_PTRACE -v "$PWD/$DIST:/keep:ro" debian:stable-slim bash -c "$ROTEIRO" </dev/null
