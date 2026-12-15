// Copy mode on a terminal (copyMode.ts): the rows read off xterm.js, the keys, the screen scrolled to the cursor,
// and what is drawn over the live terminal — the selection, the mode's cursor, and in the pane's top right corner a
// small indicator that says the mode (the Mac's CopyModeOverlay). Shared by the Windows app (Ctrl+Shift+Alt+C, the
// Mac's ⇧⌘C; any click, the keyboard going elsewhere or the terminal changing size leaves it, so the mouse selects
// as it always did) and the Android one, where it is chosen as a phone's own text is (as in WhatsApp): a finger held
// chooses the word under it, a handle at each end of the stretch drags that end, and a bar over it copies it or
// chooses everything; the keys bar's own keys move the cursor. While it is off, nothing here touches a key.

import type { IBufferCell, Terminal } from "@xterm/xterm";
import { CopyMode, keyOf, type Key, type Point, type Row } from "./copyMode";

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
  /** Where the cells are while the screen's rows are not a grid (a computer's lines flowing at a phone's width);
   *  null, or without it, the grid. */
  cells?: () => CellMap | null;
  /** A program that rolls its own screen (a phone's tab with the Claude Code, whose alternate screen has no history),
   *  asked for `rows` more of it, up (`way` -1) or down: true when it takes it, the rows that come told by `rowsCame`. */
  roll?: (way: -1 | 1, rows: number) => boolean;
  /** What of the screen is not the text's, left out of it: from which of its rows down, and how many of those are not
   *  drawn (a phone hides the text box a program draws, with its own in its place); null, or without it, nothing. */
  foot?: () => { from: number; hidden: number } | null;
}

/** A box in the window's pixels. */
export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Where a screen's cells are drawn when its rows flow rather than stand in a grid, as the app that lays them out
 *  says: the cell under a point, and the boxes a row's cells take, one a line they flow on. Rows count from the top
 *  of the screen, in the window's pixels. */
export interface CellMap {
  at(x: number, y: number): { row: number; col: number };
  boxes(row: number, from: number, to: number): Box[];
}

