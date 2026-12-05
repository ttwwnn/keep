import { describe, expect, it } from "vitest";
import { CopyMode, keyOf, keysOf, type Effect, type Row } from "./copyMode";
import data from "./copyMode.cases.json";

// The same cases the Mac's CopyMode.swift runs (tools/copy-mode-test.sh).

interface Case {
  name: string;
  buffer: string;
  at: [number, number];
  top?: number;
  keys: string;
  cursor?: [number, number];
  top_after?: number;
  selection?: string;
  status?: string;
  copy?: string;
  exit?: boolean;
}

type Buffer = { columns: number; height: number; rows: (string | { cells: string | string[]; wrapped?: boolean })[] };

const buffers = data.buffers as Record<string, Buffer>;

function rows(buffer: Buffer): Row[] {
  return buffer.rows.map((r) => {
    if (typeof r === "string") return { cells: [...r] };
    return { cells: typeof r.cells === "string" ? [...r.cells] : r.cells, wrapped: r.wrapped ?? false };
  });
}

describe("copy mode, the cases both apps run", () => {
  for (const c of data.cases as Case[]) {
    it(c.name, () => {
      const buffer = buffers[c.buffer];
      const mode = new CopyMode(rows(buffer), buffer.columns, buffer.height, { row: c.at[0], col: c.at[1] }, c.top ?? 0);
      let effect: Effect = { kind: "none" };
      for (const key of keysOf(c.keys)) {
        effect = mode.press(key);
        if (effect.kind !== "none") break;
      }
      if (c.cursor) expect([mode.cursor.row, mode.cursor.col]).toEqual(c.cursor);
      if (c.top_after !== undefined) expect(mode.top).toBe(c.top_after);
      if (c.selection) expect(mode.selection).toBe(c.selection);
      if (c.status) expect(mode.status).toBe(c.status);
      if (c.copy !== undefined) expect(effect).toEqual({ kind: "copy", text: c.copy });
      else if (c.exit) expect(effect).toEqual({ kind: "exit" });
      else expect(effect.kind).toBe("none");
    });
  }
});

describe("copy mode, the keys of a keyboard", () => {
  const ev = (key: string, mods: Partial<{ ctrlKey: boolean; altKey: boolean; metaKey: boolean }> = {}) => ({
    key,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    ...mods,
  });
  it("letters, Ctrl and the named keys", () => {
    expect(keyOf(ev("w"))).toEqual({ text: "w" });
    expect(keyOf(ev("V"))).toEqual({ text: "V" });
    expect(keyOf(ev("v", { ctrlKey: true }))).toEqual({ control: "v" });
    expect(keyOf(ev("Escape"))).toEqual({ named: "escape" });
    expect(keyOf(ev("ArrowDown"))).toEqual({ named: "down" });
  });
  it("AltGr types, a lone modifier and a dead key are not keys yet", () => {
    expect(keyOf(ev("@", { ctrlKey: true, altKey: true }))).toEqual({ text: "@" });
    expect(keyOf(ev("Shift"))).toBeNull();
    expect(keyOf(ev("Dead"))).toBeNull();
    expect(keyOf(ev("c", { metaKey: true }))).toBeNull();
  });
  it("the screen follows when the person scrolls, the cursor stays", () => {
    const mode = new CopyMode([{ cells: [..."a"] }, { cells: [..."b"] }, { cells: [..."c"] }], 5, 1, { row: 2, col: 0 }, 2);
    mode.scrolled(0, 1);
    expect([mode.top, mode.cursor.row]).toEqual([0, 2]);
    mode.press({ text: "l" });
    expect(mode.top).toBe(2);
  });
});
