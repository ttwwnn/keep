#!/usr/bin/env python3
"""A conversa do Claude Code de verdade muda de conta sem a pergunta "This session belongs to another account".

Pedido de 08/12/2026: a aba trocada de conta parava nessa pergunta até alguém responder. Este roteiro usa duas contas
do Claude ligadas no Keep (as duas primeiras, ou DONO_A e DONO_B com os apelidos) e o Claude Code instalado:

1. um armazém de aba para cada conta (`keep ia preparar`, só o acesso), presos a processos `sleep` deste roteiro, sem
   o keepd (`KEEP_SOCKET` sem ninguém): nenhuma aba de verdade é tocada;
2. uma conversa curta na conta A (`claude -p`, Haiku);
3. sem o Keep, a mesma conversa retomada na conta B para na pergunta (a reprodução);
4. pela porta das abas (`keep ia rodar -- claude --resume <id>`), retomada na conta B: sem pergunta, o pedido sai pela
   conta B (a resposta, ou a tela de limite dela, que também prova o envio) e o transcrito passa a ser dela.

Gasta dois pedidos mínimos (um em cada conta). Uso: tools/dono-da-conversa-test.py [--keep=<launcher>].
Precisa do tmux. Os armazéns de teste saem na próxima rodada da renovação do Keep (a aba "acabou").
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

KEEP = next((a.split("=", 1)[1] for a in sys.argv[1:] if a.startswith("--keep=")), shutil.which("keep") or "keep")
CLAUDE = shutil.which("claude", path=str(Path.home() / ".local/bin")) or "claude"
TMUX = ["tmux", "-L", f"dono-teste-{os.getpid()}"]
PERGUNTA = "belongs to another account"


def ambiente(**extra):
    env = {k: v for k, v in os.environ.items()
           if not (k == "CLAUDECODE" or k.startswith("CLAUDE_CODE_") or k in ("CLAUDE_SECURESTORAGE_CONFIG_DIR", "KEEP_WORKSPACE", "KEEP_IA_ESCOLHA"))}
    env["KEEP_SOCKET"] = "/nonexistent/keep-dono-teste.sock"
    env.update(extra)
    return env


def keep(*args, **extra):
    r = subprocess.run([KEEP, "ia", *args], capture_output=True, text=True, env=ambiente(**extra))
    return json.loads(r.stdout.strip().splitlines()[-1])


def tela(nome):
    return subprocess.run([*TMUX, "capture-pane", "-p", "-t", nome], capture_output=True, text=True).stdout


def espera(nome, achou, segundos):
    fim = time.time() + segundos
    while time.time() < fim:
        t = tela(nome)
        if "Yes, I trust this folder" in t:
            # A pasta nova do roteiro: a pergunta vem com "No, exit" marcado.
            subprocess.run([*TMUX, "send-keys", "-t", nome, "Down"])
            time.sleep(0.3)
            subprocess.run([*TMUX, "send-keys", "-t", nome, "Enter"])
            time.sleep(1)
            continue
        if achou(t):
            return t
        time.sleep(0.5)
    return None


def sobe(nome, cwd, linha):
    subprocess.run([*TMUX, "new-session", "-d", "-s", nome, "-x", "160", "-y", "45", "-c", str(cwd)], check=True)
    exportar = " ".join(f"-u {k}" for k in os.environ if k == "CLAUDECODE" or k.startswith("CLAUDE_CODE_"))
    subprocess.run([*TMUX, "send-keys", "-t", nome, f"env {exportar} -u CLAUDE_SECURESTORAGE_CONFIG_DIR {linha}", "Enter"], check=True)


def falha(msg):
    print(f"FALHOU: {msg}")
    sys.exit(1)


def main():
    if not shutil.which("tmux"):
        falha("sem o tmux")
    contas = [c for c in keep("contas")["contas"] if c["engine"] == "claude" and not c.get("off") and c.get("roda")]
    pedidas = [os.environ.get("DONO_A"), os.environ.get("DONO_B")]
    if all(pedidas):
        contas = [next(c for c in contas if c["alias"] == p) for p in pedidas]
    if len(contas) < 2:
        falha("o roteiro precisa de duas contas do Claude ligadas no Keep")
    a, b = contas[:2]
    print(f"conta A: {a['alias']} ({a['key']}); conta B: {b['alias']} ({b['key']})")

    sonos = [subprocess.Popen(["sleep", "900"]) for _ in range(2)]
    cwd = Path(tempfile.mkdtemp(prefix="dono-teste-"))
    projeto = None
    try:
        armazens = []
        for conta, sono in zip((a, b), sonos):
            p = keep("preparar", "--ws=dono-teste", f"--shell={sono.pid}", f"--escolha={conta['orderKey']}")
            if not p.get("ok") or p.get("conta") != conta["orderKey"]:
                falha(f"o armazém da {conta['alias']} não ficou pronto: {p}")
            armazens.append(p["pasta"])

        r = subprocess.run(
            [CLAUDE, "-p", "Responda apenas: oi", "--model", "haiku", "--output-format", "json"],
            cwd=cwd, capture_output=True, text=True, env=ambiente(CLAUDE_SECURESTORAGE_CONFIG_DIR=armazens[0]), timeout=180,
        )
        sessao = json.loads(r.stdout)["session_id"]
        transcritos = list((Path.home() / ".claude/projects").glob(f"*/{sessao}.jsonl"))
        if not transcritos:
            falha("a conversa da conta A não foi gravada")
        projeto = transcritos[0].parent

        def ultimo_dono():
            donos = [json.loads(l) for l in transcritos[0].read_text().splitlines() if '"session-owner"' in l]
            return donos[-1]["accountUuid"] if donos else None

        if ultimo_dono() != a["key"]:
            falha(f"a conversa nasceu com o dono {ultimo_dono()}, não a conta A")
        print(f"conversa {sessao} na conta A")

        sobe("sem-keep", cwd, f"CLAUDE_SECURESTORAGE_CONFIG_DIR={armazens[1]} {CLAUDE} --resume {sessao} --model haiku")
        if not espera("sem-keep", lambda t: PERGUNTA in t, 40):
            falha("sem o Keep, a retomada na conta B não mostrou a pergunta:\n" + tela("sem-keep"))
        print("sem o Keep: a retomada na conta B para na pergunta (reproduzido)")
        subprocess.run([*TMUX, "kill-session", "-t", "sem-keep"])

        sobe(
            "com-keep", cwd,
            f"KEEP_WORKSPACE=dono-teste KEEP_SOCKET=/nonexistent/keep-dono-teste.sock CLAUDE_SECURESTORAGE_CONFIG_DIR={armazens[1]} "
            f"{KEEP} ia rodar -- {CLAUDE} --resume {sessao} --model haiku",
        )
        if not espera("com-keep", lambda t: "Responda apenas: oi" in t and "❯" in t.split("Responda apenas: oi")[-1], 40):
            falha("a conversa não voltou:\n" + tela("com-keep"))
        time.sleep(3)
        if PERGUNTA in tela("com-keep"):
            falha("pelo Keep, a pergunta apareceu:\n" + tela("com-keep"))
        if ultimo_dono() != b["key"]:
            falha(f"o transcrito não passou para a conta B (dono {ultimo_dono()})")
        subprocess.run([*TMUX, "send-keys", "-t", "com-keep", "Responda apenas: dois"])
        time.sleep(0.5)
        subprocess.run([*TMUX, "send-keys", "-t", "com-keep", "Enter"])
        saiu = espera("com-keep", lambda t: PERGUNTA in t or "dois" in t.split("Responda apenas: dois")[-1].lower() or "limit" in t.split("Responda apenas: dois")[-1], 90)
        if not saiu or PERGUNTA in saiu:
            falha("o pedido não saiu pela conta B:\n" + tela("com-keep"))
        resposta = saiu.split("Responda apenas: dois")[-1].splitlines()
        prova = next((l.strip() for l in resposta if "limit" in l or "dois" in l.lower()), "")
        print("pelo Keep: sem pergunta; o pedido saiu pela conta B:", prova)
        print("OK")
    finally:
        subprocess.run([*TMUX, "kill-server"], capture_output=True)
        time.sleep(3)  # o Claude grava o transcrito ao sair: a pasta dele sai depois
        for s in sonos:
            s.kill()
        shutil.rmtree(cwd, ignore_errors=True)
        if projeto and projeto.name.startswith("-") and "dono-teste-" in projeto.name:
            shutil.rmtree(projeto, ignore_errors=True)


if __name__ == "__main__":
    main()