interface Session {
  mode: CopyMode;
  layer: HTMLDivElement;
  indicator: HTMLDivElement;
  done: (() => void)[];
  options: CopyOptions;
  /** Where a finger held on a phone's screen was held (`holdAt`), in the window's pixels. */
  heldY?: number;
  /** The word the held finger chose (`holdAt`): moved on, the finger takes the stretch from it, the word kept whole. */
  word?: { start: Point; end: Point };
  /** The rows a finger can choose now, of a program that rolls its own screen (`rowsCame`). */
  reach?: [number, number];
  /** A finger takes an end along (`holdAt`, `grabHandle`) until `letGo`: the bar over the stretch is out of its way. */
  dragging?: boolean;
  /** A phone's: the handles at the stretch's start and end, and the bar with Copiar and Selecionar tudo. Made once,
   *  and only moved: a finger on a handle taken out of the page would lose its moves. */
  handles?: [HTMLDivElement, HTMLDivElement];
  toolbar?: HTMLDivElement;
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

/** The mode's rows, for the app that pieces more of them together (`CopyOptions.roll`), in place. */
export const rowsOf = (view: TermView): Row[] | null => sessions.get(view)?.mode.rows ?? null;

/** The rows (`rowsOf`) changed by the app: `before` new ones over the first, the screen now at `top` with `height` of
 *  its rows the text's, and the ones a finger can choose (`reach`). The selection stays on the text it is on. */
export function rowsCame(view: TermView, came: { before: number; top: number; height: number; reach: [number, number] }): void {
  const session = sessions.get(view);
  if (!session) return;
  const { mode } = session;
  const moved = (p: Point): Point => ({ row: Math.min(p.row + came.before, mode.rows.length - 1), col: p.col });
  mode.cursor = moved(mode.cursor);
  if (mode.anchor) mode.anchor = moved(mode.anchor);
  if (session.word) session.word = { start: moved(session.word.start), end: moved(session.word.end) };
  session.reach = came.reach;
  mode.scrolled(came.top, came.height);
  draw(view, session);
}

/** How many of the screen's rows are the text's with the one at `top` on its first: all of them, but for the ones the
 *  app leaves out (`CopyOptions.foot`). */
function heightAt(term: Terminal, options: CopyOptions, rows: Row[], top: number): number {
  const foot = options.foot?.();
  return foot ? Math.max(1, Math.min(term.rows - foot.hidden, rows.length - top)) : term.rows;
}

export function startCopyMode(view: TermView, options: CopyOptions): void {
  const term = view.term;
  const screen = view.element.querySelector<HTMLElement>(".xterm-screen");
  if (!screen || term.cols <= 0 || term.rows <= 0) return;
  const buffer = term.buffer.active;
  const rows = readRows(term);
  const foot = options.foot?.();
  if (foot) rows.length = Math.max(1, Math.min(rows.length, buffer.baseY + foot.from));
  const mode = new CopyMode(
    rows,
    term.cols,
    heightAt(term, options, rows, buffer.viewportY),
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
    session.mode.scrolled(top, heightAt(term, options, mode.rows, top));
    draw(view, session);
  });
  // A phone's bars and keyboard come and go, changing the rows on the screen: with the same columns the mode stays,
  // drawn on the rows there are now. Other columns rewrap the text under it, and it ends (a computer's: any size).
  const resized = term.onResize(({ cols }) => {
    if (!options.touch || cols !== session.mode.columns) return endCopyMode(view);
    // Its own screen rolled by the program: where its rows went is told with the next ones (`rowsCame`).
    if (session.reach) return;
    const top = term.buffer.active.viewportY;
    session.mode.scrolled(top, heightAt(term, options, mode.rows, top));
    draw(view, session);
  });
  session.done.push(
    () => scrolled.dispose(),
    () => resized.dispose(),
  );
  if (options.touch) {
    // The app tells the fingers apart (a tap, a hold, a handle taken, the screen rolled); the keyboard coming and
    // going on a phone says nothing. The stretch's handles and its bar, on the screen with the cells.
    const handle = (end: "start" | "end") => {
      const div = document.createElement("div");
      div.className = `copy-mode-handle ${end}`;
      div.dataset.end = end;
      div.hidden = true;
      return div;
    };
    session.handles = [handle("start"), handle("end")];
    const bar = document.createElement("div");
    bar.className = "copy-mode-toolbar";
    bar.setAttribute("role", "toolbar");
    bar.setAttribute("aria-label", "Texto escolhido");
    bar.hidden = true;
    for (const [label, act] of [
      ["Copiar", () => pressCopyKey(view, { text: "y" })],
      ["Selecionar tudo", () => selectAll(view)],
    ] as const) {
      const button = document.createElement("button");
      button.type = "button";
      button.tabIndex = -1;
      button.textContent = label;
      button.addEventListener("click", act);
      bar.appendChild(button);
    }
    // A press on the bar is the bar's: it takes no focus, and xterm.js does not put its cursor there.
    bar.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
    });
    bar.addEventListener("pointerdown", (e) => e.stopPropagation());
    session.toolbar = bar;
    screen.append(...session.handles, bar);
    session.done.push(() => {
      for (const h of session.handles ?? []) h.remove();
      bar.remove();
    });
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
  // A phone's screen stays where the person left it, as its own text does.
  if (!session.options.touch) view.term.scrollToBottom();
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
  session.mode.cursor = cellUnder(view, session, screen, clientX, clientY);
  draw(view, session);
}

/** The cell under a point: where the app's map says, while the rows flow, else the grid's. */
function cellUnder(view: TermView, session: Session, screen: HTMLElement, x: number, y: number): Point {
  const { mode, reach } = session;
  const rows = view.term.rows;
  const map = session.options.cells?.();
  let cell: Point;
  if (!map) cell = cellAt(x, y, screen.getBoundingClientRect(), mode.columns, rows, mode.top, mode.rows.length);
  else {
    const at = map.at(x, y);
    const last = Math.max(mode.top, Math.min(mode.rows.length, mode.top + rows) - 1);
    cell = { row: Math.max(mode.top, Math.min(last, mode.top + at.row)), col: Math.max(0, Math.min(mode.columns - 1, at.col)) };
  }
  return reach ? { row: Math.max(reach[0], Math.min(reach[1], cell.row)), col: cell.col } : cell;
}

