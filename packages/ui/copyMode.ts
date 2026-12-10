// The keyboard's copy mode, vim's way: a cursor over the pane's text — its history and its screen — moved by vim's
// keys, a selection made from it by character, by line or as a block, and the text it holds when yanked.
//
// Pure: the rows are read off xterm.js when the mode starts (`copyModeView.ts`), and what the mode does to the
// terminal — scroll it to `top`, draw the cursor and the selection over it, put the text on the clipboard — is the
// view's. The same rules as the Mac's (apps/macos/Sources/Keep/Model/CopyMode.swift), tested against the same
// cases (apps/windows/src/copyMode.cases.json, run by the Windows app's tests and the Mac's).

/** One row as the terminal has it: a character per cell — "" for the right half of a wide one, " " for a blank —
 * and whether it runs on into the next row (the terminal wrapped it there). */
export interface Row {
  cells: string[];
  wrapped?: boolean;
}

export interface Point {
  row: number;
  col: number;
}

export type Selection = "none" | "chars" | "lines" | "block";

export type Key =
  | { text: string }
  | { control: string }
  | { named: "escape" | "enter" | "backspace" | "up" | "down" | "left" | "right" | "pageUp" | "pageDown" | "home" | "end" };

export type Effect = { kind: "none" } | { kind: "exit" } | { kind: "copy"; text: string };

type Pending = { kind: "g" } | { kind: "find"; find: string } | null;

const NONE: Effect = { kind: "none" };
const before = (a: Point, b: Point) => a.row < b.row || (a.row === b.row && a.col < b.col);
const same = (a: Point, b: Point) => a.row === b.row && a.col === b.col;
const isBlank = (s: string) => s === " " || s === "\t" || s === " ";
const letters = /^[\p{L}\p{N}]/u;
/** What ends a word a finger chooses, besides a blank: xterm.js's `wordSeparator`. */
const SEPARATORS = "()[]{}',\"`";

export class CopyMode {
  readonly rows: Row[];
  /** The terminal's width, in cells: the cursor goes anywhere up to it, as in tmux. */
  readonly columns: number;
  height: number;
  cursor: Point;
  anchor: Point | null = null;
  selection: Selection = "none";
  /** The first row on screen: the view scrolls the terminal to it. */
  top: number;
  count: number | null = null;
  search: { forward: boolean; query: string } | null = null;
  /** Said in the indicator once, after a search found nothing. */
  note: string | null = null;
  private pending: Pending = null;
  private lastFind: { kind: string; char: string } | null = null;
  private lastSearch: { forward: boolean; query: string } | null = null;
  /** The column `j` and `k` keep to across rows; Infinity after `$`. */
  private want: number | null = null;

  constructor(rows: Row[], columns: number, height: number, cursor: Point, top: number) {
    this.rows = rows.length ? rows : [{ cells: [] }];
    this.columns = Math.max(1, columns);
    this.height = Math.max(1, height);
    this.cursor = this.clamp(cursor);
    this.top = Math.min(Math.max(0, top), Math.max(0, this.rows.length - this.height));
    this.reveal();
  }

  /** The screen showed something else: the person scrolled it. The cursor stays where it was. */
  scrolled(top: number, height: number): void {
    this.height = Math.max(1, height);
    this.top = Math.min(Math.max(0, top), Math.max(0, this.rows.length - this.height));
  }

  // ---------------------------------------------------------------- keys

  press(key: Key): Effect {
    this.note = null;
    try {
      return this.handle(key);
    } finally {
      // The screen follows the cursor after every key, whatever it did.
      this.reveal();
    }
  }

