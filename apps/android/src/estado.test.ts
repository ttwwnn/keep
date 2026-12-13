import { describe, expect, it } from "vitest";
import type { Aba } from "./api";
import { abaDoAviso, atividade, comNumero, detalhe, ponto, abasDoWorkspace, estadoDoWorkspace, noTrabalho, tinta } from "./estado";

it("o número da aba vai entre a marca da IA e o nome", () => {
  expect(comNumero(15, "APK: pinça muda a fonte", false)).toBe("15 APK: pinça muda a fonte");
  expect(comNumero(15, "✳ APK: pinça", false)).toBe("✳ 15 APK: pinça");
  expect(comNumero(3, "◐ 2 coisas", false)).toBe("◐ 3 2 coisas");
  expect(comNumero(3, "zsh", false)).toBe("3 zsh");
});

it("a aba geral do workspace vai sem número", () => {
  expect(comNumero(2, "Keep", true)).toBe("Keep");
  expect(comNumero(2, "✳ Keep", true)).toBe("✳ Keep");
});

const aba = (mais: Partial<Aba>): Aba => ({ ...abaDoAviso(1, "aba"), pasta: "/p", ...mais });

describe("a aba geral no cabeçalho", () => {
  const primeira = aba({ id: 1, titulo: "Geral" });
  const geral = aba({ id: 7, titulo: "Uma tarefa" });
  const painel = aba({ id: 9, painel_de: 7 });
  const abas = [primeira, geral, painel];

  it("abre a aba identificada pelo servidor e não a repete na lista", () => {
    expect(abasDoWorkspace(abas, 7)).toEqual({ geral, outras: [primeira, painel] });
  });

  it("não adivinha a aba geral pelo nome ou pela posição e não escolhe um painel", () => {
    for (const id of [null, 8, 9]) {
      expect(abasDoWorkspace(abas, id)).toEqual({ geral: undefined, outras: abas });
    }
  });

  it("mostra o trabalho e a espera da geral", () => {
    expect(estadoDoWorkspace({ ...geral, ia: "trabalhando" }, [])).toEqual({ texto: "trabalhando", tinta: "ocupado" });
    expect(estadoDoWorkspace({ ...geral, nivel: "bloqueado" }, [])).toEqual({ texto: "espera você", tinta: "esperando" });
    expect(estadoDoWorkspace(geral, [])).toBeUndefined();
  });

  it("vale o workspace inteiro: a espera, depois o trabalho, depois o que ficou rodando, depois o fim da geral", () => {
    const terminou = { ...geral, nivel: "concluido" };
    // Pedido de 11/12/2026: the general tab over said "turno encerrado" with the others at work.
    expect(estadoDoWorkspace(terminou, [aba({ ocupada: true, comando: "claude", ia: "trabalhando", modo: "bypass" })]))
      .toEqual({ texto: "trabalhando", tinta: "modo-bypass" });
    expect(estadoDoWorkspace(terminou, [aba({ ia: "esperando" })])).toEqual({ texto: "espera você", tinta: "esperando" });
    expect(estadoDoWorkspace({ ...geral, ia: "esperando" }, [aba({ ia: "esperando" }), aba({ ia: "trabalhando" })]))
      .toEqual({ texto: "2 esperam você", tinta: "esperando" });
    expect(estadoDoWorkspace(terminou, [aba({ ia: "trabalhando", segundo_plano: ["1 shell"] })]))
      .toEqual({ texto: "em segundo plano", tinta: "segundo-plano" });
    expect(estadoDoWorkspace(terminou, [aba({ acabou: true, ocupada: true })])).toEqual({ texto: "terminou", tinta: "terminou" });
    expect(estadoDoWorkspace(terminou, [aba({ ia: "parado" })])).toEqual({ texto: "terminou", tinta: "terminou" });
    // A workspace without a general tab: its tabs say it all the same.
    expect(estadoDoWorkspace(undefined, [aba({ ocupada: true })])).toEqual({ texto: "trabalhando", tinta: "ocupado" });
    expect(estadoDoWorkspace(undefined, [aba({ ia: "parado" })])).toBeUndefined();
  });
});