/** Where a row's cells `from` to `to` are drawn, in the screen's own pixels: one box in the grid, one a line they flow
 *  on while the app's map lays them out. */
function boxesOf(view: TermView, session: Session, screen: HTMLElement, row: number, from: number, to: number): Box[] {
  const map = session.options.cells?.();
  if (map) {
    const s = screen.getBoundingClientRect();
    // Each measure by name: a DOMRect's are getters, which a spread leaves behind.
    return map.boxes(row - session.mode.top, from, to).map((b) => ({ left: b.left - s.left, top: b.top - s.top, width: b.width, height: b.height }));
  }
  const width = screen.clientWidth / view.term.cols;
  const height = screen.clientHeight / view.term.rows;
  return [{ left: from * width, top: (row - session.mode.top) * height, width: (to - from + 1) * width, height }];
}

/** A finger held on the screen (a phone's): the word under it chosen (`CopyMode.wordAt`), the cursor at its end.
 *  Said back: what puts the cursor and the selection back as they were, for a touch that turns out not to have held. */
export function holdAt(view: TermView, clientX: number, clientY: number): () => void {
  const session = sessions.get(view);
  const screen = session?.layer.parentElement;
  if (!session || !screen) return () => {};
  const { mode } = session;
  const { cursor, anchor, selection } = mode;
  const { heldY, word } = session;
  const held = mode.wordAt(cellUnder(view, session, screen, clientX, clientY));
  session.word = held;
  mode.anchor = { ...held.start };
  mode.cursor = { ...held.end };
  mode.selection = "chars";
  session.heldY = clientY;
  session.dragging = true;
  draw(view, session);
  return () => {
    if (sessions.get(view) !== session) return;
    Object.assign(mode, { cursor, anchor, selection });
    Object.assign(session, { heldY, word, dragging: false });
    draw(view, session);
  };
}

const earlier = (a: Point, b: Point) => a.row < b.row || (a.row === b.row && a.col < b.col);

/** A finger on one of the stretch's handles (a phone's): the end it holds becomes the cursor, which `dragTo` takes
 *  along, the other end staying put. Said back: how far the finger is from the middle of that end's cell, to take off
 *  where it goes, as the handle hangs under the text the finger would hide; null with nothing chosen. */
export function grabHandle(view: TermView, end: "start" | "end", clientX: number, clientY: number): { dx: number; dy: number } | null {
  const session = sessions.get(view);
  const screen = session?.layer.parentElement;
  if (!session || !screen || !session.mode.anchor || session.mode.selection === "none") return null;
  const { mode } = session;
  const anchor = mode.anchor!;
  const [first, last] = earlier(mode.cursor, anchor) ? [mode.cursor, anchor] : [anchor, mode.cursor];
  [mode.anchor, mode.cursor] = end === "start" ? [last, first] : [first, last];
  const s = screen.getBoundingClientRect();
  const cell = boxesOf(view, session, screen, mode.cursor.row, mode.cursor.col, mode.cursor.col)[0];
  const x = s.left + (cell ? cell.left + cell.width / 2 : 0);
  const y = s.top + (cell ? cell.top + cell.height / 2 : 0);
  Object.assign(session, { word: undefined, heldY: y, dragging: true });
  draw(view, session);
  return { dx: clientX - x, dy: clientY - y };
}

/** The finger that took an end along is off the screen: the bar comes back over the stretch. */
export function letGo(view: TermView): void {
  const session = sessions.get(view);
  if (!session?.dragging) return;
  session.dragging = false;
  draw(view, session);
}

/** Everything chosen, the history too (the bar's Selecionar tudo). */
export function selectAll(view: TermView): void {
  const session = sessions.get(view);
  if (!session) return;
  session.mode.selectAll();
  session.word = undefined;
  draw(view, session);
}

/** How near the edge of what is in sight a held finger rolls the screen: a row, and never less than a fingertip. */
export const edgeZone = (row: number) => Math.max(row, 24);

/** Which way the screen rolls under a finger held at `heldY` and now at `y`, in what is in sight of the screen (`box`,
 *  rows of `row` px): up (-1) within the edge's zone of its top (`edgeZone`) or above it, down (1) likewise at its
 *  foot, else none; and only once the finger went half a row that way from where it was held, so one held on the first
 *  or the last row chooses along it without the screen running off. */