  private handle(key: Key): Effect {
    if (this.search) return this.typeSearch(key);
    const text = "text" in key ? key.text : null;
    const control = "control" in key ? key.control : null;
    const named = "named" in key ? key.named : null;
    if (this.pending?.kind === "find") {
      const kind = this.pending.find;
      this.pending = null;
      if (text !== null && [...text].length === 1) {
        this.lastFind = { kind, char: text };
        this.repeatFind(kind, text, this.take(), false);
      }
      this.count = null;
      return NONE;
    }
    if (this.pending?.kind === "g") {
      this.pending = null;
      if (text === "g") {
        const line = this.count !== null ? this.count - 1 : 0;
        this.count = null;
        this.go(line, true);
      }
      this.count = null;
      return NONE;
    }
    if (text !== null && /^[0-9]$/.test(text) && (text !== "0" || this.count !== null)) {
      this.count = Math.min((this.count ?? 0) * 10 + Number(text), 1_000_000);
      return NONE;
    }
    const is = (...names: string[]) =>
      names.some((n) => n === text || n === `<C-${control}>` || n === `<${named}>`);
    if (is("<escape>", "<C-c>", "q")) return { kind: "exit" };
    if (is("y", "<enter>")) {
      return { kind: "copy", text: this.selection === "none" ? this.lineText(this.cursor.row) : this.selectedText() };
    }
    if (is("h", "<left>", "<backspace>")) this.moveColumn(-this.take());
    else if (is("l", "<right>", " ")) this.moveColumn(this.take());
    else if (is("j", "<down>", "<C-n>")) this.moveRow(this.take());
    else if (is("k", "<up>", "<C-p>")) this.moveRow(-this.take());
    else if (is("0", "<home>")) this.setColumn(0);
    else if (is("^")) this.setColumn(this.firstBlank(this.cursor.row));
    else if (is("$", "<end>")) {
      this.moveRow(this.take() - 1);
      this.setColumn(Math.max(0, this.contentLength(this.cursor.row) - 1));
      this.want = Infinity;
    } else if (is("w", "W")) this.repeatMotion(() => this.wordForward(text === "W"));
    else if (is("b", "B")) this.repeatMotion(() => this.wordBackward(text === "B"));
    else if (is("e", "E")) this.repeatMotion(() => this.wordEnd(text === "E"));
    else if (is("g")) {
      this.pending = { kind: "g" };
      return NONE;
    } else if (is("G")) {
      const line = this.count !== null ? this.count - 1 : this.rows.length - 1;
      this.count = null;
      this.go(line, true);
    } else if (is("<C-u>")) this.page(-Math.max(1, Math.floor(this.height / 2)) * this.take());
    else if (is("<C-d>")) this.page(Math.max(1, Math.floor(this.height / 2)) * this.take());
    else if (is("<C-b>", "<pageUp>")) this.page(-this.height * this.take());
    else if (is("<C-f>", "<pageDown>")) this.page(this.height * this.take());
    else if (is("H")) this.go(this.top + Math.min(this.take() - 1, this.height - 1), true);
    else if (is("M")) {
      this.count = null;
      this.go(this.top + Math.floor((Math.min(this.height, this.rows.length - this.top) - 1) / 2), true);
    } else if (is("L")) this.go(this.top + this.height - Math.min(this.take(), this.height), true);
    else if (is("v")) this.select("chars");
    else if (is("V")) this.select("lines");
    else if (is("<C-v>")) this.select("block");
    else if (is("o")) {
      if (this.anchor) [this.anchor, this.cursor] = [this.cursor, this.anchor];
    } else if (is("f", "F", "t", "T")) {
      this.pending = { kind: "find", find: text! };
      return NONE;
    } else if (is(";")) {
      if (this.lastFind) this.repeatFind(this.lastFind.kind, this.lastFind.char, this.take(), true);
    } else if (is(",")) {
      if (this.lastFind) {
        const reversed = ({ f: "F", F: "f", t: "T", T: "t" } as Record<string, string>)[this.lastFind.kind];
        this.repeatFind(reversed ?? this.lastFind.kind, this.lastFind.char, this.take(), true);
      }
    } else if (is("/")) this.search = { forward: true, query: "" };
    else if (is("?")) this.search = { forward: false, query: "" };
    else if (is("n")) {
      if (this.lastSearch) this.find(this.lastSearch.query, this.lastSearch.forward, this.take());
    } else if (is("N")) {
      if (this.lastSearch) this.find(this.lastSearch.query, !this.lastSearch.forward, this.take());
    }
    this.count = null;
    return NONE;
  }

  private typeSearch(key: Key): Effect {
    const typing = this.search!;
    if (("named" in key && key.named === "escape") || ("control" in key && key.control === "c")) {
      this.search = null;
    } else if ("named" in key && key.named === "enter") {
      this.search = null;
      const query = typing.query || this.lastSearch?.query || "";
      if (query) {
        this.lastSearch = { forward: typing.forward, query };
        this.find(query, typing.forward, this.take());
      }
    } else if ("named" in key && key.named === "backspace") {
      if (!typing.query) this.search = null;
      else this.search = { ...typing, query: [...typing.query].slice(0, -1).join("") };
    } else if ("text" in key) {
      this.search = { ...typing, query: typing.query + key.text };
    }
    return NONE;
  }

