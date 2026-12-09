// Copy mode on a terminal (copyMode.ts): the rows read off xterm.js, the keys, the screen scrolled to the cursor,
// and what is drawn over the live terminal — the selection, the mode's cursor, and in the pane's top right corner a
// small indicator that says the mode (the Mac's CopyModeOverlay). Shared by the Windows app (Ctrl+Shift+Alt+C, the
// Mac's ⇧⌘C; any click, the keyboard going elsewhere or the terminal changing size leaves it, so the mouse selects
// as it always did) and the Android one (a finger on the terminal puts the cursor there, a finger held and moved
// chooses the stretch between, and the keys bar's own keys move it). While it is off, nothing here touches a key.

import type { IBufferCell, Terminal } from "@xterm/xterm";
import { CopyMode, keyOf, type Key, type Row } from "./copyMode";

/** A terminal on the screen: xterm.js, and the element it was opened in. */
export interface TermView {
  term: Terminal;
  element: HTMLElement;
}

/** What the app that uses it decides: where the copied text goes, and whether a click or the keyboard going
 *  elsewhere leaves the mode (a computer's) or a touch puts the cursor where the finger is (a phone's). */
export interface CopyOptions {
  copy: (text: string) => Promise<void> | void;
  touch?: boolean;
  /** Told when the mode ends, however it ends. */
  ended?: () => void;
}

interface Session {
  mode: CopyMode;
  layer: HTMLDivElement;
  indicator: HTMLDivElement;
  done: (() => void)[];
  options: CopyOptions;
  /** Where a finger held on a phone's screen was held (`holdAt`), in the window's pixels. */
  heldY?: number;
}

const sessions = new Map<TermView, Session>();

export const inCopyMode = (view: TermView) => sessions.has(view);

export function toggleCopyMode(view: TermView, options: CopyOptions): void {
  if (sessions.has(view)) endCopyMode(view);
  else startCopyMode(view, options);
}

/** The rows of the terminal, history first: a character per cell, "" for the right half of a wide one. A row of
 * plain ASCII is read whole; any other cell by cell, which is where widths live. */
export function readRows(term: Terminal): Row[] {
  const buffer = term.buffer.active;
  let cell: IBufferCell | undefined;
  const rows: Row[] = [];
  for (let y = 0; y < buffer.length; y++) {
    const line = buffer.getLine(y);
    let cells: string[] = [];
    if (line) {
      const text = line.translateToString(false);
      if (/^[\x20-\x7e]*$/.test(text)) cells = [...text];
      else {
        for (let x = 0; x < line.length; x++) {
          cell = line.getCell(x, cell);
          if (!cell) cells.push(" ");
          else cells.push(cell.getWidth() === 0 ? "" : cell.getChars() || " ");
        }
      }
    }
    rows.push({ cells, wrapped: buffer.getLine(y + 1)?.isWrapped ?? false });
  }
  return rows;
}

export function startCopyMode(view: TermView, options: CopyOptions): void {
  const term = view.term;
  const screen = view.element.querySelector<HTMLElement>(".xterm-screen");
  if (!screen || term.cols <= 0 || term.rows <= 0) return;
  const buffer = term.buffer.active;
  const mode = new CopyMode(
    readRows(term),
    term.cols,
    term.rows,
    { row: buffer.baseY + buffer.cursorY, col: buffer.cursorX },
    buffer.viewportY,
  );
  const layer = document.createElement("div");
  layer.className = "copy-mode-layer";
  screen.appendChild(layer);
  const indicator = document.createElement("div");
  indicator.className = "copy-mode-indicator";
  indicator.setAttribute("role", "status");
  indicator.setAttribute("aria-live", "polite");
  view.element.appendChild(indicator);
  const session: Session = { mode, layer, indicator, done: [], options };
  sessions.set(view, session);
  // The person scrolled: the cursor and the selection are drawn where the rows now are.
  const scrolled = term.onScroll((top) => {
    if (top === session.mode.top) return;
    session.mode.scrolled(top, term.rows);
    draw(view, session);
  });
  // A phone's bars and keyboard come and go, changing the rows on the screen: with the same columns the mode stays,
  // drawn on the rows there are now. Other columns rewrap the text under it, and it ends (a computer's: any size).
  const resized = term.onResize(({ cols, rows }) => {
    if (!options.touch || cols !== session.mode.columns) return endCopyMode(view);
    session.mode.scrolled(term.buffer.active.viewportY, rows);
    draw(view, session);
  });
  session.done.push(
    () => scrolled.dispose(),
    () => resized.dispose(),
  );
  if (options.touch) {
    // A finger puts the cursor where it touched; the keyboard coming and going on a phone says nothing.
    const touched = (e: PointerEvent) => {
      e.preventDefault();
      e.stopPropagation();
      placeCursor(view, e.clientX, e.clientY);
    };
    view.element.addEventListener("pointerdown", touched, true);
    session.done.push(() => view.element.removeEventListener("pointerdown", touched, true));
  } else {
    const click = () => endCopyMode(view);
    view.element.addEventListener("mousedown", click, true);
    const blur = () => endCopyMode(view);
    term.textarea?.addEventListener("blur", blur);
    session.done.push(
      () => view.element.removeEventListener("mousedown", click, true),
      () => term.textarea?.removeEventListener("blur", blur),
    );
  }
  show(view, session);
}

