#!/usr/bin/env python3
# A full-screen program that takes the wheel, as Claude Code's and the Codex's do (tools/android-e2e.mjs, "a rolagem
# num programa de tela cheia"): the alternate screen, its view moved a line per wheel step (an SGR mouse report, or,
# with --setas, the arrow key a terminal sends for the wheel when the mouse is not taken, as the Codex's alternate
# scroll has it), and the screen drawn again at each step. Each step goes to the log with when it came (ms since
# 1970), for the test to tell the steps sent while the finger moved from those of the slide after it.
#
#   android-e2e-tela-cheia.py LOG [--setas]      q quits

import os
import re
import sys
import termios
import time
import tty

LINHAS = 2000
PASSO = re.compile(rb"\x1b\[<(\d+);\d+;\d+[Mm]|\x1b[\[O]([AB])")


def desenha(topo: int) -> None:
    colunas, linhas = os.get_terminal_size(1)
    texto = "\x1b[H" + "\r\n".join(f"tela-{topo + i + 1}"[:colunas] + "\x1b[K" for i in range(linhas))
    os.write(1, texto.encode())


def main() -> None:
    registro = open(sys.argv[1], "a", buffering=1)
    setas = "--setas" in sys.argv[2:]
    antes = termios.tcgetattr(0)
    tty.setraw(0)
    os.write(1, b"\x1b[?1049h\x1b[?25l" + (b"\x1b[?1007h" if setas else b"\x1b[?1000h\x1b[?1006h"))
    topo = LINHAS - os.get_terminal_size(1)[1]
    desenha(topo)
    pendente = b""
    try:
        while True:
            lido = os.read(0, 4096)
            if not lido or b"q" in lido:
                break
            pendente += lido
            fim = 0
            for m in PASSO.finditer(pendente):
                fim = m.end()
                botao, seta = m.group(1), m.group(2)
                sobe = botao == b"64" or seta == b"A"
                if not (sobe or botao == b"65" or seta == b"B"):
                    continue
                topo = max(0, topo - 1) if sobe else min(LINHAS - 1, topo + 1)
                registro.write(f"{time.time() * 1000:.0f} {'sobe' if sobe else 'desce'}\n")
                desenha(topo)
            # What is left may be the start of a sequence split between two reads.
            pendente = pendente[fim:][-32:]
    finally:
        os.write(1, (b"\x1b[?1007l" if setas else b"\x1b[?1006l\x1b[?1000l") + b"\x1b[?25h\x1b[?1049l")
        termios.tcsetattr(0, termios.TCSADRAIN, antes)


main()
