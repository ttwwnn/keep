import { describe, expect, test } from "vitest";
import type { Aba } from "./api";
import { antesDoLugar, destinoDoArrasto, dicaDoArrasto, xDoTexto } from "./arrasto";
import { abaDoAviso } from "./estado";
import { antesDe, posta } from "./operacoes";

const aba = (id: number, painel_de: number | null = null, mais: Partial<Aba> = {}): Aba => ({
  ...abaDoAviso(id, `aba ${id}`),
  painel_de,
  ...mais,
});

describe("o workspace arrastado na lista", () => {
  test("solto num lugar, vai logo antes de quem fica depois dele, ou para o fim", () => {
    const nomes = ["a", "b", "c", "d"];
    expect(antesDoLugar(nomes, 0, 2)).toBe("d");
    expect(antesDoLugar(nomes, 3, 0)).toBe("a");
    expect(antesDoLugar(nomes, 1, 3)).toBeNull();
    expect(antesDoLugar(nomes, 2, 1)).toBe("b");
  });

  test("e o computador o põe no lugar em que foi solto", () => {
    const nomes = ["a", "b", "c", "d"];
    for (let de = 0; de < nomes.length; de++) {
      for (let para = 0; para < nomes.length; para++) {
        expect(antesDe(nomes, nomes[de], antesDoLugar(nomes, de, para)).indexOf(nomes[de])).toBe(para);
      }
    }
  });
});

describe("a aba ou o painel arrastado pela alça", () => {
  // In "w": tab 1 with pane 2 split off it, and pane 3 off pane 2; tab 4 alone; tab 5 ended.
  const abas = [aba(1), aba(2, 1), aba(3, 2), aba(4), aba(5, null, { acabou: true })];
  const em = (workspace: string | null, sobre: number | null = null, direita = false, abaixo = false, topo = false) =>
    ({ workspace, aba: sobre, direita, abaixo, topo });

  test("sobre outro workspace, o cabeçalho ou uma linha dele, vai para ele", () => {
    expect(destinoDoArrasto("w", abas[0], abas, em("x"))).toEqual({ para: "x" });
    expect(destinoDoArrasto("w", abas[1], abas, em("x", 7, true))).toEqual({ para: "x" });
  });

  test("sobre outra aba do próprio workspace, nunca junta: só muda de lugar, antes ou depois dela pela metade da linha", () => {
    // Pedido de 13/12/2026: two tabs joined by a drag meant to change their order.
    expect(destinoDoArrasto("w", abas[3], abas, em("w", 1, true, false))).toEqual({ poe: 1, depois: false });
    expect(destinoDoArrasto("w", abas[3], abas, em("w", 1, false, true))).toEqual({ poe: 1, depois: true });
    // Over a pane's row, beside the tab it belongs to; over the general tab's header, to the top.
    expect(destinoDoArrasto("w", abas[3], abas, em("w", 3, true, true))).toEqual({ poe: 1, depois: true });
    expect(destinoDoArrasto("w", abas[3], abas, em("w", 9, false, false, true))).toEqual({ poe: null, depois: false });
    // A pane over its own workspace's rows only leaves its split.
    expect(destinoDoArrasto("w", abas[2], abas, em("w", 4, true))).toEqual({ solta: true });
    expect(destinoDoArrasto("w", abas[1], abas, em("w", 1, false))).toEqual({ solta: true });
    // And the list puts it there, the tab nowhere else.
    expect(posta([1, 4, 6], 4, 1, false)).toEqual([4, 1, 6]);
    expect(posta([1, 4, 6], 1, 6, true)).toEqual([4, 6, 1]);
    expect(posta([1, 4, 6], 6, null, false)).toEqual([6, 1, 4]);
  });

  test("sobre si ou sobre o que foi dividido dele, não vai a lugar nenhum", () => {
    expect(destinoDoArrasto("w", abas[0], abas, em("w", 1, true))).toBeNull();
    expect(destinoDoArrasto("w", abas[0], abas, em("w", 2, true))).toBeNull();
  });

  test("no resto da lista, o painel sai da divisão para uma aba só dele, e a aba fica onde está", () => {
    expect(destinoDoArrasto("w", abas[2], abas, em("w"))).toEqual({ solta: true });
    expect(destinoDoArrasto("w", abas[2], abas, em(null))).toEqual({ solta: true });
    expect(destinoDoArrasto("w", abas[0], abas, em("w"))).toBeNull();
    expect(destinoDoArrasto("w", abas[3], abas, em(null))).toBeNull();
  });

  test("fora da lista, nada", () => {
    expect(destinoDoArrasto("w", abas[1], abas, null)).toBeNull();
  });

  test("a dica diz o que soltar ali faz", () => {
    const rotulo = (id: number) => `aba ${id}`;
    const nome = (w: string) => `Projeto ${w}`;
    expect(dicaDoArrasto({ para: "x" }, rotulo, nome)).toBe("Mover para Projeto x");
    expect(dicaDoArrasto({ junto: 4, direcao: "direita" }, rotulo, nome)).toBe("Juntar à direita de aba 4");
    expect(dicaDoArrasto({ junto: 4, direcao: "abaixo" }, rotulo, nome)).toBe("Juntar abaixo de aba 4");
    expect(dicaDoArrasto({ solta: true }, rotulo, nome)).toBe("Soltar numa aba só dele");
    expect(dicaDoArrasto({ poe: 4, depois: false }, rotulo, nome)).toBe("Pôr antes de aba 4");
    expect(dicaDoArrasto({ poe: 4, depois: true }, rotulo, nome)).toBe("Pôr depois de aba 4");
    expect(dicaDoArrasto({ poe: null, depois: false }, rotulo, nome)).toBe("Pôr no topo");
    expect(dicaDoArrasto(null, rotulo, nome)).toBe("");
  });
});

describe("o texto do arrasto", () => {
  test("fica inteiro na tela: debaixo da cópia da linha, e a 8 px das bordas quando ela passa delas", () => {
    // O Galaxy: 340 px de largura; a linha pega pela alça, à direita, e levada para a esquerda.
    expect(xDoTexto(40, 200, 340)).toBe(40);
    expect(xDoTexto(-180, 200, 340)).toBe(8);
    expect(xDoTexto(300, 200, 340)).toBe(132);
    // Tão largo quanto a tela deixa (o CSS o limita a ela menos 16 px): na borda da esquerda.
    expect(xDoTexto(-50, 324, 340)).toBe(8);
  });
});
