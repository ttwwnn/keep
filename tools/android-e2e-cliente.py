#!/usr/bin/env python3
# The computer's window on a tab, for tools/android-e2e.mjs ("o tamanho da aba no computador"): the keep client
# attached to it in a terminal of COLS×ROWS, as the macOS app's surface runs it, its output read and thrown away
# until it is killed.
#
#   android-e2e-cliente.py KEEP WORKSPACE TAB COLS ROWS

import fcntl
import os
import pty
import struct
import sys
import termios

keep, workspace, aba, cols, rows = sys.argv[1:6]
pid, fd = pty.fork()
if pid == 0:
    # The size before the client starts: it attaches with the one its terminal has.
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", int(rows), int(cols), 0, 0))
    os.execv(keep, [keep, workspace, "--tab", aba])
while True:
    try:
        if not os.read(fd, 65536):
            break
    except OSError:
        break