export function edgeOf(y: number, box: { top: number; height: number }, row: number, heldY = y): -1 | 0 | 1 {
  const zone = edgeZone(row);
  if (y < box.top + zone && y < heldY - row / 2) return -1;
  if (y > box.top + box.height - zone && y > heldY + row / 2) return 1;
  return 0;
}

/** How many rows a tick rolls for a finger `depth` px into the edge's zone (past the edge, more than the zone): one as
 *  it comes in, one more each half zone nearer the edge and beyond it, up to 6, as a phone's own text rolls faster the
 *  further the finger goes (pedido de 11/12/2026). */
export const rowsAtDepth = (depth: number, zone: number) =>
  Math.max(1, Math.min(6, 1 + Math.floor(Math.max(0, depth) / (zone / 2))));

/** What is in sight of a finger's screen, in the page's px: the part of the cells' box that a box rolling or cutting
 *  it shows (a computer's grid on a phone goes past it), a row's height, and that box. */
function sightOf(view: TermView, screen: HTMLElement) {
  const s = screen.getBoundingClientRect();
  const box = cutter(screen);
  const seen = inSight(s, box?.getBoundingClientRect() ?? s);
  return { top: s.top + seen.top, height: seen.bottom - seen.top, row: s.height / Math.max(1, view.term.rows), box };
}

/** The held finger moved to a point: the cursor under it, the selection from where it was held to there. Said back:
 *  which way the screen should roll to follow it past an edge (`edgeOf`), for the app to call `rollHeld` while it stays. */
export function dragTo(view: TermView, clientX: number, clientY: number): -1 | 0 | 1 {
  const session = sessions.get(view);
  const screen = session?.layer.parentElement;
  if (!session || !screen) return 0;
  const { mode } = session;
  const at = cellUnder(view, session, screen, clientX, clientY);
  // Past a line's end, its last cell: the blanks after it are not the text.
  at.col = Math.min(at.col, Math.max(0, mode.contentLength(at.row) - 1));
  const word = session.word;
  // From the held word, the stretch grows the way the finger goes and keeps the word whole.
  if (!word) mode.cursor = at;
  else if (earlier(at, word.start)) [mode.anchor, mode.cursor] = [{ ...word.end }, at];
  else if (earlier(at, word.end)) [mode.anchor, mode.cursor] = [{ ...word.start }, { ...word.end }];
  else [mode.anchor, mode.cursor] = [{ ...word.start }, at];
  draw(view, session);
  const seen = sightOf(view, screen);
  return edgeOf(clientY, seen, seen.row, session.heldY);
}

/** Rows more of the history (`way` -1) or of the screen's foot (1) for the held finger at a point: more the deeper it
 *  is in the edge's zone or past it (`rowsAtDepth`); a box that rolls the screen in it (a computer's grid on a phone)
 *  rolls first, then the history. The cursor goes on following the finger. False at the end, where nothing is left. */