  /** The count typed, or one; taken, so the next key starts afresh. */
  private take(): number {
    const n = Math.max(1, this.count ?? 1);
    this.count = null;
    return n;
  }

  private repeatMotion(motion: () => Point | null): void {
    for (let i = this.take(); i > 0; i--) {
      const next = motion();
      if (!next) break;
      this.cursor = next;
    }
    this.want = null;
  }

  // ---------------------------------------------------------------- moving

  private clamp(p: Point): Point {
    const row = Math.min(Math.max(0, p.row), this.rows.length - 1);
    let col = Math.min(Math.max(0, p.col), this.columns - 1);
    // Never on the right half of a wide character.
    while (col > 0 && this.cell(row, col) === "") col--;
    return { row, col };
  }

  private moveColumn(by: number): void {
    let col = this.cursor.col;
    const step = by < 0 ? -1 : 1;
    for (let i = Math.abs(by); i > 0; i--) {
      let next = col + step;
      while (next > 0 && next < this.columns && this.cell(this.cursor.row, next) === "") next += step;
      if (next < 0 || next >= this.columns) break;
      col = next;
    }
    this.cursor = this.clamp({ row: this.cursor.row, col });
    this.want = null;
  }

  private setColumn(col: number): void {
    this.cursor = this.clamp({ row: this.cursor.row, col });
    this.want = null;
  }

  private moveRow(by: number): void {
    const aim = this.want ?? this.cursor.col;
    this.want = aim;
    const row = Math.min(Math.max(0, this.cursor.row + by), this.rows.length - 1);
    const col = aim === Infinity ? Math.max(0, this.contentLength(row) - 1) : aim;
    this.cursor = this.clamp({ row, col });
  }

  private go(line: number, firstBlank: boolean): void {
    const row = Math.min(Math.max(0, line), this.rows.length - 1);
    this.cursor = this.clamp({ row, col: firstBlank ? this.firstBlank(row) : 0 });
    this.want = null;
  }

  /** Half a screen, or a whole one: the screen and the cursor move together, as in vim. */
  private page(by: number): void {
    const most = Math.max(0, this.rows.length - this.height);
    this.top = Math.min(Math.max(0, this.top + by), most);
    const row = Math.min(Math.max(0, this.cursor.row + by), this.rows.length - 1);
    const col = this.want === null || this.want === Infinity ? this.cursor.col : this.want;
    this.cursor = this.clamp({ row, col });
  }

  /** The screen follows the cursor, the least it can. */
  private reveal(): void {
    if (this.cursor.row < this.top) this.top = this.cursor.row;
    if (this.cursor.row >= this.top + this.height) this.top = this.cursor.row - this.height + 1;
    this.top = Math.min(Math.max(0, this.top), Math.max(0, this.rows.length - this.height));
  }

  private select(kind: Selection): void {
    if (this.selection === kind) {
      this.selection = "none";
      this.anchor = null;
    } else {
      if (this.selection === "none") this.anchor = { ...this.cursor };
      this.selection = kind;
    }
  }

  // ---------------------------------------------------------------- cells and words

  cell(row: number, col: number): string {
    const cells = this.rows[row]?.cells;
    if (!cells || col < 0) return " ";
    return col < cells.length ? cells[col] : " ";
  }

  /** How many cells hold something, trailing blanks not counted. */
  contentLength(row: number): number {
    const cells = this.rows[row]?.cells;
    if (!cells) return 0;
    let end = cells.length;
    while (end > 0 && (isBlank(cells[end - 1]) || cells[end - 1] === "")) end--;
    return end;
  }

  private firstBlank(row: number): number {
    const end = this.contentLength(row);
    let col = 0;
    while (col < end && isBlank(this.cell(row, col))) col++;
    return col < end ? col : 0;
  }

  /** 0 blank, 1 a word's character (letters, digits, `_`), 2 anything else; with `big`, 1 for whatever is not
   * blank (vim's WORD). */
  private kind(p: Point, big: boolean): number {
    if (p.col >= this.contentLength(p.row)) return 0;
    const s = this.cell(p.row, p.col);
    if (isBlank(s) || s === "") return 0;
    if (big || s === "_" || letters.test(s)) return 1;
    return 2;
  }

