// The panes of a tab as a window draws them, for every app made of this interface (Windows and Android): the daemon
// keeps each pane's parent and side, and replaying those records in order rebuilds the split; the panes floating
// over the tab are drawn out of it, by the daemon's own rule. A port of PaneTree and PaneLayout in the macOS app.

/** A pane floating over its tab: `mode` FLOAT_NONE in the split, FLOAT_SHOWN over it, FLOAT_MINIMIZED put away as
 *  a capsule at the tab's foot; and its frame (left, top, width, height) in FLOAT_SCALEths of the tab
 *  (`keep_proto::Float`). A pane in the split keeps the frame it last floated in; all zero has never floated. */
export interface Float {
  mode: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export const FLOAT_NONE = 0;
export const FLOAT_SHOWN = 1;
export const FLOAT_MINIMIZED = 2;
/** The whole of the tab, either way (`FLOAT_SCALE`); the least a floating pane may be (`FLOAT_MIN`). */
export const FLOAT_SCALE = 10_000;
export const FLOAT_MIN = 1_000;

export const SPLIT_RIGHT = 1;
export const SPLIT_DOWN = 2;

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

/** The share a divider gives, until somebody moves it. */
export const HALF = 0.5;

/** A share held to what each side needs to stay usable. `near` and `far` are the least, as shares of the whole; if
 *  they do not both fit, the middle. */
export function clampShare(share: number, near: number, far: number): number {
  if (near + far >= 1) return HALF;
  return Math.min(Math.max(share, near), 1 - far);
}

/** The share a pointer at `at` (measured from the split's start) asks for, given the split's length and its
 *  divider's thickness. */
export function shareAt(at: number, length: number, divider = 1): number {
  const room = length - divider;
  return room > 0 ? (at - divider / 2) / room : HALF;
}

/** The leftmost, topmost pane of a tree. */
export function firstLeaf(tree: PaneTree): number {
  return tree.kind === "leaf" ? tree.id : firstLeaf(tree.first);
}
