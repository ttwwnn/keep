import { describe, expect, it } from "vitest";
import { celulaDoCaractere, ehRegua, inicios, recuo } from "./reflui";

describe("a grade do computador nas linhas do celular", () => {
  it("corta a régua e a moldura, nunca o texto", () => {
    expect(ehRegua("─".repeat(98))).toBe(true);
    expect(ehRegua("  ╭──────╮  ")).toBe(true);
    expect(ehRegua("│ texto │")).toBe(false);
    expect(ehRegua("medium · /effort Syn")).toBe(false);
    expect(ehRegua("     ")).toBe(false);
  });

  it("recua as linhas seguintes até onde o texto começa, no máximo 6", () => {
    expect(recuo("  mensagem")).toBe(2);
    expect(recuo("● texto")).toBe(0);
    expect(recuo(" ".repeat(60) + "Jump to bottom")).toBe(6);
    expect(recuo("    ")).toBe(0);
  });

  it("acha a célula de cada caractere, a larga ocupando duas", () => {
    // "a", "界" (two cells, the second ""), "b", a blank one
    const inicio = inicios(["a", "界", "", "b", " "]);
    expect(inicio).toEqual([0, 1, 2, 2, 3, 4]);
    expect([0, 1, 2, 3].map((k) => celulaDoCaractere(inicio, k))).toEqual([0, 1, 3, 4]);
    expect(celulaDoCaractere(inicio, 9)).toBe(5);
    // A combining mark rides on its cell's characters, as xterm.js draws them (getChars).
    const comAcento = inicios(["e\u0301", "x"]);
    expect(comAcento).toEqual([0, 2, 3]);
    expect([0, 1, 2].map((k) => celulaDoCaractere(comAcento, k))).toEqual([0, 0, 1]);
  });
});