describe("o estado de uma aba na lista", () => {
  it("o que a aba disse vem antes da IA dela", () => {
    expect(atividade(aba({ nivel: "bloqueado", ia: "trabalhando" }))).toBe("esperando");
    expect(atividade(aba({ nivel: "concluido", ia: "esperando" }))).toBe("acabou");
    expect(atividade(aba({ nivel: "parado", ia: "esperando" }))).toBe("esperando");
    expect(atividade(aba({ ia: "desconhecido" }))).toBeUndefined();
    expect(atividade(aba({}))).toBeUndefined();
  });

  it("o ponto", () => {
    expect(ponto(aba({ acabou: true, ia: "esperando" }))).toBe("ponto vazio");
    expect(ponto(aba({ ocupada: true, ia: "esperando" }))).toBe("ponto esperando");
    expect(ponto(aba({ nivel: "bloqueado" }))).toBe("ponto esperando");
    expect(ponto(aba({ ocupada: true, ia: "trabalhando" }))).toBe("ponto ocupado");
    // The Claude in front of the shell, its turn over: not busy, in the Mac's grey of a turn over.
    expect(ponto(aba({ ocupada: true, ia: "parado", clientes: 1 }))).toBe("ponto turno-encerrado");
    expect(ponto(aba({ ocupada: true, ia: "parado" }))).toBe("ponto turno-encerrado");
    // A screen that cannot say: the command in front of the shell is what shows.
    expect(ponto(aba({ ocupada: true, ia: "desconhecido" }))).toBe("ponto ocupado");
    expect(ponto(aba({ ocupada: true }))).toBe("ponto ocupado");
    expect(ponto(aba({ clientes: 2 }))).toBe("ponto anexado");
    expect(ponto(aba({}))).toBe("ponto parado");
  });

  it("a cor é a do Mac: o modo do Claude no turno, senão a marca do programa", () => {
    for (const modo of ["plan", "acceptEdits", "bypass", "auto"]) {
      expect(tinta(aba({ ocupada: true, comando: "claude", ia: "trabalhando", modo }))).toBe(`modo-${modo}`);
    }
    expect(tinta(aba({ ocupada: true, comando: "claude", ia: "trabalhando" }))).toBe("claude");
    expect(tinta(aba({ ocupada: true, comando: "codex", ia: "trabalhando" }))).toBe("codex");
    // Claude Code's process is called after its version: the AI the core found names it, as on the Mac.
    expect(tinta(aba({ ocupada: true, comando: "2.1.345", programa: "claude", ia: "trabalhando" }))).toBe("claude");
    expect(tinta(aba({ ocupada: true, comando: "node", programa: "codex", ia: "trabalhando" }))).toBe("codex");
    expect(tinta(aba({ ocupada: true, comando: "npm" }))).toBe("ocupado");
    // The turn's own colour comes before the mode's, as on the Mac.
    expect(tinta(aba({ comando: "claude", ia: "esperando", modo: "bypass" }))).toBe("esperando");
    expect(tinta(aba({ comando: "claude", ia: "parado" }))).toBe("turno-encerrado");
    expect(tinta(aba({}))).toBeNull();
    expect(tinta(aba({ acabou: true, ocupada: true }))).toBeNull();
  });

  it("no trabalho é o que o Mac põe de pontinho no cabeçalho", () => {
    expect(noTrabalho(aba({ ia: "trabalhando" }))).toBe(true);
    expect(noTrabalho(aba({ ia: "trabalhando", segundo_plano: ["1 shell"] }))).toBe(true);
    expect(noTrabalho(aba({ ocupada: true }))).toBe(true);
    expect(noTrabalho(aba({ ocupada: true, ia: "esperando" }))).toBe(false);
    expect(noTrabalho(aba({ ocupada: true, ia: "parado" }))).toBe(false);
    expect(noTrabalho(aba({ acabou: true, ocupada: true }))).toBe(false);
    expect(noTrabalho(aba({}))).toBe(false);
  });

  it("o turno que acabou com trabalho deixado rodando fica azul, diz qual e segura o workspace", () => {
    const fundo = aba({ ia: "trabalhando", segundo_plano: ["1 shell", "1 monitor"] });
    expect(atividade(fundo)).toBe("segundo plano");
    expect(ponto(fundo)).toBe("ponto segundo-plano");
    expect(detalhe(fundo)).toBe("em segundo plano: 1 shell, 1 monitor");
    // What the tab said of itself comes first, as always.
    expect(atividade({ ...fundo, nivel: "bloqueado" })).toBe("esperando");
    // The general tab's own, and another tab's: not over yet.
    expect(estadoDoWorkspace(fundo, [])?.texto).toBe("em segundo plano");
    const terminou = aba({ nivel: "concluido" });
    expect(estadoDoWorkspace(terminou, [fundo])?.texto).toBe("em segundo plano");
    expect(estadoDoWorkspace(terminou, [aba({ ia: "parado" })])?.texto).toBe("terminou");
  });

  it("a linha sob o nome", () => {
    expect(detalhe(aba({ estado_texto: "revisando o PR", ia: "esperando" }))).toBe("revisando o PR");
    expect(detalhe(aba({ ia: "esperando" }))).toBe("espera você");
    expect(detalhe(aba({ ia: "trabalhando" }))).toBe("trabalhando");
    expect(detalhe(aba({ ia: "parado" }))).toBe("turno encerrado");
    expect(detalhe(aba({ ia: "desconhecido" }))).toBe("/p");
    expect(detalhe(aba({}))).toBe("/p");
  });
});

it("a aba pausada tem cor própria, não trabalha nem espera, e o workspace todo pausado diz pausado", () => {
  const pausada = aba({ id: 2, ocupada: true, comando: "claude", ia: "esperando", nivel: "bloqueado", pausada: true });
  expect(tinta(pausada)).toBe("pausada");
  expect(ponto(pausada)).toBe("ponto pausada");
  expect(noTrabalho(pausada)).toBe(false);
  expect(atividade(pausada)).toBeUndefined();
  expect(detalhe(pausada)).toBe("pausada por você");
  expect(estadoDoWorkspace(undefined, [pausada])).toEqual({ texto: "pausado", tinta: "pausada" });
  // Uma só pausada não esconde a outra que espera.
  expect(estadoDoWorkspace(undefined, [pausada, aba({ id: 3, ia: "esperando" })])).toEqual({ texto: "espera você", tinta: "esperando" });
});
