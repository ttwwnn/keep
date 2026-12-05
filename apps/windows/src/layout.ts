// How the daemon's flat list of tabs becomes what the window shows: tabs, and
// inside each the tree its panes make. A port of PaneTree in the macOS app —
// the daemon records each pane's parent and direction, and replaying those
// records in creation order rebuilds the exact shape.

import type { Float, TabInfo } from "./api";
import { FLOAT_MINIMIZED, FLOAT_NONE, FLOAT_SCALE, FLOAT_MIN, FLOAT_SHOWN, SPLIT_DOWN } from "./api";

export type PaneTree =
  | { kind: "leaf"; id: number }
  /** `vertical` is the divider's orientation: a vertical divider is side by side. */
  | { kind: "split"; vertical: boolean; first: PaneTree; second: PaneTree };

export interface PaneRecord {
  tab: number;
  splitOf: number;
  splitDir: number;
}

export function buildTree(root: number, panes: PaneRecord[]): PaneTree {
  let tree: PaneTree = { kind: "leaf", id: root };
  for (const pane of panes) {
    tree = replaceLeaf(tree, pane.splitOf, {
      kind: "split",
      vertical: pane.splitDir !== SPLIT_DOWN,
      first: { kind: "leaf", id: pane.splitOf },
      second: { kind: "leaf", id: pane.tab },
    });
  }
  return tree;
}

function replaceLeaf(tree: PaneTree, target: number, subtree: PaneTree): PaneTree {
  if (tree.kind === "leaf") return tree.id === target ? subtree : tree;
  return {
    kind: "split",
    vertical: tree.vertical,
    first: replaceLeaf(tree.first, target, subtree),
    second: replaceLeaf(tree.second, target, subtree),
  };
}

export function leaves(tree: PaneTree): number[] {
  return tree.kind === "leaf" ? [tree.id] : [...leaves(tree.first), ...leaves(tree.second)];
}

/**
 * What a tab shows: its split, and what floats over it (the macOS app's `PaneLayout`).
 *
 * The daemon keeps a floating pane's place in the arrangement, so that putting it back is putting it where it was.
 * The split is drawn as if the floating panes had closed, by the daemon's own rule (`rehome` in keepd): the first
 * pane split off one that left takes its place, and the others hang off that heir; a root that floats has its heir
 * drawn as the root. Never the whole tab: a list that says so keeps the root in the split.
 */
export function grounded(
  root: number,
  panes: PaneRecord[],
  floats: ReadonlyMap<number, Float>,
): { root: number; panes: PaneRecord[]; floating: number[]; minimized: number[] } {
  type Entry = { id: number; of: number; dir: number };
  const all: Entry[] = [{ id: root, of: 0, dir: 0 }, ...panes.map((p) => ({ id: p.tab, of: p.splitOf, dir: p.splitDir }))];
  const away = new Set(all.map((e) => e.id).filter((id) => (floats.get(id)?.mode ?? FLOAT_NONE) !== FLOAT_NONE));
  if (away.size === all.length) away.delete(root);
  const departed = new Map<number, { of: number; dir: number }>();
  for (const e of all) if (away.has(e.id)) departed.set(e.id, { of: e.of, dir: e.dir });
  const entries = all.filter((e) => !away.has(e.id)).map((e) => ({ ...e }));
  /** The first pane split off `gone` takes its place; the others hang off it. The heir, if there was one. */
  const inherit = (gone: number, parent: number, dir: number): number | null => {
    const heir = entries.find((e) => e.of === gone);
    if (!heir) return null;
    heir.of = parent;
    heir.dir = dir;
    for (const e of entries) if (e.of === gone && e !== heir) e.of = heir.id;
    return heir.id;
  };
  // Each departed slot resolved through the others, up to the first pane still in the split.
  const promoted = new Map<number, number>();
  for (const id of [...departed.keys()].sort((a, b) => a - b)) {
    const own = departed.get(id)!;
    let parent = own.of;
    let dir = own.dir;
    let top = id;
    for (let hops = departed.size; departed.has(parent) && hops > 0; hops--) {
      const up = departed.get(parent)!;
      top = parent;
      parent = up.of;
      dir = up.dir;
    }
    if (parent !== 0) inherit(id, parent, dir);
    else if (promoted.has(top)) inherit(id, promoted.get(top)!, own.dir);
    else {
      const heir = inherit(id, 0, 0);
      if (heir !== null) promoted.set(top, heir);
    }
  }
  const head = entries.find((e) => e.of === 0)?.id ?? root;
  // Parents first, as the daemon settles its list: a pane is split off something already there.
  const placed = new Set([head]);
  const rest = entries.filter((e) => e.id !== head);
  const ordered: PaneRecord[] = [];
  while (rest.length > 0) {
    let at = rest.findIndex((e) => placed.has(e.of) || !rest.some((o) => o.id === e.of));
    if (at < 0) at = 0;
    const [e] = rest.splice(at, 1);
    placed.add(e.id);
    ordered.push({ tab: e.id, splitOf: e.of, splitDir: e.dir });
  }
  const ids = all.map((e) => e.id);
  return {
    root: head,
    panes: ordered,
    floating: ids.filter((id) => away.has(id) && floats.get(id)?.mode === FLOAT_SHOWN),
    minimized: ids.filter((id) => away.has(id) && floats.get(id)?.mode === FLOAT_MINIMIZED),
  };
}

