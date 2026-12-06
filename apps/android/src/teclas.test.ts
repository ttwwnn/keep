import { describe, expect, it } from "vitest";
import { PADRAO, comModificadores, fontePincada, lidas, seta } from "./teclas";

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

  it("começa com a caixa de composição, as teclas do pedido, o joystick, colar e copiar", () => {
    expect(lidas(PADRAO).map((x) => x.rotulo)).toEqual([
      "Compor", "Esc", "Tab", "Ctrl", "Alt", "←", "↑", "↓", "→", "|", "~", "/", "✥", "Colar", "Copiar",
    ]);
    expect(lidas("compor")[0]).toEqual({ tipo: "acao", rotulo: "Compor", acao: "compor" });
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
});