/** Out of copy mode: what was drawn goes, and the screen back to the bottom, where typing goes on. */
export function endCopyMode(view: TermView): void {
  const session = sessions.get(view);
  if (!session) return;
  sessions.delete(view);
  for (const undo of session.done) undo();
  session.layer.remove();
  session.indicator.remove();
  view.term.scrollToBottom();
  session.options.ended?.();
}

/** A key on its way into a terminal: true when copy mode took it, and the program must not hear it. */
export function copyModeKey(view: TermView, event: KeyboardEvent): boolean {
  const session = sessions.get(view);
  if (!session) return false;
  if (event.type !== "keydown") return true;
  const key = keyOf(event);
  // Nothing typed reaches the program, nor the window's own chord for the same key (Ctrl+V pastes, Ctrl+F finds):
  // a key the mode does not read is swallowed, not passed on.
  event.preventDefault();
  event.stopPropagation();
  if (!key) return true;
  pressCopyKey(view, key);
  return true;
}

/** A key of the mode (`copyMode.ts`'s notation), from a button instead of the keyboard: a phone's keys bar. */
export function pressCopyKey(view: TermView, key: Key): void {
  const session = sessions.get(view);
  if (!session) return;
  const effect = session.mode.press(key);
  if (effect.kind === "exit") endCopyMode(view);
  else if (effect.kind === "copy") {
    const text = effect.text;
    endCopyMode(view);
    if (text) void Promise.resolve(session.options.copy(text)).catch(() => {});
  } else show(view, session);
}

/** The cell under a point of a screen `box` showing `cols` × `height` cells from row `top` of `rowCount`: held to
 *  the rows on the screen that exist and the columns of the terminal (a finger touches only what it sees). */
export function cellAt(
  x: number,
  y: number,
  box: { left: number; top: number; width: number; height: number },
  cols: number,
  height: number,
  top: number,
  rowCount: number,
): { row: number; col: number } {
  const col = box.width > 0 ? Math.floor(((x - box.left) / box.width) * cols) : 0;
  const row = top + (box.height > 0 ? Math.floor(((y - box.top) / box.height) * height) : 0);
  const ultima = Math.max(top, Math.min(rowCount, top + height) - 1);
  return { row: Math.max(top, Math.min(ultima, row)), col: Math.max(0, Math.min(cols - 1, col)) };
}

/** The mode's cursor at the cell under a point of the screen (a finger), its selection following it. */
export function placeCursor(view: TermView, clientX: number, clientY: number): void {
  const session = sessions.get(view);
  const screen = session?.layer.parentElement;
  if (!session || !screen) return;
  const { mode } = session;
  mode.cursor = cellAt(clientX, clientY, screen.getBoundingClientRect(), mode.columns, view.term.rows, mode.top, mode.rows.length);
  draw(view, session);
}

/** A finger held on the screen (a phone's): a selection by character starts at the cell under it, the cursor there.
 *  Said back: what puts the cursor and the selection back as they were, for a touch that turns out not to have held. */
