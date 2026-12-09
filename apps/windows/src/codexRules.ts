/**
 * The rules around Codex's input box. Claude Code draws a rule (`─`, the theme's white, colour 7, in its `dark-ansi`
 * theme) on the row above its input box and on the row below it; Codex draws none, and fills the box with a grey of
 * its own instead (which the app's session takes off: crates/keep-proto/src/ground.rs). Codex leaves a blank row above
 * its prompt and one below, inside the box: Keep draws Claude's rules there, over the terminal, never in the stream.
 * Same reading as the Mac's (apps/macos/Sources/Keep/UI/CodexRules.swift).
 */
import type { Terminal } from "@xterm/xterm";

/** The most rows Codex keeps under its box: the status line (up to three rows when it wraps) and the hints. */
const FOOTER_ROWS = 4;

/** The rows the rules go on, from the top of the screen. */
type RuleRows = { above: number; below: number };

/**
 * Where the rules go on a screen of `height` rows with the cursor on row `cursor`, whose rows `row` reads (as the screen
 * shows them, top to bottom from 0): the blank row above Codex's prompt and the blank row below its last line, when the
 * box holds the cursor and is at the foot of the screen with only Codex's footer under it. Null otherwise: no box, a
 * message of the person's up in the conversation (or with the shell's prompt and the cursor under it once Codex is
 * gone), a picker, a shell. Read from the cursor's row, each row once: a shell or Claude Code costs one.
 */
export function codexRuleRows(height: number, cursor: number | null, row: (i: number) => string): RuleRows | null {
  const read = new Map<number, string>();
  const text = (i: number) => {
    let line = read.get(i);
    if (line === undefined) read.set(i, (line = row(i)));
    return line;
  };
  const blank = (i: number) => /^[ \u00a0]*$/.test(text(i));
  const prompt = (i: number) => text(i).startsWith("›") && !/^›\s*\d+[.)]\s+/.test(text(i));
  // A draft longer than a row goes on, indented two cells.
  const draft = (i: number) => text(i).startsWith("  ") && !blank(i);
  // The person types in the box: the cursor is on its prompt or on a draft's next rows.
  if (cursor === null || cursor < 0 || cursor >= height) return null;
  let top = cursor;
  while (!prompt(top)) {
    if (top <= 0 || !draft(top)) return null;
    top--;
  }
  if (top <= 0 || !blank(top - 1)) return null;
  let last = cursor;
  while (last + 1 < height && draft(last + 1)) last++;
  const below = last + 1;
  if (below >= height || !blank(below)) return null;
  let filled = false;
  for (let i = below + 1; i < height; i++) if (!blank(i)) filled = true;
  if (height - below - 1 > FOOTER_ROWS + 1 || !filled) return null;
  return { above: top - 1, below };
}

/**
 * Whether two looks in a row, `last` and then `found`, found the same: the box in the same place, or no box. What is
 * drawn changes only then. The look comes a moment after the frame, not with it: one taken while Codex is in the middle
 * of redrawing (its footer for a moment right under the prompt, taken for a draft) neither moves the rules nor takes
 * them away; they stay, and the rows are looked at again. The Mac's `CodexRules.agreed`.
 */
export function rulesAgreed(found: RuleRows | null, last: RuleRows | null): boolean {
  if (!found || !last) return found === last;
  return found.above === last.above && found.below === last.below;
}

/** Draws the rules over `term`, looked for again a moment after each frame; only moved when they move. */
export function installCodexRules(term: Terminal, host: HTMLElement): void {
  const layer = document.createElement("div");
  layer.className = "codex-rules";
  layer.style.cssText = "position:absolute;inset:0;pointer-events:none;z-index:5";
  let pending = false;
  let drawn = "";
  let last: RuleRows | null = null;
  const look = (delay: number) => {
    if (pending) return;
    pending = true;
    setTimeout(update, delay);
  };
  const update = () => {
    pending = false;
    const screen = host.querySelector<HTMLElement>(".xterm-screen");
    const buffer = term.buffer.active;
    // Scrolled back, there is no box to look for: the rules go at once.
    const readable = screen !== null && buffer.viewportY === buffer.baseY;
    let found: RuleRows | null = null;
    if (readable) {
      found = codexRuleRows(term.rows, buffer.cursorY, (y) => buffer.getLine(buffer.viewportY + y)?.translateToString(true) ?? "");
    }
    const agreed = !readable || rulesAgreed(found, last);
    last = found;
    if (!agreed) {
      look(20);
      return;
    }
    const colour = term.options.theme?.white ?? term.options.theme?.foreground ?? "#fafafa";
    const key = found && screen ? `${found.above},${found.below},${screen.offsetTop},${screen.clientHeight},${screen.clientWidth},${colour}` : "";
    if (key === drawn) return;
    drawn = key;
    layer.replaceChildren();
    if (!found || !screen) return;
    if (layer.parentElement !== screen.parentElement) screen.parentElement?.appendChild(layer);
    const cell = screen.clientHeight / term.rows;
    for (const row of [found.above, found.below]) {
      const rule = document.createElement("div");
      // One pixel in the middle of the row, as xterm.js draws `─`.
      const top = Math.round(screen.offsetTop + (row + 0.5) * cell - 0.5);
      rule.style.cssText = `position:absolute;left:${screen.offsetLeft}px;top:${top}px;width:${screen.clientWidth}px;height:1px;background:${colour}`;
      layer.appendChild(rule);
    }
  };
  term.onRender(() => look(50));
}
