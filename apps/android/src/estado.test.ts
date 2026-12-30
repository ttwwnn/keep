import { describe, expect, it } from "vitest";
import type { Aba } from "./api";
import {
  abaDoAviso, aceitaResposta, atividade, comNumero, corDoNome, detalhe, estadoDaAba, ponto, abasDoWorkspace, estadoDoWorkspace, marcaNaoVistas, noTrabalho, nomeDaPasta, subDaAba, temPontinho, tinta,
} from "./estado";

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

it("o Responder é só da aba cuja IA parou numa pergunta; a espera declarada (keep estado) só pinta a linha", () => {
  expect(aceitaResposta(aba({ nivel: "bloqueado", estado_texto: "um alerta" }))).toBe(false);
  expect(aceitaResposta(aba({ nivel: "bloqueado", ia: "parado" }))).toBe(false);
  expect(aceitaResposta(aba({ ia: "esperando" }))).toBe(true);
  expect(aceitaResposta(aba({ ia: "esperando", acabou: true }))).toBe(false);
  expect(aceitaResposta(aba({ ia: "trabalhando" }))).toBe(false);
});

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
    expect(estadoDoWorkspace({ ...geral, ia: "trabalhando" }, [])).toBe("trabalhando");
    expect(estadoDoWorkspace({ ...geral, nivel: "bloqueado" }, [])).toBe("espera você");
    expect(estadoDoWorkspace(geral, [])).toBeUndefined();
  });

  it("vale o workspace inteiro: a espera, depois o trabalho, depois o que ficou rodando, depois o fim da geral", () => {
    const terminou = { ...geral, nivel: "concluido" };
    // Pedido de 11/12/2026: the general tab over said "turno encerrado" with the others at work.
    expect(estadoDoWorkspace(terminou, [aba({ ocupada: true, comando: "claude", ia: "trabalhando", modo: "bypass" })]))
      .toBe("trabalhando");
    expect(estadoDoWorkspace(terminou, [aba({ ia: "esperando" })])).toBe("espera você");
    expect(estadoDoWorkspace({ ...geral, ia: "esperando" }, [aba({ ia: "esperando" }), aba({ ia: "trabalhando" })]))
      .toBe("2 esperam você");
    expect(estadoDoWorkspace(terminou, [aba({ ia: "trabalhando", segundo_plano: ["1 shell"] })]))
      .toBe("em segundo plano");
    expect(estadoDoWorkspace(terminou, [aba({ acabou: true, ocupada: true })])).toBe("terminou");
    expect(estadoDoWorkspace(terminou, [aba({ ia: "parado" })])).toBe("terminou");
    // A workspace without a general tab: its tabs say it all the same.
    expect(estadoDoWorkspace(undefined, [aba({ ocupada: true })])).toBe("trabalhando");
    expect(estadoDoWorkspace(undefined, [aba({ ia: "parado" })])).toBeUndefined();
  });
});