export function holdAt(view: TermView, clientX: number, clientY: number): () => void {
  const session = sessions.get(view);
  const screen = session?.layer.parentElement;
  if (!session || !screen) return () => {};
  const { mode } = session;
  const { cursor, anchor, selection } = mode;
  const { heldY } = session;
  mode.cursor = cellAt(clientX, clientY, screen.getBoundingClientRect(), mode.columns, view.term.rows, mode.top, mode.rows.length);
  mode.anchor = { ...mode.cursor };
  mode.selection = "chars";
  session.heldY = clientY;
  draw(view, session);
  return () => {
    if (sessions.get(view) !== session) return;
    Object.assign(mode, { cursor, anchor, selection });
    session.heldY = heldY;
    draw(view, session);
  };
}

/** Which way the screen rolls under a finger held at `heldY` and now at `y`: up (-1) within half a row of the screen's
 *  top or above it, down (1) likewise at its foot, else none; and only once the finger went half a row that way from
 *  where it was held, so one held on the first or the last row chooses along it without the screen running off. */
export function edgeOf(y: number, box: { top: number; height: number }, rows: number, heldY = y): -1 | 0 | 1 {
  const half = rows > 0 ? box.height / rows / 2 : 0;
  if (y < box.top + half && y < heldY - half) return -1;
  if (y > box.top + box.height - half && y > heldY + half) return 1;
  return 0;
}

/** The held finger moved to a point: the cursor under it, the selection from where it was held to there. Said back:
 *  which way the screen should roll to follow it past an edge (`edgeOf`), for the app to call `rollHeld` while it stays. */
export function dragTo(view: TermView, clientX: number, clientY: number): -1 | 0 | 1 {
  const session = sessions.get(view);
  const screen = session?.layer.parentElement;
  if (!session || !screen) return 0;
  const { mode } = session;
  const box = screen.getBoundingClientRect();
  mode.cursor = cellAt(clientX, clientY, box, mode.columns, view.term.rows, mode.top, mode.rows.length);
  draw(view, session);
  return edgeOf(clientY, box, view.term.rows, session.heldY);
}

/** A row more of the history (`way` -1) or of the screen's foot (1) for the held finger at a point: the screen rolls a
 *  line, and the cursor goes on following the finger. False at the end, where nothing is left to roll. */
export function rollHeld(view: TermView, way: -1 | 1, clientX: number, clientY: number): boolean {
  const session = sessions.get(view);
  if (!session) return false;
  const { mode } = session;
  const top = Math.min(Math.max(0, mode.top + way), Math.max(0, mode.rows.length - mode.height));
  if (top === mode.top) return false;
  mode.scrolled(top, view.term.rows);
  view.term.scrollToLine(top);
  dragTo(view, clientX, clientY);
  return true;
}

/** What the mode says of itself, for a phone's bar: the selection's kind and the count. */
export const copyModeStatus = (view: TermView) => sessions.get(view)?.mode.status ?? "";

/** The screen scrolled to where the cursor is, and the cursor, the selection and the indicator drawn. */
function show(view: TermView, session: Session): void {
  if (view.term.buffer.active.viewportY !== session.mode.top) view.term.scrollToLine(session.mode.top);
  draw(view, session);
}

function draw(view: TermView, session: Session): void {
  const { mode, layer, indicator } = session;
  const screen = layer.parentElement;
  indicator.textContent = mode.status;
  indicator.setAttribute("aria-label", `Modo de cópia: ${mode.status}`);
  if (!screen) return;
  const width = screen.clientWidth / view.term.cols;
  const height = screen.clientHeight / view.term.rows;
  const box = (className: string, row: number, from: number, to: number) => {
    const div = document.createElement("div");
    div.className = className;
    div.style.left = `${from * width}px`;
    div.style.top = `${(row - mode.top) * height}px`;
    div.style.width = `${(to - from + 1) * width}px`;
    div.style.height = `${height}px`;
    return div;
  };
  const shown = (row: number) => row >= mode.top && row < mode.top + mode.height;
  const parts = mode
    .highlighted()
    .filter((span) => shown(span.row))
    .map((span) => box("copy-mode-selection", span.row, span.from, span.to));
  if (shown(mode.cursor.row)) {
    const wide = mode.cell(mode.cursor.row, mode.cursor.col + 1) === "" && mode.cursor.col + 1 < mode.columns;
    parts.push(box("copy-mode-cursor", mode.cursor.row, mode.cursor.col, mode.cursor.col + (wide ? 1 : 0)));
  }
  layer.replaceChildren(...parts);
}
