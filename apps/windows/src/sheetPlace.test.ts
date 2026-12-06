import { describe, expect, it } from "vitest";
import { Spots, clamp, fit } from "./sheetPlace";
import data from "./sheetPlace.cases.json";

// The same cases the Mac's SheetPlacement.swift runs (tools/sheet-place-test.sh).

type Box = [number, number, number, number];
const rect = ([x, y, width, height]: Box) => ({ x, y, width, height });

describe("a card let go goes back inside the window", () => {
  for (const c of data.cases) {
    it(c.name, () => {
      expect(clamp(rect(c.frame as Box), rect(c.room as Box))).toEqual({ x: c.at[0], y: c.at[1] });
    });
  }

  it("a span longer than the room keeps its start in", () => {
    expect(fit(-500, 300, 0, 200)).toBe(0);
  });
});

describe("the place a card was left, kept for the window", () => {
  it("nothing kept: the card stays where the page puts it", () => {
    expect(new Spots().at("pergunta", 300)).toBeNull();
  });

  it("the next card of the kind opens with the same middle and the same top", () => {
    const spots = new Spots();
    spots.keep("pergunta", { x: 600, y: 120, width: 300, height: 200 });
    expect(spots.at("pergunta", 300)).toEqual({ x: 600, y: 120 });
    expect(spots.at("pergunta", 500)).toEqual({ x: 500, y: 120 });
  });

  it("each kind keeps its own", () => {
    const spots = new Spots();
    spots.keep("pergunta", { x: 600, y: 120, width: 300, height: 200 });
    expect(spots.at("ajustes", 300)).toBeNull();
  });
});
