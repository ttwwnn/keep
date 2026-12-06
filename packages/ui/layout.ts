export const COMPACT = "(max-width: 719px)";

export function sidebarMode(compact: boolean, hasTab: boolean, open: boolean): "docked" | "navigation" | "drawer" | "closed" {
  if (!compact) return "docked";
  if (!hasTab) return "navigation";
  return open ? "drawer" : "closed";
}
