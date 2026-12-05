import { describe, expect, it } from "vitest";
import type { Float, TabInfo } from "./api";
import { FLOAT_MIN, FLOAT_MINIMIZED, FLOAT_NONE, FLOAT_SHOWN } from "./api";
import { buildTree, floatFrame, grounded, leaves, minimizeTarget, rootTabs, type PaneRecord } from "./layout";
import { shortcut } from "./keys";

// What a tab with floating panes shows: the same cases as the Mac's PaneLayout (tools/float-layout-test).

const pane = (tab: number, splitOf: number, splitDir: number): PaneRecord => ({ tab, splitOf, splitDir });
const shown: Float = { mode: FLOAT_SHOWN, x: 1000, y: 1000, w: 5000, h: 5000 };
const away: Float = { ...shown, mode: FLOAT_MINIMIZED };
const resting: Float = { ...shown, mode: FLOAT_NONE };
const floats = (entries: [number, Float][]) => new Map(entries);

describe("the split of a tab with floating panes", () => {
  const plain = [pane(2, 1, 1), pane(3, 2, 2)];

  it("nothing floats: the arrangement as it is", () => {
    const l = grounded(1, plain, floats([[2, resting]]));
    expect(l).toEqual({ root: 1, panes: plain, floating: [], minimized: [] });
  });

  it("a floating pane's heir takes its place, on its side", () => {
    const l = grounded(1, plain, floats([[2, shown]]));
    expect(l.panes).toEqual([pane(3, 1, 1)]);
    expect(l.floating).toEqual([2]);
    expect(leaves(buildTree(l.root, l.panes))).toEqual([1, 3]);
  });

  it("a root that floats has its heir drawn as the root", () => {
    const l = grounded(1, [pane(2, 1, 1), pane(3, 2, 2), pane(4, 1, 2)], floats([[1, shown]]));
    expect(l.root).toBe(2);
    expect(new Set(l.panes.map((p) => JSON.stringify(p)))).toEqual(new Set([pane(3, 2, 2), pane(4, 2, 2)].map((p) => JSON.stringify(p))));
  });

  it("a chain of floating panes is resolved through", () => {
    const l = grounded(1, [pane(2, 1, 1), pane(3, 2, 2), pane(4, 3, 1)], floats([[2, shown], [3, away]]));
    expect(l.panes).toEqual([pane(4, 1, 1)]);
    expect([l.floating, l.minimized]).toEqual([[2], [3]]);
  });

  it("the oldest pane is the heir, the other hangs off it", () => {
    const l = grounded(1, [pane(2, 1, 1), pane(3, 2, 2), pane(4, 2, 1)], floats([[2, shown]]));
    expect(l.panes).toEqual([pane(3, 1, 1), pane(4, 3, 1)]);
  });

  it("parents first", () => {
    const l = grounded(1, [pane(5, 1, 1), pane(2, 5, 2), pane(3, 2, 1)], floats([[5, shown]]));
    expect(l.panes[0].tab).toBe(2);
    expect(leaves(buildTree(l.root, l.panes)).sort()).toEqual([1, 2, 3]);
  });

  it("the tab never floats whole", () => {
    const l = grounded(1, [pane(2, 1, 1)], floats([[1, shown], [2, away]]));
    expect(l).toEqual({ root: 1, panes: [], floating: [], minimized: [2] });
  });
});

describe("a tab's floating panes, from the daemon's list", () => {
  const tab = (id: number, splitOf: number, float?: Float): TabInfo =>
    ({ id, splitOf, splitDir: 1, title: "", command: "", float }) as unknown as TabInfo;

  it("the split, then what floats, then what is put away", () => {
    const [t] = rootTabs([tab(1, 0), tab(2, 1, shown), tab(3, 1), tab(4, 1, away)]);
    expect(leaves(t.tree)).toEqual([1, 3]);
    expect(t.floating.map((p) => p.id)).toEqual([2]);
    expect(t.minimized.map((p) => p.id)).toEqual([4]);
    expect(t.panes.map((p) => p.id)).toEqual([1, 3, 2, 4]);
  });

  it("a daemon that says nothing of floats: everything in the split", () => {
    const [t] = rootTabs([tab(1, 0), tab(2, 1)]);
    expect([leaves(t.tree), t.floating, t.minimized]).toEqual([[1, 2], [], []]);
  });

  it("which pane Ctrl+Shift+Alt+M acts on", () => {
    const [t] = rootTabs([tab(1, 0), tab(2, 1, away), tab(3, 1, shown), tab(4, 1, away)]);
    expect(minimizeTarget(t, 3)).toBe(3);
    expect(minimizeTarget(t, 1)).toBe(3);
    const [u] = rootTabs([tab(1, 0), tab(2, 1, away), tab(4, 1, away)]);
    expect(minimizeTarget(u, 1)).toBe(4);
    const [v] = rootTabs([tab(1, 0), tab(2, 1)]);
    expect(minimizeTarget(v, 1)).toBeNull();
  });
});

describe("a floating pane's frame", () => {
  it("a share of the tab, kept inside it and no smaller than the least", () => {
    expect(floatFrame({ x: 100, y: 50, w: 500, h: 250 }, 1000, 500, FLOAT_SHOWN)).toEqual({
      mode: FLOAT_SHOWN,
      x: 1000,
      y: 1000,
      w: 5000,
      h: 5000,
    });
    const out = floatFrame({ x: 900, y: -40, w: 400, h: 10 }, 1000, 500, FLOAT_SHOWN);
    expect([out.x, out.y, out.w, out.h]).toEqual([6000, 0, 4000, FLOAT_MIN]);
    expect(floatFrame({ x: 0, y: 0, w: 0, h: 0 }, 0, 0, FLOAT_MINIMIZED)).toEqual({ mode: FLOAT_MINIMIZED, x: 0, y: 0, w: 0, h: 0 });
  });
});

describe("the chords of floating panes and copy mode", () => {
  const key = (code: string, mods: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }>) => ({
    key: "",
    code,
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    metaKey: false,
    ...mods,
  });
  it("Ctrl+Alt+Enter floats, Ctrl+Shift+Alt+M puts away, Ctrl+Shift+Alt+C is copy mode", () => {
    expect(shortcut(key("Enter", { ctrlKey: true, altKey: true }))).toEqual({ kind: "toggleFloat" });
    expect(shortcut(key("NumpadEnter", { ctrlKey: true, altKey: true }))).toEqual({ kind: "toggleFloat" });
    expect(shortcut(key("KeyM", { ctrlKey: true, shiftKey: true, altKey: true }))).toEqual({ kind: "minimizeFloat" });
    expect(shortcut(key("KeyC", { ctrlKey: true, shiftKey: true, altKey: true }))).toEqual({ kind: "copyMode" });
  });
  it("the chords they sit beside are as they were", () => {
    expect(shortcut(key("KeyC", { ctrlKey: true, shiftKey: true }))).toEqual({ kind: "copy" });
    expect(shortcut(key("KeyM", { ctrlKey: true, altKey: true }))).toBeNull();
    expect(shortcut(key("Enter", { ctrlKey: true }))).toBeNull();
    // On the Mac where the app is developed, ⌘ stands for Ctrl.
    expect(shortcut(key("Enter", { metaKey: true, altKey: true }), true)).toEqual({ kind: "toggleFloat" });
  });
});
