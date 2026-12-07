// How the daemon's flat list of tabs becomes what the window shows: tabs, and
// inside each the tree its panes make. A port of PaneTree in the macOS app —
// the daemon records each pane's parent and direction, and replaying those
// records in creation order rebuilds the exact shape.

import type { TabInfo } from "./api";
import { FLOAT_NONE, buildTree, grounded, leaves, type PaneTree } from "@keep/ui/panes";

// The tree, the grounding of floating panes and a float's frame are the interface's own, shared with Android.
export { buildTree, floatFrame, grounded, leaves, type PaneRecord, type PaneTree } from "@keep/ui/panes";

/** The pane Ctrl+Shift+Alt+M acts on: the focused one if it floats; else the first shown over the split, put away;
 * else the last put away, shown again. Null when nothing floats. */
export function minimizeTarget(tab: RootTab, focused: number): number | null {
  if (tab.floating.some((p) => p.id === focused) || tab.minimized.some((p) => p.id === focused)) return focused;
  return tab.floating[0]?.id ?? tab.minimized[tab.minimized.length - 1]?.id ?? null;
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
