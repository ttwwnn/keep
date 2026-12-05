// Where a card floating over the terminal sits (pedido de 05/12/2026: "os modais do keep deve ser possivel clicar e
// arrastar para o lado pra eu conseguir ler o que esta por tras"). Let go anywhere, it comes back inside the window,
// moved the least; bigger than the window, its left edge and its top stay in, where the header is taken to move it
// again. The Mac keeps to the same rule (Model/SheetPlacement.swift), through the same cases (sheetPlace.cases.json).

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A span of `length` from `start`, between `low` and `high`: moved the least to lie inside; longer, its start stays in. */
export function fit(start: number, length: number, low: number, high: number): number {
  if (length > high - low) return low;
  return Math.min(Math.max(start, low), high - length);
}

/** `frame` inside `room`, y growing down, as a page has it: the left edge and the top are the ones kept in. */
export function clamp(frame: Rect, room: Rect): { x: number; y: number } {
  return {
    x: fit(frame.x, frame.width, room.x, room.x + room.width),
    y: fit(frame.y, frame.height, room.y, room.y + room.height),
  };
}

/**
 * Where the last card of each kind was left, while the window lasts (each window is a page of its own): its middle
 * across and its top. The next card of the kind, wider or narrower, opens with its middle and its top there.
 */
export class Spots {
  private kept = new Map<string, { middle: number; top: number }>();

  keep(kind: string, frame: Rect): void {
    this.kept.set(kind, { middle: frame.x + frame.width / 2, top: frame.y });
  }

  /** Where a card of `width` goes, or null where nothing was kept: the page puts it where it always did. */
  at(kind: string, width: number): { x: number; y: number } | null {
    const spot = this.kept.get(kind);
    return spot ? { x: Math.round(spot.middle - width / 2), y: spot.top } : null;
  }
}
