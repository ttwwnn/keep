import { describe, expect, it } from "vitest";
import { FocusHistory } from "./focusHistory";
import data from "./focusHistory.cases.json";

// The same cases the Mac's FocusHistory.swift runs.

type Step = ["visita" | "fecha", string] | ["volta" | "avança", string | null];

describe("the focus history, the cases both apps run", () => {
  for (const c of data.casos as { nome: string; limite?: number; passos: Step[] }[]) {
    it(c.nome, () => {
      const history = new FocusHistory<string>(c.limite);
      const gone = new Set<string>();
      const alive = (place: string) => !gone.has(place);
      // The place shown: the last visit, or the last step taken.
      let here: string | null = null;
      c.passos.forEach(([what, place], i) => {
        if (what === "visita") {
          history.visit(place!);
          here = place;
        } else if (what === "fecha") {
          gone.add(place!);
        } else {
          // What dims the palette's command says the same as the step, before it.
          expect(history.can(what === "volta" ? -1 : 1, here, alive), `passo ${i + 1}: pode ${what}`).toBe(place !== null);
          const went = what === "volta" ? history.back(here, alive) : history.forward(here, alive);
          expect(went, `passo ${i + 1}: ${what}`).toBe(place);
          if (went !== null) here = went;
        }
      });
    });
  }

  it("remembers a hundred places by default", () => {
    const history = new FocusHistory<number>();
    for (let n = 0; n < 150; n++) history.visit(n);
    let oldest: number | null = 149;
    for (let went = history.back(149, () => true); went !== null; went = history.back(went, () => true)) oldest = went;
    expect(oldest).toBe(50);
  });
});
