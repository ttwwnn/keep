import { describe, expect, it } from "vitest";
import { answer, ask, dialog } from "./store";

// The card of a question holds nothing behind it (ui/movable.ts), so a second question can be asked while one is up:
// it waits its turn, and the first keeps its answer.
describe("a question asked while one is up", () => {
  it("waits, and each gets its own answer", async () => {
    const first = ask({ title: "Primeira", buttons: [{ label: "OK", value: "ok", primary: true }] });
    const second = ask({ title: "Segunda", buttons: [{ label: "Sim", value: "sim", primary: true }] });
    expect(dialog.value?.title).toBe("Primeira");
    answer("ok");
    expect(dialog.value?.title).toBe("Segunda");
    answer(null);
    expect(dialog.value).toBeNull();
    expect(await first).toEqual({ button: "ok", values: {} });
    expect(await second).toBeNull();
  });
});
