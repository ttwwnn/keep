import { describe, expect, it } from "vitest";
import { HostAsks, hostAskNote, keptPasswords, saveRequest } from "./passwords";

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

describe("a server that takes only a password", () => {
  it("says why it asks, with the host's name in the field, or the refused one's", () => {
    const novo = hostAskNote({ host: "servidor", linked: null });
    expect(novo.name).toBe("servidor");
    expect(novo.note).toContain("O servidor servidor só entra com senha");
    const recusada = hostAskNote({ host: "servidor", linked: "senha do servidor" });
    expect(recusada.name).toBe("senha do servidor");
    expect(recusada.note).toContain("servidor recusou a senha “senha do servidor”");
  });

  it("asks each host once, one at a time, never over the card, and again once a password was given", () => {
    const asks = new HostAsks();
    asks.add([{ host: "a", linked: null }, { host: "b", linked: null }, { host: "a", linked: null }]);
    expect(asks.next(true)).toBeNull();
    expect(asks.next(false)?.host).toBe("a");
    expect(asks.next(false)?.host).toBe("b");
    expect(asks.next(false)).toBeNull();
    // Cancelado: the next look at the host, failing the same, asks nothing.
    asks.add([{ host: "a", linked: null }]);
    expect(asks.next(false)).toBeNull();
    // Given: a refusal of the one given asks again.
    asks.answered("b");
    asks.add([{ host: "b", linked: "b" }]);
    expect(asks.next(false)).toEqual({ host: "b", linked: "b" });
  });
});