describe("o estado de uma aba na lista", () => {
  it("o que a aba disse vem antes da IA dela", () => {
    expect(atividade(aba({ nivel: "bloqueado", ia: "trabalhando" }))).toBe("esperando");
    expect(atividade(aba({ nivel: "concluido", ia: "esperando" }))).toBe("acabou");
    expect(atividade(aba({ nivel: "parado", ia: "esperando" }))).toBe("esperando");
    expect(atividade(aba({ nivel: "trabalhando", ia: "parado" }))).toBe("trabalhando");
    expect(atividade(aba({ ia: "desconhecido" }))).toBeUndefined();
    expect(atividade(aba({}))).toBeUndefined();
  });

  it("o turno em andamento e o shell que ele deixou vencem o «trabalhando» e o «concluído» que ela disse", () => {
    const shell = { ia: "trabalhando", segundo_plano: ["1 shell"] };
    expect(atividade(aba({ nivel: "concluido", ia: "trabalhando" }))).toBe("trabalhando");
    expect(atividade(aba({ nivel: "concluido", ...shell }))).toBe("segundo plano");
    expect(atividade(aba({ nivel: "trabalhando", ...shell }))).toBe("segundo plano");
    expect(atividade(aba({ nivel: "concluido", ia: "parado" }))).toBe("acabou");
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

  it("o nome da aba, e o do workspace pela geral, na cor do estado como no Mac; sem cor própria, o cinza da lista", () => {
    expect(corDoNome(aba({ ocupada: true, comando: "claude", ia: "trabalhando", modo: "bypass" }))).toBe("modo-bypass");
    expect(corDoNome(aba({ ia: "esperando", modo: "bypass" }))).toBe("esperando");
    expect(corDoNome(aba({ ia: "trabalhando", segundo_plano: ["1 shell"] }))).toBe("segundo-plano");
    expect(corDoNome(aba({ pausada: true }))).toBe("pausada");
    // The Mac's title has no colour of its own here: only the mark before it, the phone's dot.
    expect(corDoNome(aba({ ocupada: true, comando: "claude", ia: "trabalhando" }))).toBeUndefined();
    expect(corDoNome(aba({ ocupada: true, comando: "npm" }))).toBeUndefined();
    expect(corDoNome(aba({ ia: "parado" }))).toBeUndefined();
    expect(corDoNome(aba({}))).toBeUndefined();
  });

  it("a aba que espera a pessoa entra nos pontinhos do cabeçalho, em laranja", () => {
    const espera = aba({ ocupada: true, ia: "esperando" });
    expect(temPontinho(espera)).toBe(true);
    expect(tinta(espera)).toBe("esperando");
    expect(temPontinho(aba({ ia: "trabalhando" }))).toBe(true);
    expect(temPontinho(aba({ ia: "parado" }))).toBe(false);
    expect(temPontinho(aba({ acabou: true, nivel: "bloqueado" }))).toBe(false);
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
    expect(estadoDaAba(fundo)).toBe("em segundo plano: 1 shell, 1 monitor");
    // What the tab said of itself comes first, as always.
    expect(atividade({ ...fundo, nivel: "bloqueado" })).toBe("esperando");
    // The general tab's own, and another tab's: not over yet.
    expect(estadoDoWorkspace(fundo, [])).toBe("em segundo plano");
    const terminou = aba({ nivel: "concluido" });
    expect(estadoDoWorkspace(terminou, [fundo])).toBe("em segundo plano");
    expect(estadoDoWorkspace(terminou, [aba({ ia: "parado" })])).toBe("terminou");
  });

  it("a pasta vai pelo nome dela, e a pessoal como ~; o cabeçalho não repete o nome nem diz o único computador", () => {
    expect(["/Users/ana/Projetos/loja", "/home/ana/loja/", "/Users/ana", "/root", "C:\\Users\\ana", "C:\\Users\\ana\\loja", "/"].map(nomeDaPasta))
      .toEqual(["loja", "loja", "~", "~", "~", "loja", "/"]);
    expect(subDaAba("Loja", "revisar", null)).toBe("Loja");
    expect(subDaAba("Loja", "revisar", "Mac")).toBe("Loja · Mac");
    expect(subDaAba("Loja", "Loja", "Mac")).toBe("Mac");
    expect(subDaAba("Loja", null, null)).toBeUndefined();
  });

  it("a linha sob o nome é o que a aba disse ou a pasta; o estado em palavras fica para o leitor de tela", () => {
    expect(detalhe(aba({ estado_texto: "revisando o PR", ia: "esperando" }))).toBe("revisando o PR");
    for (const [ia, dito] of [["esperando", "espera você"], ["trabalhando", "trabalhando"], ["parado", "turno encerrado"], ["desconhecido", undefined]] as const) {
      expect(detalhe(aba({ ia }))).toBe("/p");
      expect(estadoDaAba(aba({ ia }))).toBe(dito);
    }
  });
});

it("a aba pausada tem cor própria, não trabalha nem espera, e o workspace todo pausado diz pausado", () => {
  const pausada = aba({ id: 2, ocupada: true, comando: "claude", ia: "esperando", nivel: "bloqueado", pausada: true });
  expect(tinta(pausada)).toBe("pausada");
  expect(ponto(pausada)).toBe("ponto pausada");
  expect(noTrabalho(pausada)).toBe(false);
  expect(atividade(pausada)).toBeUndefined();
  expect(estadoDaAba(pausada)).toBe("pausada por você");
  expect(detalhe({ ...pausada, estado_texto: "de antes da pausa" })).toBe("/p");
  expect(estadoDoWorkspace(undefined, [pausada])).toBe("pausado");
  // Uma só pausada não esconde a outra que espera.
  expect(estadoDoWorkspace(undefined, [pausada, aba({ id: 3, ia: "esperando" })])).toBe("espera você");
});

it("a aba que disse trabalhando, com o turno do Claude acabado e só um shell rodando, fica azul, não na cor do modo", () => {
  const shell = aba({ nivel: "trabalhando", ia: "trabalhando", segundo_plano: ["1 shell"], modo: "bypass" });
  expect(corDoNome(shell)).toBe("segundo-plano");
  expect(corDoNome({ ...shell, segundo_plano: [] })).toBe("modo-bypass");
});

it("o turno que acabou fora da vista fica verde-limão até a aba ser aberta, e a geral espera as outras", () => {
  const ws = (abas: Aba[]) => [{ nome: "W", dado: null, geral: 1, abas }];
  const geral = aba({ id: 1, ia: "trabalhando" });
  const outra = aba({ id: 2, ia: "trabalhando" });
  let r = marcaNaoVistas(ws([geral, outra]), { antes: {}, naoVistas: [] }, null);
  // A outra acaba; a geral ainda trabalha.
  r = marcaNaoVistas(ws([geral, { ...outra, ia: "parado" }]), r.vistas, null);
  expect(corDoNome(r.workspaces[0].abas[1])).toBe("turno-nao-visto");
  // A geral acaba com a outra esperando: cinza até a outra parar de segurar.
  const esperando = { ...outra, ia: "esperando" };
  r = marcaNaoVistas(ws([{ ...geral, ia: "parado" }, esperando]), r.vistas, null);
  expect(r.workspaces[0].abas[0].naoVista).toBeUndefined();
  r = marcaNaoVistas(ws([{ ...geral, ia: "parado" }, { ...outra, ia: "parado" }]), r.vistas, null);
  expect(r.workspaces[0].abas[0].naoVista).toBe(true);
  // Aberta aqui, apaga; a que nunca trabalhou à vista não acende.
  r = marcaNaoVistas(ws([{ ...geral, ia: "parado" }, { ...outra, ia: "parado" }]), r.vistas, "W␟1");
  expect(r.workspaces[0].abas[0].naoVista).toBeUndefined();
  expect(marcaNaoVistas(ws([aba({ id: 3, ia: "parado" })]), { antes: {}, naoVistas: [] }, null).workspaces[0].abas[0].naoVista)
    .toBeUndefined();
});