/** The pane Ctrl+Shift+Alt+M acts on: the focused one if it floats; else the first shown over the split, put away;
 * else the last put away, shown again. Null when nothing floats. */
export function minimizeTarget(tab: RootTab, focused: number): number | null {
  if (tab.floating.some((p) => p.id === focused) || tab.minimized.some((p) => p.id === focused)) return focused;
  return tab.floating[0]?.id ?? tab.minimized[tab.minimized.length - 1]?.id ?? null;
}

/** A frame dragged or sized, in pixels of a tab `width` × `height` from its top left, as the daemon keeps it: a
 * share of the tab, inside it and no smaller than the least (`Float::fitted`). */
export function floatFrame(rect: { x: number; y: number; w: number; h: number }, width: number, height: number, mode: number): Float {
  if (width <= 0 || height <= 0) return { mode, x: 0, y: 0, w: 0, h: 0 };
  const share = (v: number, whole: number) => (v / whole) * FLOAT_SCALE;
  const w = Math.min(Math.max(share(rect.w, width), FLOAT_MIN), FLOAT_SCALE);
  const h = Math.min(Math.max(share(rect.h, height), FLOAT_MIN), FLOAT_SCALE);
  const x = Math.min(Math.max(share(rect.x, width), 0), FLOAT_SCALE - w);
  const y = Math.min(Math.max(share(rect.y, height), 0), FLOAT_SCALE - h);
  return { mode, x: Math.round(x), y: Math.round(y), w: Math.round(w), h: Math.round(h) };
}

/** One tab as the strip shows it: its root, and the panes that hang off it. */
export interface RootTab {
  root: TabInfo;
  /** Every pane of the tab: the split's in the order the tree lists them, then the floating ones. */
  panes: TabInfo[];
  /** The split, the floating panes left out (`grounded`). */
  tree: PaneTree;
  /** Shown over the split, and put away as capsules at the tab's foot, in the daemon's order. */
  floating: TabInfo[];
  minimized: TabInfo[];
}

/**
 * The tabs of a workspace, in the daemon's order, each with its panes.
 *
 * A pane belongs to the root at the top of its chain of parents. The daemon
 * already reports a pane whose parent is gone as a tab of its own, so every
 * chain ends at a root; the walk is bounded all the same.
 */
export function rootTabs(tabs: TabInfo[]): RootTab[] {
  const byId = new Map(tabs.map((t) => [t.id, t]));
  const rootOf = (tab: TabInfo): number => {
    let current = tab;
    for (let hops = 0; hops <= tabs.length; hops++) {
      if (current.splitOf === 0) return current.id;
      const parent = byId.get(current.splitOf);
      if (!parent) return current.id;
      current = parent;
    }
    return current.id;
  };
  const roots = tabs.filter((t) => t.splitOf === 0 || !byId.has(t.splitOf));
  return roots.map((root) => {
    const members = tabs.filter((t) => t.id !== root.id && rootOf(t) === root.id);
    const floats = new Map(
      [root, ...members].filter((t) => t.float && t.float.mode !== FLOAT_NONE).map((t) => [t.id, t.float!] as const),
    );
    const shown = grounded(
      root.id,
      members.map((m) => ({ tab: m.id, splitOf: m.splitOf, splitDir: m.splitDir })),
      floats,
    );
    const tree = buildTree(shown.root, shown.panes);
    const of = (ids: number[]) => ids.map((id) => byId.get(id)).filter((t): t is TabInfo => t !== undefined);
    const floating = of(shown.floating);
    const minimized = of(shown.minimized);
    const panes = [...of(leaves(tree)), ...floating, ...minimized];
    return { root, panes, tree, floating, minimized };
  });
}

/**
 * A title the program set that says nothing: ConPTY titles every console
 * with the path of the program it started (`C:\…\powershell.exe`).
 */
export function isPathTitle(title: string): boolean {
  return /^[a-z]:\\.*\.(exe|com|bat|cmd)$/i.test(title.trim()) || /\\[^\\]+\.exe$/i.test(title.trim());
}

/** The last directory of a path, either separator. */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}