export function rollHeld(view: TermView, way: -1 | 1, clientX: number, clientY: number): boolean {
  const session = sessions.get(view);
  const screen = session?.layer.parentElement;
  if (!session || !screen) return false;
  const { mode } = session;
  const at = sightOf(view, screen);
  const zone = edgeZone(at.row);
  const rows = rowsAtDepth(way < 0 ? at.top + zone - clientY : clientY - (at.top + at.height - zone), zone);
  if (at.box && /auto|scroll/.test(getComputedStyle(at.box).overflowY)) {
    const before = at.box.scrollTop;
    at.box.scrollTop += way * rows * at.row;
    if (at.box.scrollTop !== before) {
      dragTo(view, clientX, clientY);
      return true;
    }
  }
  if (session.options.roll?.(way, rows)) return true;
  const top = Math.min(Math.max(0, mode.top + way * rows), Math.max(0, mode.rows.length - mode.height));
  if (top === mode.top) return false;
  mode.scrolled(top, heightAt(view.term, session.options, mode.rows, top));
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
  const box = (className: string, row: number, from: number, to: number) =>
    boxesOf(view, session, screen, row, from, to).map((b) => {
      const div = document.createElement("div");
      div.className = className;
      Object.assign(div.style, { left: `${b.left}px`, top: `${b.top}px`, width: `${b.width}px`, height: `${b.height}px` });
      return div;
    });
  const shown = (row: number) => row >= mode.top && row < mode.top + mode.height;
  const spans = mode.highlighted();
  const parts = spans
    .filter((span) => shown(span.row))
    .flatMap((span) => box("copy-mode-selection", span.row, span.from, span.to));
  // On a phone, a stretch by character shows its handles instead of the cursor.
  const ends = !!session.handles && mode.selection === "chars";
  if (shown(mode.cursor.row) && !ends) {
    const wide = mode.cell(mode.cursor.row, mode.cursor.col + 1) === "" && mode.cursor.col + 1 < mode.columns;
    parts.push(...box("copy-mode-cursor", mode.cursor.row, mode.cursor.col, mode.cursor.col + (wide ? 1 : 0)));
  }
  layer.replaceChildren(...parts);
  if (!session.handles || !session.toolbar) return;
  // The handles say it, as on a phone's own text.
  indicator.hidden = ends;
  // The handles hang from the foot of the stretch's first and last cells, the start's to the left of it; one that
  // would go past the screen's side turns to the other (`flipped`), as a phone's do, and stays in the finger's reach.
  const first = spans[0];
  const last = spans[spans.length - 1];
  const [start, end] = session.handles;
  start.hidden = !ends || !first || !shown(first.row);
  end.hidden = !ends || !last || !shown(last.row);
  // The stretch's first cell's box and its last one's (the lines they flow on, while the rows flow).
  const head = first && boxesOf(view, session, screen, first.row, first.from, first.from)[0];
  const tail = last && boxesOf(view, session, screen, last.row, last.to, last.to).at(-1);
  if (!start.hidden && head) {
    start.classList.toggle("flipped", head.left < start.offsetWidth);
    Object.assign(start.style, { left: `${head.left}px`, top: `${head.top + head.height}px` });
  }
  if (!end.hidden && tail) {
    const x = tail.left + tail.width;
    end.classList.toggle("flipped", x + end.offsetWidth > screen.clientWidth);
    Object.assign(end.style, { left: `${x}px`, top: `${tail.top + tail.height}px` });
  }
  // The bar over the stretch, or under it with no room above, or at the top of what is in sight with neither on it;
  // away while a finger takes an end along.
  const bar = session.toolbar;
  bar.hidden = !first || !!session.dragging;
  if (bar.hidden) return;
  const room = 8;
  const s = screen.getBoundingClientRect();
  const seen = inSight(s, cutter(screen)?.getBoundingClientRect() ?? s);
  const fits = (y: number) => y >= seen.top && y + bar.offsetHeight <= seen.bottom;
  const above = (head ? head.top : 0) - bar.offsetHeight - room;
  const below = (tail ? tail.top + tail.height : 0) + end.offsetHeight + room;
  const top = shown(first.row) && fits(above) ? above : shown(last.row) && fits(below) ? below : seen.top + room;
  const oneLine = head && tail && first.row === last.row && head.top === tail.top;
  const middle = oneLine ? (head.left + tail.left + tail.width) / 2 : (seen.left + seen.right) / 2;
  const left = Math.max(seen.left, Math.min(seen.right - bar.offsetWidth, middle - bar.offsetWidth / 2));
  Object.assign(bar.style, { left: `${left}px`, top: `${top}px` });
}

/** The part of a screen at `screen` (the window's pixels) that the nearest box cutting it shows at `clip`, in the
 *  screen's own pixels: all of it, or a window over it (a phone showing a computer's grid at a font where it does not
 *  fit, the rest a finger away). */
export function inSight(
  screen: { left: number; top: number; width: number; height: number },
  clip: { left: number; top: number; width: number; height: number },
) {
  return {
    top: Math.max(0, clip.top - screen.top),
    bottom: Math.min(screen.height, clip.top + clip.height - screen.top),
    left: Math.max(0, clip.left - screen.left),
    right: Math.min(screen.width, clip.left + clip.width - screen.left),
  };
}

/** The nearest box around the screen that cuts what goes past it, if any. */
function cutter(screen: HTMLElement): HTMLElement | null {
  let box = screen.parentElement;
  while (box && !/auto|scroll|hidden|clip/.test(getComputedStyle(box).overflow)) box = box.parentElement;
  return box;
}
