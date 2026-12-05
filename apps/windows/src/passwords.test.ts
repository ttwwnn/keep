import { describe, expect, it } from "vitest";
import { keptPasswords, saveRequest } from "./passwords";

describe("passwords for the AI", () => {
  it("lists the names the core gives, never anything else", () => {
    const answer = { versao: 1, ok: true, _saida: 0, senhas: [{ nome: "GitHub", desde: "04/12 17:30" }, { nome: "x" }, { desde: "y" }] };
    expect(keptPasswords(answer)).toEqual([
      { name: "GitHub", since: "04/12 17:30" },
      { name: "x", since: "" },
    ]);
    expect(keptPasswords({ versao: 1, ok: true, _saida: 0 })).toEqual([]);
    expect(() => keptPasswords({ versao: 1, ok: false, _saida: 1, detalhe: "trancado" })).toThrow("trancado");
  });

  it("asks for a name and a password, or the name alone when editing", () => {
    expect(saveRequest("", "s", null)).toBeNull();
    expect(saveRequest("   ", "s", null)).toBeNull();
    expect(saveRequest("GitHub", "", null)).toBeNull();
    expect(saveRequest(" GitHub ", "s", null)).toEqual({ name: "GitHub", editing: null, password: "s" });
    expect(saveRequest("GitHub pessoal", "", "GitHub")).toEqual({ name: "GitHub pessoal", editing: "GitHub", password: "" });
    expect(saveRequest("", "", "GitHub")).toBeNull();
  });
});
