// Where the keyboard has been, to step back and forth through as a browser
// does through pages: Ctrl+Alt+[ and Ctrl+Alt+] (the Mac's ⌥⌘[ and ⌥⌘]).
// A place is a pane of a tab of a workspace; going to one is a visit. Not the
// recent list of Ir para, which is in order of use and has no "forward".
//
// The same rules as the Mac's FocusHistory.swift, proved by the same cases
// (apps/windows/src/focusHistory.cases.json, run by the Windows app's tests and
// the Mac's): a visit after a step back cuts what was ahead; the
// place already shown is never visited twice in a row, nor stepped to; a place
// that is gone is stepped over, in both ways; past the limit the oldest goes.

/** How many places a window remembers. */
export const FOCUS_HISTORY_LIMIT = 100;

export class FocusHistory<P> {
  private entries: P[] = [];
  private at = -1;

  constructor(private readonly limit = FOCUS_HISTORY_LIMIT) {}

  /** The keyboard arrived at `place`. Arriving where it already is, as a step back or forth does, changes nothing. */
  visit(place: P): void {
    if (this.at >= 0 && this.entries[this.at] === place) return;
    this.entries.splice(this.at + 1, this.entries.length, place);
    if (this.entries.length > this.limit) this.entries.splice(0, this.entries.length - this.limit);
    this.at = this.entries.length - 1;
  }

  /** The place before, skipping those `alive` says are gone and the one shown now (`here`); null, and nothing moves, when there is none. */
  back(here: P | null, alive: (place: P) => boolean): P | null {
    return this.step(-1, here, alive);
  }

  /** The place after, as `back` finds the one before. */
  forward(here: P | null, alive: (place: P) => boolean): P | null {
    return this.step(1, here, alive);
  }

  /** Whether a step back (-1) or forward (1) would go somewhere; nothing moves. */
  can(by: -1 | 1, here: P | null, alive: (place: P) => boolean): boolean {
    return this.find(by, here, alive) >= 0;
  }

  private step(by: -1 | 1, here: P | null, alive: (place: P) => boolean): P | null {
    const i = this.find(by, here, alive);
    if (i < 0) return null;
    this.at = i;
    return this.entries[i];
  }

  private find(by: -1 | 1, here: P | null, alive: (place: P) => boolean): number {
    for (let i = this.at + by; i >= 0 && i < this.entries.length; i += by) {
      if (this.entries[i] !== here && alive(this.entries[i])) return i;
    }
    return -1;
  }
}
