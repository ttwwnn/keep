import { describe, expect, test } from "vitest";
import type { Aba, Workspace } from "./api";
import { abaDoAviso } from "./estado";
import { abas, comandos, filtra, nota, pastas, type Item } from "./paleta";

const aba = (id: number, mais: Partial<Aba> = {}): Aba => ({ ...abaDoAviso(id, `aba ${id}`), ...mais });
const ws = (nome: string, abasDele: Aba[], mais: Partial<Workspace> = {}): Workspace => ({
  nome,
  dado: null,
  geral: null,
  abas: abasDele,
  ...mais,
});

describe("os comandos", () => {
  test("os da aba só com uma na tela, e o do flutuante pelo lugar do painel", () => {
    const sem = comandos(null, false, false, false).map((i) => i.tipo === "comando" && i.comando);
    expect(sem).toEqual(["buscar-em-todas", "reabrir", "novo-workspace", "senhas", "email", "aparelhos", "teclas", "aparencia"]);
    const na = comandos(aba(1), true, true, false).map((i) => i.tipo === "comando" && i.comando);
    expect(na).toContain("flutuar");
    expect(na).toContain("voltar");
    expect(na).not.toContain("avancar");
    const solta = comandos(aba(1), false, false, false).map((i) => i.tipo === "comando" && i.comando);
    expect(solta).not.toContain("flutuar");
    const flutuante = aba(2, { flutua: { modo: "mostrado", quadro: [1, 1, 5000, 5000] } });
    const doFlutuante = comandos(flutuante, true, false, false).map((i) => i.tipo === "comando" && i.comando);
    expect(doFlutuante).toEqual(expect.arrayContaining(["guardar", "voltar-a-divisao"]));
    expect(doFlutuante).not.toContain("flutuar");
  });
});

describe("as abas e as pastas", () => {
  const lista = [
    ws("api", [aba(1, { titulo: "servidor", pasta: "/p/api" }), aba(2, { titulo: "testes", pasta: "/p/api" })], {
      dado: "API",
    }),
    ws("site", [aba(1, { titulo: "dev", pasta: "/p/site" }), aba(3, { acabou: true, pasta: "/p/morta" })], { geral: 1 }),
  ];

  test("as últimas visitadas primeiro; a geral com o nome do workspace; as que acabaram, não", () => {
    const itens = abas(lista, ["site\u001f1", "api\u001f2"]);
    expect(itens.map((i) => i.rotulo)).toEqual(["site", "testes", "servidor"]);
    expect(itens.find((i) => i.rotulo === "servidor")).toMatchObject({ detalhe: "API · /p/api" });
  });

  test("cada pasta uma vez, no workspace da primeira aba que trabalha nela", () => {
    expect(pastas(lista).map((i) => [i.rotulo, i.tipo === "pasta" && i.workspace])).toEqual([
      ["Nova aba em api", "api"],
      ["Nova aba em site", "site"],
    ]);
  });

  test("as do zoxide de lá depois, cada uma num workspace com o nome dela, sem as que já estão na lista", () => {
    const doZoxide = ["/p/api", "/home/ana/www/vendas", "/x/Site", "/", "/home/ana/www/vendas", "/home/ana/notas"];
    expect(pastas(lista, doZoxide).map((i) => [i.rotulo, i.tipo === "pasta" && i.workspace, i.tipo === "pasta" && i.pasta])).toEqual([
      ["Nova aba em api", "api", "/p/api"],
      ["Nova aba em site", "site", "/p/site"],
      // /p/api, a tab's already; /x/Site, the workspace "site" there; "/", no name; vendas, once.
      ["Novo workspace em vendas", "vendas", "/home/ana/www/vendas"],
      ["Novo workspace em notas", "notas", "/home/ana/notas"],
    ]);
  });
});

describe("o que se digita", () => {
  const item = (rotulo: string, detalhe = ""): Item => ({ tipo: "aba", workspace: "w", aba: 1, rotulo, detalhe, geral: false });

  test("sem acento nem caixa, todas as palavras, o começo antes do meio", () => {
    expect(nota(item("Pré-visualização"), "pre")).toBe(0);
    expect(nota(item("abrir o servidor"), "serv")).toBe(1);
    expect(nota(item("reservado"), "serv")).toBe(2);
    expect(nota(item("x", "/p/api"), "api")).toBe(3);
    expect(nota(item("dividir à direita"), "div abaixo")).toBeNull();
    expect(nota(item("qualquer"), "  ")).toBe(0);
  });

  test("os melhores primeiro, e entre iguais a ordem de antes", () => {
    const itens = [item("reservado"), item("servidor um"), item("outro"), item("servidor dois")];
    expect(filtra(itens, "serv").map((i) => i.rotulo)).toEqual(["servidor um", "servidor dois", "reservado"]);
  });
});
