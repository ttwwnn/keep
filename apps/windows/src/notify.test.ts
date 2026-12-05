import { describe, expect, it } from "vitest";
import type { ClaudeActivity } from "./claude";
import { Gate, LONG_COMMAND_MS, QUIET_MS, bodyOf, commands, idOf, said, turns } from "./notify";

const m = (entries: [string, ClaudeActivity][]) => new Map(entries);

describe("turns", () => {
  it("a turn at work, or waiting on its workflow, that is over is news", () => {
    expect(turns(m([["a", "working"]]), m([["a", "done"]]))).toEqual([{ key: "a", kind: "turnEnded" }]);
    expect(turns(m([["a", "waitingForWorkflow"]]), m([["a", "done"]]))).toEqual([{ key: "a", kind: "turnEnded" }]);
  });

  it("a question that came up is news", () => {
    expect(turns(m([["a", "working"]]), m([["a", "waitingForYou"]]))).toEqual([{ key: "a", kind: "waitingForYou" }]);
    expect(turns(m([["a", "done"]]), m([["a", "waitingForYou"]]))).toEqual([{ key: "a", kind: "waitingForYou" }]);
  });

  it("panes read for the first time, the same reading twice, or a turn starting are not", () => {
    expect(turns(m([]), m([["a", "done"], ["b", "waitingForYou"]]))).toEqual([]);
    expect(turns(m([["a", "done"]]), m([["a", "done"]]))).toEqual([]);
    expect(turns(m([["a", "waitingForYou"]]), m([["a", "waitingForYou"]]))).toEqual([]);
    expect(turns(m([["a", "done"]]), m([["a", "working"]]))).toEqual([]);
    expect(turns(m([["a", "working"]]), m([["a", "waitingForWorkflow"]]))).toEqual([]);
    expect(turns(m([["a", "waitingForYou"]]), m([["a", "done"]]))).toEqual([]);
  });

  it("several at once come in a steady order", () => {
    const news = turns(m([["w\u00002", "working"], ["v\u00001", "working"]]), m([["w\u00002", "done"], ["v\u00001", "waitingForYou"]]));
    expect(news.map((n) => n.key)).toEqual(["v\u00001", "w\u00002"]);
  });
});

describe("said", () => {
  it("done or blocked said anew is news, with nothing said before", () => {
    expect(said(new Map(), new Map([["a", { activity: "done", since: 1 }]]))).toEqual([{ key: "a", kind: "finished" }]);
    expect(said(new Map([["a", { activity: "working", since: 1 }]]), new Map([["a", { activity: "waitingForYou", since: 2 }]]))).toEqual([
      { key: "a", kind: "waitingForYou" },
    ]);
  });

  it("the same said twice is not; said again later is", () => {
    const done = new Map([["a", { activity: "done" as ClaudeActivity, since: 1 }]]);
    expect(said(done, done)).toEqual([]);
    expect(said(done, new Map([["a", { activity: "done", since: 2 }]]))).toEqual([{ key: "a", kind: "finished" }]);
    expect(said(new Map(), new Map([["a", { activity: "working", since: 1 }]]))).toEqual([]);
  });
});

describe("commands", () => {
  const t0 = 1_000_000;
  it("a command that ran long and finished is news; a short one is not", () => {
    let state = commands(new Map(), [{ key: "a", busy: true, ai: false }, { key: "b", busy: true, ai: false }], t0);
    expect(state.news).toEqual([]);
    state = commands(state.runs, [{ key: "a", busy: true, ai: false }, { key: "b", busy: false, ai: false }], t0 + 5_000);
    expect(state.news).toEqual([]);
    state = commands(state.runs, [{ key: "a", busy: false, ai: false }, { key: "b", busy: false, ai: false }], t0 + LONG_COMMAND_MS);
    expect(state.news).toEqual([{ key: "a", kind: "commandEnded" }]);
    expect(state.runs.size).toBe(0);
  });

  it("a tab whose AI was seen while it ran says nothing when it stops", () => {
    let state = commands(new Map(), [{ key: "a", busy: true, ai: false }], t0);
    state = commands(state.runs, [{ key: "a", busy: true, ai: true }], t0 + 1_000);
    state = commands(state.runs, [{ key: "a", busy: false, ai: false }], t0 + 10 * LONG_COMMAND_MS);
    expect(state.news).toEqual([]);
  });

  it("a tab gone takes its run with it", () => {
    let state = commands(new Map(), [{ key: "a", busy: true, ai: false }], t0);
    state = commands(state.runs, [], t0 + 10 * LONG_COMMAND_MS);
    expect(state.news).toEqual([]);
    expect(state.runs.size).toBe(0);
  });
});

describe("the gate", () => {
  it("lets the same news about the same tab through once in a while", () => {
    const gate = new Gate();
    const done = { key: "a", kind: "turnEnded" as const };
    expect(gate.admits(done, 0)).toBe(true);
    expect(gate.admits(done, 5_000)).toBe(false);
    expect(gate.admits({ key: "a", kind: "waitingForYou" }, 6_000)).toBe(true);
    expect(gate.admits({ key: "b", kind: "turnEnded" }, 6_000)).toBe(true);
    expect(gate.admits(done, 6_000 + QUIET_MS)).toBe(true);
  });
});

describe("what a notification says", () => {
  it("says the kind of thing, never the tab's text", () => {
    expect(bodyOf("turnEnded")).toBe("Terminou o turno.");
    expect(bodyOf("waitingForYou")).toBe("Espera você.");
    expect(bodyOf("commandEnded")).toBe("O comando terminou.");
    expect(bodyOf("finished")).toBe("Concluído.");
  });

  it("numbers each tab the same every time, as a positive 32-bit integer", () => {
    const id = idOf("w\u00003");
    expect(idOf("w\u00003")).toBe(id);
    expect(idOf("w\u00004")).not.toBe(id);
    for (const key of ["", "a", "workspace com nome longo\u0000123", "é\u00001"]) {
      expect(Number.isInteger(idOf(key))).toBe(true);
      expect(idOf(key)).toBeGreaterThan(0);
      expect(idOf(key)).toBeLessThan(2 ** 31);
    }
  });
});
