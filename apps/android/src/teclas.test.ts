import { describe, expect, it, vi } from "vitest";
import { PADRAO, comModificadores, ehAviso, ehMouseSemLugar, fonteNaGrade, fontePincada, guardadas, lidas, seta } from "./teclas";

describe("a barra de teclas", () => {
  it("lê os nomes em qualquer caixa e o resto como texto", () => {
    const t = lidas("  esc TAB Ctrl ← | git\tJoy colar ");
    expect(t.map((x) => x.rotulo)).toEqual(["Esc", "Tab", "Ctrl", "←", "|", "git", "✥", "Colar"]);
    expect(t[0]).toEqual({ tipo: "texto", rotulo: "Esc", dados: "\x1b" });
    expect(t[3]).toEqual({ tipo: "seta", rotulo: "←", seta: "D" });
    expect(t[5]).toEqual({ tipo: "texto", rotulo: "git", dados: "git" });
    expect(t[7]).toEqual({ tipo: "acao", rotulo: "Colar", acao: "colar" });
    expect(lidas("  ")).toEqual([]);
    expect(lidas("F1 f5 F12 F13")).toEqual([
      { tipo: "texto", rotulo: "F1", dados: "\x1bOP" },
      { tipo: "texto", rotulo: "F5", dados: "\x1b[15~" },
      { tipo: "texto", rotulo: "F12", dados: "\x1b[24~" },
      { tipo: "texto", rotulo: "F13", dados: "F13" },
    ]);
  });

  it("começa pelo Esc, com as teclas do pedido, o joystick, colar e copiar, e a caixa no fim", () => {
    expect(lidas(PADRAO).map((x) => x.rotulo)).toEqual([
      "Esc", "Tab", "Ctrl", "Alt", "←", "↑", "↓", "→", "|", "~", "/", "✥", "Colar", "Copiar", "Compor",
    ]);
    expect(lidas("compor")[0]).toEqual({ tipo: "acao", rotulo: "Compor", acao: "compor" });
  });

  it("troca a barra de antes, guardada sem mudança, pela de agora, e não toca na que a pessoa escreveu", () => {
    let g: string | null = null;
    vi.stubGlobal("localStorage", { getItem: () => g });
    const de = (x: string | null) => ((g = x), guardadas());
    expect(de(null)).toBe(PADRAO);
    expect(de("Compor Esc Tab Ctrl Alt ← ↑ ↓ → | ~ / Joy Colar Copiar")).toBe(PADRAO);
    expect(de("Compor Esc git")).toBe("Compor Esc git");
    vi.unstubAllGlobals();
  });

  it("manda as setas como o terminal pede", () => {
    expect(seta("A", false)).toBe("\x1b[A");
    expect(seta("D", true)).toBe("\x1bOD");
    expect(seta("C", true, true)).toBe("\x1b[1;5C");
    expect(seta("B", false, false, true)).toBe("\x1b[1;3B");
    expect(seta("A", false, true, true)).toBe("\x1b[1;7A");
  });

  it("aplica Ctrl e Alt à tecla seguinte", () => {
    expect(comModificadores("c", true, false)).toBe("\x03");
    expect(comModificadores("C", true, false)).toBe("\x03");
    expect(comModificadores("[", true, false)).toBe("\x1b");
    expect(comModificadores(" ", true, false)).toBe("\0");
    expect(comModificadores("?", true, false)).toBe("\x7f");
    expect(comModificadores("1", true, false)).toBe("1");
    expect(comModificadores("ls", true, false)).toBe("ls");
    expect(comModificadores("b", false, true)).toBe("\x1bb");
    expect(comModificadores("x", true, true)).toBe("\x1b\x18");
    expect(comModificadores("é", false, false)).toBe("é");
  });

  it("muda a fonte com a pinça, de 8 a 32", () => {
    expect(fontePincada(13, 100, 200)).toBe(26);
    expect(fontePincada(13, 100, 50)).toBe(8);
    expect(fontePincada(20, 100, 400)).toBe(32);
    expect(fontePincada(13, 0, 50)).toBe(13);
  });

  it("encolhe a fonte até a linha do computador caber na largura do celular", () => {
    // 45 columns at 13 px: 95 of them need 6.1, below what a pinch gives.
    expect(fonteNaGrade(13, [45, 35], [95, 30])).toBe(6.1);
    expect(fonteNaGrade(13, [45, 35], [120, 40])).toBe(4.8);
    // Narrower than the phone: as it was. A taller one, down to 8, and the rest below.
    expect(fonteNaGrade(13, [45, 35], [40, 30])).toBe(13);
    expect(fonteNaGrade(13, [45, 35], [45, 50])).toBe(9);
    expect(fonteNaGrade(13, [45, 35], [45, 200])).toBe(8);
    // xterm.js refuses a font under 1.
    expect(fonteNaGrade(13, [45, 35], [1000, 40])).toBe(1);
  });
});

describe("os avisos do terminal", () => {
  it("o relato do mouse sem lugar não vai à aba; o com lugar e o que se digita vão", () => {
    for (const ruim of ["\x1b[<64;NaN;NaNM", "\x1b[<0;NaN;3m", "\x1b[<0;3;NaNM", "\x1b[32;NaN;NaNM"]) expect(ehMouseSemLugar(ruim)).toBe(true);
    for (const bom of ["\x1b[<64;7;21M", "NaN;NaNM", "\x1b[200~NaN;NaNM\x1b[201~", "\x1b[A"]) expect(ehMouseSemLugar(bom)).toBe(false);
  });

  it("separa o foco e o mouse que o xterm.js relata do que se digita", () => {
    // Read off the Galaxy, a long press on the Claude Code's tab: focus out and in, a move with no button.
    for (const aviso of ["\x1b[O", "\x1b[I", "\x1b[<35;7;21M", "\x1b[<0;10;3m", "\x1b[32;10;3M"]) expect(ehAviso(aviso)).toBe(true);
    for (const digitado of ["a", "\x1b", "\x1b[A", "\x1b[1;5C", "\x1b[200~texto\x1b[201~", "\x1b[O\x1b[I", "x\x1b[I"]) {
      expect(ehAviso(digitado)).toBe(false);
    }
  });
});
