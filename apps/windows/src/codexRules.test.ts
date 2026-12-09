import { describe, expect, it } from "vitest";
import { codexRuleRows, rulesAgreed } from "./codexRules";

// Screens read off a real Codex 0.173 and Claude Code 2.1.337 in Keep (06/12/2026), cut to what matters; the same as
// tools/codex-rules-test/main.swift.
const conversation = [
  "  >_ OpenAI Codex (v0.173.0)",
  "",
  "› Amostra visual. Responda com uma frase curta, uma lista de",
  "  dois itens, uma tabela de duas colunas.",
  "",
  "• Esta é uma amostra visual.",
  "",
  "  Worked for 4s • 16:40",
];
const box = ["", "› Ask Codex to do anything", ""];
const footer = ["  GPT-6.2-Sol low · /tmp/conversa", "  ← for agents · ? for shortcuts"];

/** The rows a screen of `lines` gives, with the rows past the text empty, as the terminal reads them; counted. */
let reads = 0;
const on = (lines: string[], cursor: number | null, height = lines.length) => {
  reads = 0;
  return codexRuleRows(height, cursor, (i) => {
    reads++;
    return lines[i] ?? "";
  });
};

describe("codexRuleRows", () => {
  it("finds the box at the foot of the screen, with the cursor in it", () => {
    const idle = [...conversation, ...box, ...footer];
    expect(on(idle, 9)).toEqual({ above: 8, below: 10 });
    expect(on(idle, 9, idle.length + 1)).toEqual({ above: 8, below: 10 });
    expect(on(idle, null)).toBeNull();
  });

  it("goes round a draft of two rows, the cursor on either", () => {
    const draft = [...conversation, "", "› uma linha comprida que o Codex", "  quebra em duas", "", ...footer];
    expect(on(draft, 10)).toEqual({ above: 8, below: 11 });
    expect(on(draft, 9)).toEqual({ above: 8, below: 11 });
  });

  it("finds the box of a new conversation, under empty rows", () => {
    const fresh = ["", "  >_ OpenAI Codex (v0.173.0)", "     /tmp/conversa", ...Array<string>(17).fill(""), ...box, "  ? for shortcuts"];
    expect(on(fresh, 21)).toEqual({ above: 20, below: 22 });
  });

  it("draws nothing round the person's message once the box is gone", () => {
    const question = [...conversation, "", "  Would you like to run the following command?", "", "› 1. Yes, proceed (y)",
      "  2. No, and tell Codex what to do differently (esc)", "", "  Press enter to confirm or esc to cancel"];
    expect(on(question, 2)).toBeNull();
    expect(on(question, 11)).toBeNull();
    const message = ["", "› Amostra visual.", "", ...Array<string>(8).fill("• uma linha da resposta")];
    expect(on(message, 1)).toBeNull();
    const gone = [...conversation, "", "› oi", "", "• Olá!", "", "Token usage: total=10",
      "To continue this session, run codex resume 01", "pessoa@mac conversa % "];
    expect(on(gone, gone.length - 1)).toBeNull();
  });

  it("leaves Claude Code and a shell alone, for one row read", () => {
    const claude = ["⏺ Aqui está.", "", "─".repeat(61), "❯ ", "─".repeat(61), "  ⏸ manual mode on · ? for shortcuts"];
    expect(on(claude, 3)).toBeNull();
    expect(reads).toBe(1);
    expect(on(["pessoa@mac ~ % ls", "Desktop Documents", "pessoa@mac ~ % "], 2)).toBeNull();
    expect(reads).toBe(1);
    expect(on([], 0, 40)).toBeNull();
  });
});

/** What is drawn after each look, kept as the app keeps it: changed only where two looks in a row agree. */
type Place = { above: number; below: number } | null;
const drawnAfter = (looks: Place[], start: Place) => {
  let last = start;
  let shown = start;
  for (const found of looks) {
    if (rulesAgreed(found, last)) shown = found;
    last = found;
  }
  return shown;
};

describe("rulesAgreed", () => {
  // A look taken while Codex was in the middle of redrawing found the box rows away from where it was (seen on the Mac:
  // 26 and 31 for 28 and 30).
  const place = { above: 28, below: 30 };
  it("moves nothing for a look in the middle of a redraw, nor for the one after it", () => {
    expect(drawnAfter([{ above: 26, below: 31 }], place)).toEqual(place);
    expect(drawnAfter([{ above: 26, below: 31 }, place], place)).toEqual(place);
  });

  it("follows the box on the second look, and takes the rules away on the second look without it", () => {
    expect(drawnAfter([{ above: 27, below: 30 }, { above: 27, below: 30 }], place)).toEqual({ above: 27, below: 30 });
    expect(drawnAfter([null], place)).toEqual(place);
    expect(drawnAfter([null, null], place)).toBeNull();
    expect(drawnAfter([{ above: 8, below: 10 }, { above: 8, below: 10 }], null)).toEqual({ above: 8, below: 10 });
  });
});
