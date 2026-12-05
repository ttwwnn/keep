import { describe as group, expect, it } from "vitest";
import { describe, draftOf, emailBook, emptyDraft, missing, providerFor, rule, toCore } from "./email";

const answer = {
  versao: 1,
  ok: true,
  _saida: 0,
  padrao: "Trabalho",
  contas: [
    {
      nome: "Trabalho",
      endereco: "eu@example.com",
      exibicao: "Eu Mesmo",
      servidor: "smtp.gmail.com",
      porta: 587,
      seguranca: "starttls",
      usuario: "eu@example.com",
      permitidos: ["colega@example.org", "@example.net"],
      qualquer: false,
      por_hora: 30,
      por_dia: 100,
      tamanho_mb: 10,
      ligada: true,
      padrao: true,
      usados: { hora: 2, dia: 5 },
    },
    { endereco: "sem-nome@example.com" },
  ],
  provedores: [
    { id: "gmail", nome: "Gmail / Google Workspace", servidor: "smtp.gmail.com", porta: 587, seguranca: "starttls", dominios: ["gmail.com"], dica: "senha de app" },
    { id: "yahoo", nome: "Yahoo", servidor: "smtp.mail.yahoo.com", porta: 465, seguranca: "tls", dominios: ["yahoo.com.br"], dica: "" },
  ],
  enviados: [
    { quando: "2026-12-05T14:03:22-03:00", conta: "Trabalho", para: ["colega@example.org"], cc: ["eu@example.com"], resultado: "enviado" },
    { quando: "2026-12-05T14:05:00-03:00", conta: "Trabalho", para: ["x@example.com"], resultado: "recusado", detalhe: "fora da regra" },
  ],
};

group("e-mail accounts for the AI", () => {
  it("reads what the core lists, never a password", () => {
    const book = emailBook(answer);
    expect(book.accounts).toHaveLength(1);
    expect(book.accounts[0]).toMatchObject({ name: "Trabalho", allowed: ["colega@example.org", "@example.net"], isDefault: true, usedHour: 2, on: true });
    expect(JSON.stringify(book)).not.toContain("senha\"");
    expect(book.providers.map((p) => p.id)).toEqual(["gmail", "yahoo"]);
    expect(book.sent.map(describe)).toEqual([
      "05/12 14:03 · Trabalho → colega@example.org, eu@example.com: enviado",
      "05/12 14:05 · Trabalho → x@example.com: recusado: fora da regra",
    ]);
    expect(rule(book.accounts[0])).toBe(
      "eu@example.com · para eu@example.com, colega@example.org, @example.net · até 30 por hora e 100 por dia (2 na última hora)",
    );
    expect(() => emailBook({ versao: 1, ok: false, _saida: 1, detalhe: "não se lê" })).toThrow("não se lê");
  });

  it("knows the service by the address's domain", () => {
    const { providers } = emailBook(answer);
    expect(providerFor(" Eu@GMAIL.com ", providers)?.server).toBe("smtp.gmail.com");
    expect(providerFor("eu@yahoo.com.br", providers)?.security).toBe("tls");
    expect(providerFor("eu@example.com", providers)).toBeNull();
  });

  it("asks for what Guardar needs, and the password only for a new one", () => {
    const d = { ...emptyDraft(), name: "Trabalho", address: "eu@example.com", server: "smtp.example.com", password: "x" };
    expect(missing(d, null)).toBeNull();
    expect(missing({ ...d, name: " " }, null)).toContain("nome");
    expect(missing({ ...d, server: "" }, null)).toContain("servidor");
    expect(missing({ ...d, port: "0" }, null)).toContain("porta");
    expect(missing({ ...d, port: "58a" }, null)).toContain("porta");
    expect(missing({ ...d, password: "" }, null)).toContain("senha");
    expect(missing({ ...d, password: "" }, "Trabalho")).toBeNull();
    expect(missing({ ...d, perDay: "0" }, null)).toContain("limites");
  });

  it("sends the account to the core whole, the user being the address unless another was typed", () => {
    const book = emailBook(answer);
    const draft = draftOf(book.accounts[0]);
    expect(draft.user).toBe("");
    expect(draft.password).toBe("");
    expect(draft.allowed).toBe("colega@example.org, @example.net");
    expect(toCore({ ...draft, password: "s3nh@" })).toEqual({
      nome: "Trabalho",
      endereco: "eu@example.com",
      exibicao: "Eu Mesmo",
      servidor: "smtp.gmail.com",
      porta: 587,
      seguranca: "starttls",
      usuario: "eu@example.com",
      senha: "s3nh@",
      permitidos: "colega@example.org, @example.net",
      qualquer: false,
      por_hora: 30,
      por_dia: 100,
      tamanho_mb: 10,
    });
    expect(toCore({ ...draft, user: " outro " }).usuario).toBe("outro");
  });
});