  private limit(row: number): number {
    const r = this.rows[row];
    return r.wrapped ? Math.max(r.cells.length, 1) : Math.max(this.contentLength(row), 1);
  }

  /** The cell after `p` in reading order — skipping the right halves of wide characters — and whether a line ended
   * in between (a row that did not wrap: as good as a blank between words). */
  private after(p: Point): [Point, boolean] | null {
    const limit = this.limit(p.row);
    let col = p.col + 1;
    while (col < limit && this.cell(p.row, col) === "") col++;
    if (col < limit) return [{ row: p.row, col }, false];
    if (p.row + 1 >= this.rows.length) return null;
    return [{ row: p.row + 1, col: 0 }, !this.rows[p.row].wrapped];
  }

  private before(p: Point): [Point, boolean] | null {
    let col = Math.min(p.col, Math.max(this.contentLength(p.row), 1)) - 1;
    while (col > 0 && this.cell(p.row, col) === "") col--;
    if (col >= 0 && p.col > 0) return [{ row: p.row, col }, false];
    if (p.row <= 0) return null;
    const up = p.row - 1;
    let last = this.limit(up) - 1;
    while (last > 0 && this.cell(up, last) === "") last--;
    return [{ row: up, col: last }, !this.rows[up].wrapped];
  }

  /** An empty line, which `w` and `b` stop on as vim does: a row with nothing on it that is a line of its own. */
  private isEmptyLine(p: Point): boolean {
    return p.col === 0 && this.contentLength(p.row) === 0 && (p.row === 0 || !this.rows[p.row - 1].wrapped);
  }

  /** `w`: the start of the next word, or the next empty line. */
  wordForward(big: boolean): Point | null {
    let p = this.cursor;
    const start = this.kind(p, big);
    if (start !== 0) {
      for (let step = this.after(p); step; step = this.after(p)) {
        p = step[0];
        if (step[1] || this.kind(p, big) !== start) break;
      }
      if (same(p, this.cursor)) return null;
    }
    while (this.kind(p, big) === 0) {
      if (!same(p, this.cursor) && this.isEmptyLine(p)) return p;
      const step = this.after(p);
      if (!step) return same(p, this.cursor) ? null : p;
      p = step[0];
    }
    return p;
  }

  /** `e`: the end of this word, or of the next. */
  wordEnd(big: boolean): Point | null {
    const first = this.after(this.cursor);
    if (!first) return null;
    let p = first[0];
    while (this.kind(p, big) === 0) {
      const step = this.after(p);
      if (!step) return null;
      p = step[0];
    }
    const k = this.kind(p, big);
    for (let step = this.after(p); step && !step[1] && this.kind(step[0], big) === k; step = this.after(p)) {
      p = step[0];
    }
    return p;
  }

  /** `b`: the start of this word, or of the one before, or the empty line before. */
  wordBackward(big: boolean): Point | null {
    const first = this.before(this.cursor);
    if (!first) return null;
    let p = first[0];
    while (this.kind(p, big) === 0) {
      if (this.isEmptyLine(p)) return p;
      const step = this.before(p);
      if (!step) return p;
      p = step[0];
    }
    const k = this.kind(p, big);
    for (let step = this.before(p); step && !step[1] && this.kind(step[0], big) === k; step = this.before(p)) {
      p = step[0];
    }
    return p;
  }

  // ---------------------------------------------------------------- f, t and searching

  /** `f`, `F`, `t`, `T` on the cursor's row: onto the character, or up to it. A `;` repeating a `t` that already
   * stands right before its character looks past it, as vim does, instead of standing still. */
  private repeatFind(kind: string, char: string, times: number, repeating: boolean): void {
    const forward = kind === "f" || kind === "t";
    const till = kind === "t" || kind === "T";
    let col = this.cursor.col;
    for (let i = 0; i < times; i++) {
      let from = col + (forward ? 1 : -1);
      if (till && (repeating || i > 0)) from += forward ? 1 : -1;
      const hit = this.findInRow(this.cursor.row, char, from, forward);
      if (hit === null) return;
      col = hit;
    }
    if (till) col += forward ? -1 : 1;
    this.cursor = this.clamp({ row: this.cursor.row, col });
    this.want = null;
  }

