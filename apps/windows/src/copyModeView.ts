// Copy mode on a terminal (copyMode.ts): the rows read off xterm.js, the keys, the screen scrolled to the cursor,
// and what is drawn over the live terminal — the selection, the mode's cursor, and in the pane's top right corner a
// small indicator that says the mode (the Mac's CopyModeOverlay). Entered with Ctrl+Shift+Alt+C (the Mac's ⇧⌘C);
// any click, the keyboard going elsewhere or the terminal changing size leaves it, so the mouse selects as it always
// did. While it is off, nothing here touches a key.

import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { IBufferCell, Terminal } from "@xterm/xterm";
import { CopyMode, keyOf, type Row } from "./copyMode";
import type { TermView } from "./terminals";

interface Session {
  mode: CopyMode;
  layer: HTMLDivElement;
  indicator: HTMLDivElement;
  done: (() => void)[];
}

const sessions = new Map<TermView, Session>();

export const inCopyMode = (view: TermView) => sessions.has(view);

export function toggleCopyMode(view: TermView): void {
  if (sessions.has(view)) endCopyMode(view);
  else startCopyMode(view);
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

export function startCopyMode(view: TermView): void {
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
  const session: Session = { mode, layer, indicator, done: [] };
  sessions.set(view, session);
  // The person scrolled: the cursor and the selection are drawn where the rows now are.
  const scrolled = term.onScroll((top) => {
    if (top === session.mode.top) return;
    session.mode.scrolled(top, term.rows);
    draw(view, session);
  });
  const resized = term.onResize(() => endCopyMode(view));
  const click = () => endCopyMode(view);
  view.element.addEventListener("mousedown", click, true);
  const blur = () => endCopyMode(view);
  term.textarea?.addEventListener("blur", blur);
  session.done.push(
    () => scrolled.dispose(),
    () => resized.dispose(),
    () => view.element.removeEventListener("mousedown", click, true),
    () => term.textarea?.removeEventListener("blur", blur),
  );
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
  const effect = session.mode.press(key);
  if (effect.kind === "exit") endCopyMode(view);
  else if (effect.kind === "copy") {
    const text = effect.text;
    if (text) void writeText(text).catch(() => navigator.clipboard?.writeText(text));
    endCopyMode(view);
  } else show(view, session);
  return true;
}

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
