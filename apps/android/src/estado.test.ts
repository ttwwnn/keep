import { describe, expect, it } from "vitest";
import type { Aba } from "./api";
import { abaDoAviso, atividade, comNumero, detalhe, ponto, abasDoWorkspace, estadoDaGeral } from "./estado";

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
    expect(estadoDaGeral({ ...geral, ia: "trabalhando" }, [])).toBe("trabalhando");
    expect(estadoDaGeral({ ...geral, nivel: "bloqueado" }, [])).toBe("espera você");
  });

  it("só destaca o fim quando as outras abas não ocupam o workspace", () => {
    const terminou = { ...geral, nivel: "concluido" };
    expect(estadoDaGeral(terminou, [aba({ ocupada: true })])).toBe("turno encerrado");
    expect(estadoDaGeral(terminou, [aba({ ia: "esperando" })])).toBe("turno encerrado");
    expect(estadoDaGeral(terminou, [aba({ acabou: true, ocupada: true })])).toBe("terminou");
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
    // The Claude in front of the shell, its turn over: not busy.
    expect(ponto(aba({ ocupada: true, ia: "parado", clientes: 1 }))).toBe("ponto anexado");
    expect(ponto(aba({ ocupada: true, ia: "parado" }))).toBe("ponto parado");
    // A screen that cannot say: the command in front of the shell is what shows.
    expect(ponto(aba({ ocupada: true, ia: "desconhecido" }))).toBe("ponto ocupado");
    expect(ponto(aba({ ocupada: true }))).toBe("ponto ocupado");
    expect(ponto(aba({ clientes: 2 }))).toBe("ponto anexado");
    expect(ponto(aba({}))).toBe("ponto parado");
  });

  it("o turno que acabou com trabalho deixado rodando fica azul, diz qual e segura o workspace", () => {
    const fundo = aba({ ia: "trabalhando", segundo_plano: ["1 shell", "1 monitor"] });
    expect(atividade(fundo)).toBe("segundo plano");
    expect(ponto(fundo)).toBe("ponto segundo-plano");
    expect(detalhe(fundo)).toBe("em segundo plano: 1 shell, 1 monitor");
    // What the tab said of itself comes first, as always.
    expect(atividade({ ...fundo, nivel: "bloqueado" })).toBe("esperando");
    // The general tab's own, and another tab's: not over yet.
    expect(estadoDaGeral(fundo, [])).toBe("em segundo plano");
    const terminou = aba({ nivel: "concluido" });
    expect(estadoDaGeral(terminou, [fundo])).toBe("turno encerrado");
    expect(estadoDaGeral(terminou, [aba({ ia: "parado" })])).toBe("terminou");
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