  private findInRow(row: number, char: string, from: number, forward: boolean): number | null {
    const end = Math.max(this.columns, this.rows[row].cells.length);
    for (let col = from; col >= 0 && col < end; col += forward ? 1 : -1) {
      if (this.cell(row, col) === char) return col;
    }
    return null;
  }

  /** The next place `query` is, from the cursor on (or back), round past either end as vim goes; a query with no
   * capitals finds either case. */
  private find(query: string, forward: boolean, times: number): void {
    const folding = query === query.toLowerCase();
    const wanted = [...query].map((c) => (folding ? c.toLowerCase() : c));
    if (!wanted.length) return;
    let at = this.cursor;
    for (let i = 0; i < times; i++) {
      const hit = this.nextMatch(wanted, folding, at, forward);
      if (!hit) {
        this.note = `não achei: ${query}`;
        return;
      }
      at = hit;
    }
    this.cursor = this.clamp(at);
    this.want = null;
  }

  private nextMatch(wanted: string[], folding: boolean, start: Point, forward: boolean): Point | null {
    const n = this.rows.length;
    for (let step = 0; step <= n; step++) {
      const row = (((start.row + (forward ? step : -step)) % n) + n) % n;
      const chars = this.rows[row].cells.map((text, col) => ({ col, text })).filter((c) => c.text !== "");
      if (chars.length < wanted.length) continue;
      const text = chars.map((c) => (folding ? c.text.toLowerCase() : c.text));
      const starts: number[] = [];
      for (let i = 0; i + wanted.length <= chars.length; i++) {
        if (wanted.every((w, j) => text[i + j] === w)) starts.push(chars[i].col);
      }
      let candidates: number[];
      if (step === 0) {
        candidates = forward ? starts.filter((c) => c > start.col) : starts.filter((c) => c < start.col).reverse();
      } else if (step === n) {
        // Round to where it started: the matches on its other side.
        candidates = forward ? starts.filter((c) => c <= start.col) : starts.filter((c) => c >= start.col).reverse();
      } else {
        candidates = forward ? starts : [...starts].reverse();
      }
      if (candidates.length) return { row, col: candidates[0] };
    }
    return null;
  }

  // ---------------------------------------------------------------- a phone's finger

  /** The word a finger held on `p` chooses, as a terminal's double click does (xterm.js's): what lies between blanks
   * and ()[]{}',"` — a path or an address whole — across rows the terminal wrapped, without the . : ; ! ? that ends a
   * sentence. Past a line's end, its last word; on a blank or one of those, that cell alone. */
  wordAt(p: Point): { start: Point; end: Point } {
    const at = this.clamp({ row: p.row, col: Math.min(p.col, Math.max(0, this.contentLength(p.row) - 1)) });
    const inWord = (q: Point) => {
      const s = this.cell(q.row, q.col);
      return s !== "" && !isBlank(s) && !SEPARATORS.includes(s);
    };
    if (!inWord(at)) return { start: at, end: at };
    let start = at;
    for (let s = this.before(start); s && !s[1] && inWord(s[0]); s = this.before(start)) start = s[0];
    let end = at;
    for (let s = this.after(end); s && !s[1] && inWord(s[0]); s = this.after(end)) end = s[0];
    while (before(start, end) && ".:;!?".includes(this.cell(end.row, end.col))) end = this.before(end)![0];
    return { start, end };
  }

  /** Everything there is, the history and the screen, to the last thing written: the screen stays where it is. */
  selectAll(): void {
    let last = this.rows.length - 1;
    while (last > 0 && this.contentLength(last) === 0) last--;
    this.anchor = { row: 0, col: 0 };
    this.cursor = this.clamp({ row: last, col: Math.max(0, this.contentLength(last) - 1) });
    this.selection = "chars";
  }

  // ---------------------------------------------------------------- what is selected

  /** The cells to paint, row by row: from and to, both included. */
  highlighted(): { row: number; from: number; to: number }[] {
    const anchor = this.anchor;
    if (!anchor || this.selection === "none") return [];
    const [start, end] = before(anchor, this.cursor) ? [anchor, this.cursor] : [this.cursor, anchor];
    const out: { row: number; from: number; to: number }[] = [];
    for (let row = start.row; row <= end.row; row++) {
      if (this.selection === "lines") {
        out.push({ row, from: 0, to: Math.max(0, this.contentLength(row) - 1) });
      } else if (this.selection === "block") {
        const left = Math.min(anchor.col, this.cursor.col);
        const right = Math.max(anchor.col, this.cursor.col);
        out.push({ row, from: left, to: right + (this.cell(row, right + 1) === "" ? 1 : 0) });
      } else {
        const from = row === start.row ? start.col : 0;
        let to = row === end.row ? end.col : Math.max(from, this.contentLength(row) - 1);
        if (row === end.row && this.cell(row, to + 1) === "" && to + 1 < this.columns) to += 1;
        out.push({ row, from, to: Math.max(from, to) });
      }
    }
    return out;
  }

