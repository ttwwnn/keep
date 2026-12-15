import type { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";
import { leCaixa, ondeComeca } from "./caixaDaIa";

const REGUA = "─".repeat(30);
/** A screen as xterm.js holds it: `~` before a letter dims it, `^` puts the cursor over it. */
function terminal(linhas: string[]): Terminal {
  const celulas = linhas.map((l) => [...l.matchAll(/([~^]?)(.)/gu)].map(([, m, c]) => ({ m, c })));
  return {
    rows: linhas.length,
    buffer: { active: { baseY: 0, getLine: (y: number) => celulas[y] && {
      length: celulas[y].length,
      translateToString: () => celulas[y].map(({ c }) => c).join("").trimEnd(),
      getCell: (x: number) => ({
        getWidth: () => 1, getChars: () => celulas[y][x].c, isDim: () => +(celulas[y][x].m === "~"), isInverse: () => +(celulas[y][x].m === "^"),
      }),
    } } },
  } as unknown as Terminal;
}
const claude = (...caixa: string[]) => terminal(["  resposta", REGUA, ...caixa, REGUA, "  ⏵⏵ auto mode on"]);

describe("a caixa da IA lida da tela", () => {
  it("vazia, também com a sugestão esmaecida e o cursor sobre a primeira letra dela; com texto, o texto", () => {
    expect(leCaixa(claude("❯ ^ "), "claude")).toBe("");
    expect(leCaixa(claude("❯ ^O~n~c~e"), "claude")).toBe("");
    expect(leCaixa(claude("❯ um ^t~", "  dois"), "claude")).toContain("dois");
    expect(leCaixa(claude("❯ ^oi"), "claude")).toBe("oi");
  });

  it("acha a caixa na aba estreita e na baixa, e não a confunde com a conversa nem com uma janela aberta", () => {
    expect(leCaixa(terminal(["  fim", " Nome da conver… ─", "❯ oi", REGUA]), "claude")).toBe("oi");
    expect(leCaixa(terminal(["  fim", REGUA, "❯ "]), "claude")).toBe("");
    expect(leCaixa(terminal(["  fim", "─── ↑ 1 more ─────", "  dois", "  tres"]), "claude")).toBe("dois\ntres");
    expect(leCaixa(terminal(["❯ uma mensagem minha", "  Settings  Status", "  Esc to close"]), "claude")).toBeNull();
    expect(leCaixa(terminal(["• fim", "", "› ~A~s~k", "", "  GPT · ~"]), "codex")).toBe("");
  });

  it("o que fica do começo dela para baixo não rola", () => {
    expect(ondeComeca(["  fim", REGUA, "❯ ", REGUA, "  modo"], "claude")).toBe(1);
    expect(ondeComeca(["  fim", "  Esc to close"], "claude")).toBe(2);
  });
});
