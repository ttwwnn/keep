// The terminal's screen as the lines a program wrote, its rows the terminal wrapped joined back, and where each
// character of them sits: what the links of the Windows app (apps/windows/src/links.ts) and of the Android one
// (apps/android/src/terminal.tsx) are read from.

import type { IBuffer, IBufferCell, ILink } from "@xterm/xterm";
import type { Piece } from "./urls";

/** How many rows of the screen a window of lines is made of, each side of the one asked about. */
const NEIGHBOURS = 3;
/** The longest a line is followed through the rows the terminal wrapped. */
const MAX_ROWS = 60;

/** Where a character of a line sits on the screen. */
export interface Cells {
  /** The buffer line, from 1. */
  y: number;
  /** The first cell it takes, from 0. */
  x: number;
  /** One past the last, which is the last from 1. */
  end: number;
}

/** A line as a program wrote it: the rows the terminal wrapped, joined. */
export interface Logical {
  text: string;
  cells: Cells[];
}

const groupStart = (buffer: IBuffer, y: number) => {
  while (y > 0 && buffer.getLine(y)?.isWrapped) y--;
  return y;
};

const groupEnd = (buffer: IBuffer, y: number) => {
  while (buffer.getLine(y + 1)?.isWrapped) y++;
  return y;
};

function logicalFrom(buffer: IBuffer, first: number, last: number, scratch: IBufferCell): Logical {
  let text = "";
  const cells: Cells[] = [];
  for (let y = first; y <= Math.min(last, first + MAX_ROWS); y++) {
    const line = buffer.getLine(y);
    if (!line) break;
    for (let x = 0; x < line.length; x++) {
      const cell = line.getCell(x, scratch);
      if (!cell) break;
      const width = cell.getWidth();
      // The second half of a wide character has no character of its own.
      if (width === 0) continue;
      const chars = cell.getChars() || " ";
      for (let i = 0; i < chars.length; i++) cells.push({ y: y + 1, x, end: x + width });
      text += chars;
    }
  }
  let n = text.length;
  while (n > 0 && text[n - 1] === " ") n--;
  return { text: text.slice(0, n), cells: cells.slice(0, n) };
}

/** The line holding buffer line `y`, with the lines above and below it. */
export function around(buffer: IBuffer, y: number): { lines: Logical[]; row: number } {
  const scratch = buffer.getNullCell();
  const first = groupStart(buffer, y);
  const last = groupEnd(buffer, y);
  const before: Logical[] = [];
  for (let top = first; before.length < NEIGHBOURS && top > 0; ) {
    const start = groupStart(buffer, top - 1);
    before.unshift(logicalFrom(buffer, start, top - 1, scratch));
    top = start;
  }
  const after: Logical[] = [];
  for (let bottom = last; after.length < NEIGHBOURS && buffer.getLine(bottom + 1); ) {
    const end = groupEnd(buffer, bottom + 1);
    after.push(logicalFrom(buffer, bottom + 1, end, scratch));
    bottom = end;
  }
  return { lines: [...before, logicalFrom(buffer, first, last, scratch), ...after], row: before.length };
}

/** The range on the screen that runs from the start of the first piece to the end of the last, from 1. */
export function rangeOf(lines: Logical[], pieces: Piece[]): ILink["range"] {
  const first = pieces[0];
  const last = pieces[pieces.length - 1];
  const from = lines[first.line].cells[first.start];
  const to = lines[last.line].cells[last.end - 1];
  return { start: { x: from.x + 1, y: from.y }, end: { x: to.end, y: to.y } };
}

/** The index in a line of the character at a cell, or -1 past its text. */
export function indexAt(line: Logical, y: number, column: number): number {
  return line.cells.findIndex((c) => c.y === y && c.x <= column && column < c.end);
}

/** Whether a line's last row reaches the edge of `cols` columns, give or take the margin a program keeps there (Claude
 *  Code keeps two): an address that ends there may go on in the next row. */
export function reachesEdge(line: Logical, cols: number): boolean {
  const last = line.cells[line.cells.length - 1];
  return last !== undefined && last.end >= cols - 3;
}