  /** What `y` copies: the selection's text, rows the terminal wrapped joined back, the blanks a line ends in left
   * out; a block's rows each on a line of their own. */
  selectedText(): string {
    const spans = this.highlighted();
    let out = "";
    spans.forEach((span, i) => {
      let text = "";
      for (let col = span.from; col <= span.to; col++) text += this.cell(span.row, col);
      const last = i === spans.length - 1;
      if (this.selection !== "block" && this.rows[span.row].wrapped && !last) {
        out += text;
      } else {
        out += trimEnd(text);
        if (!last) out += "\n";
      }
    });
    return out;
  }

  /** The row the cursor is on as a whole line, for `y` with nothing selected: the rows it was wrapped across
   * joined back. */
  lineText(row: number): string {
    let first = row;
    while (first > 0 && this.rows[first - 1].wrapped) first--;
    let last = row;
    while (last < this.rows.length - 1 && this.rows[last].wrapped) last++;
    let text = "";
    for (let r = first; r <= last; r++) text += this.rows[r].cells.join("");
    return trimEnd(text);
  }

  /** What the indicator says: the mode, a count or a key half typed, the search being typed, or what a search did
   * not find. */
  get status(): string {
    if (this.search) return (this.search.forward ? "/" : "?") + this.search.query;
    if (this.note) return this.note;
    let said = { none: "cópia", chars: "visual", lines: "visual linha", block: "visual bloco" }[this.selection];
    if (this.count !== null) said += ` ${this.count}`;
    if (this.pending?.kind === "g") said += " g";
    else if (this.pending?.kind === "find") said += ` ${this.pending.find}`;
    return said;
  }
}

const trimEnd = (s: string) => s.replace(/[ \t ]+$/, "");

/** `3w<C-v>j<Esc>` as keys, for the tests and for anyone driving the mode from text. */
export function keysOf(notation: string): Key[] {
  const named: Record<string, Key> = {
    Esc: { named: "escape" },
    CR: { named: "enter" },
    BS: { named: "backspace" },
    Up: { named: "up" },
    Down: { named: "down" },
    Left: { named: "left" },
    Right: { named: "right" },
    PageUp: { named: "pageUp" },
    PageDown: { named: "pageDown" },
    Home: { named: "home" },
    End: { named: "end" },
  };
  const out: Key[] = [];
  const chars = [...notation];
  for (let i = 0; i < chars.length; i++) {
    const c = chars[i];
    const close = c === "<" ? chars.indexOf(">", i) : -1;
    if (close > i) {
      const name = chars.slice(i + 1, close).join("");
      i = close;
      if (name.startsWith("C-")) out.push({ control: name.slice(2).toLowerCase() });
      else if (named[name]) out.push(named[name]);
      continue;
    }
    out.push({ text: c });
  }
  return out;
}

/** A key press as the mode reads it; null when it is not the mode's (a chord the window keeps). */
export function keyOf(ev: { key: string; ctrlKey: boolean; altKey: boolean; metaKey: boolean }): Key | null {
  if (ev.metaKey) return null;
  const named: Record<string, Key> = {
    Escape: { named: "escape" },
    Enter: { named: "enter" },
    Backspace: { named: "backspace" },
    ArrowUp: { named: "up" },
    ArrowDown: { named: "down" },
    ArrowLeft: { named: "left" },
    ArrowRight: { named: "right" },
    PageUp: { named: "pageUp" },
    PageDown: { named: "pageDown" },
    Home: { named: "home" },
    End: { named: "end" },
  };
  if (named[ev.key]) return named[ev.key];
  if (ev.ctrlKey && !ev.altKey) return /^[a-z]$/i.test(ev.key) ? { control: ev.key.toLowerCase() } : null;
  // A character typed (AltGr included); a dead key or a lone modifier is no key yet.
  return [...ev.key].length === 1 ? { text: ev.key } : null;
}
