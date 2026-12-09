// The screen made shorter keeps what is under the cursor. xterm.js (6.0) drops the lines under the cursor when the
// screen gets shorter, blank or not (Buffer.resize: "The line is a blank line below the cursor, remove it"), and a
// program that leaves its cursor up in the screen and draws again only what changed never draws them again: the
// Claude Code 2.1.340 leaves it on the option under the pointer, and the hint under the options went for good when
// the keyboard made the screen shorter over a question (and the question's buttons with it, the question no longer
// read). As tmux does, the lines over the cursor go into the history instead, as many as it takes for the lines that
// go to be blank ones, and the cursor goes up with what it was on.
import type { Terminal } from "@xterm/xterm";

/** The insides of xterm (@xterm/xterm 6.0) this needs: writing at once, after what waits to be written, and not at
 *  the event loop's next turn; and the scrolling region and the cursor as the parser has them. */
interface Interno {
  _writeBuffer?: { writeSync?(dados: string): void };
  buffers?: { active?: { scrollTop: number; scrollBottom: number; x: number; y: number } };
}

/** How many lines over the cursor go into the history before a screen of `linhas` rows gets `novas`, fewer: enough
 *  for the lines xterm drops under the cursor (the last `vazias` of them blank) to be blank ones. Never the cursor's
 *  own line. */
export function quantasSobem(linhas: number, novas: number, cursor: number, vazias: number): number {
  const corte = linhas - novas;
  const abaixo = linhas - 1 - cursor;
  if (corte <= 0 || Math.min(corte, abaixo) <= vazias) return 0;
  return Math.min(cursor, corte - vazias);
}

/** Before the screen gets `novas` rows, fewer than it has: what is under the cursor stays, the top going into the
 *  history. Written to this screen only, never to the program. Only on the normal screen scrolling whole (an
 *  alternate screen's program draws all of it again, and a scrolling region would take its lines with it) and with
 *  the cursor not waiting at the line's end to wrap; without the insides of xterm as they are here, nothing. */
export function guardaOFundo(term: Terminal, novas: number): void {
  const core = (term as unknown as { _core?: Interno })._core;
  const escrita = core?._writeBuffer;
  if (!escrita || typeof escrita.writeSync !== "function" || !(novas < term.rows)) return;
  // What waits to be written, written now: the cursor read next is where the program left it. A NUL, which the
  // parser ignores: an empty chunk ends writeSync's loop early and leaves the next write's callback behind.
  escrita.writeSync("\0");
  const b = core.buffers?.active;
  const tela = term.buffer.active;
  if (!b || tela.type !== "normal" || b.scrollTop !== 0 || b.scrollBottom !== term.rows - 1 || b.x >= term.cols) return;
  const { x, y } = b;
  let vazias = 0;
  for (let l = term.rows - 1; l > y && !tela.getLine(tela.baseY + l)?.translateToString(true); l--) vazias++;
  const sobe = quantasSobem(term.rows, novas, y, vazias);
  // From the last row, a line feed per line takes the top one into the history; then the cursor, to where its line
  // went.
  if (sobe > 0) escrita.writeSync(`\x1b[${term.rows};1H${"\n".repeat(sobe)}\x1b[${y + 1 - sobe};${x + 1}H`);
}
