import { describe, expect, test } from "vitest";
import type { Aba } from "./api";
import { DIVISORIA, abaDesenhada, baseNoCelular, dispoe } from "./paineis";
import { abaDoAviso } from "./estado";

const aba = (id: number, painel_de: number | null = null, mais: Partial<Aba> = {}): Aba => ({
  ...abaDoAviso(id, `aba ${id}`),
  painel_de,
  ...mais,
});

describe("a aba desenhada com os painéis", () => {
  test("a divisão como o computador a desenha: à direita lado a lado, abaixo um sobre o outro", () => {
    const abas = [aba(1), aba(2, 1, { direcao: "direita" }), aba(3, 2, { direcao: "abaixo" }), aba(9)];
    const d = abaDesenhada(abas, 3)!;
    expect(d.raiz).toBe(1);
    expect(d.arvore).toEqual({
      kind: "split",
      vertical: true,
      first: { kind: "leaf", id: 1 },
      second: { kind: "split", vertical: false, first: { kind: "leaf", id: 2 }, second: { kind: "leaf", id: 3 } },
    });
    expect(d.todos.map((a) => a.id)).toEqual([1, 2, 3]);
  });

  test("um keep anterior, que não diz o lado, desenha à direita", () => {
    const d = abaDesenhada([aba(1), aba(2, 1)], 1)!;
    expect(d.arvore).toMatchObject({ kind: "split", vertical: true });
  });

  test("o flutuante sai da divisão e o primeiro painel dele fica no lugar; o guardado vai para o pé", () => {
    const quadro: [number, number, number, number] = [1500, 1200, 7000, 7200];
    const abas = [
      aba(1),
      aba(2, 1, { direcao: "direita", flutua: { modo: "mostrado", quadro } }),
      aba(3, 2, { direcao: "abaixo" }),
      aba(4, 1, { direcao: "abaixo", flutua: { modo: "guardado", quadro } }),
    ];
    const d = abaDesenhada(abas, 1)!;
    expect(d.arvore).toEqual({ kind: "split", vertical: true, first: { kind: "leaf", id: 1 }, second: { kind: "leaf", id: 3 } });
    expect(d.flutuantes.map((a) => a.id)).toEqual([2]);
    expect(d.guardados.map((a) => a.id)).toEqual([4]);
    expect(d.todos.map((a) => a.id)).toEqual([1, 3, 2, 4]);
  });

  test("uma aba sozinha é só ela; uma que a lista não tem, nada; e as que acabaram ficam de fora", () => {
    expect(abaDesenhada([aba(1)], 1)!.todos.map((a) => a.id)).toEqual([1]);
    expect(abaDesenhada([aba(1)], 7)).toBeNull();
    const d = abaDesenhada([aba(1), aba(2, 1, { acabou: true })], 1)!;
    expect(d.todos.map((a) => a.id)).toEqual([1]);
  });
});

describe("a divisão disposta na área da aba", () => {
  // 1 | (2 sobre 3): a divisória vertical na parte dada, a horizontal no meio do lado direito.
  const arvore = {
    kind: "split" as const,
    vertical: true,
    first: { kind: "leaf" as const, id: 1 },
    second: { kind: "split" as const, vertical: false, first: { kind: "leaf" as const, id: 2 }, second: { kind: "leaf" as const, id: 3 } },
  };
  const meia = DIVISORIA / 2;

  test("cada lado com a sua parte menos meia divisória, e a divisória entre eles", () => {
    const { paineis, divisorias } = dispoe(arvore, { "v1-2": 0.25 });
    expect(paineis.get(1)).toEqual({ x: { f: 0, px: 0 }, y: { f: 0, px: 0 }, w: { f: 0.25, px: -meia }, h: { f: 1, px: 0 } });
    const direito = { x: { f: 0.25, px: meia }, y: { f: 0, px: 0 }, w: { f: 0.75, px: -meia }, h: { f: 1, px: 0 } };
    expect(paineis.get(2)).toEqual({ ...direito, h: { f: 0.5, px: -meia } });
    expect(paineis.get(3)).toEqual({ ...direito, y: { f: 0.5, px: meia }, h: { f: 0.5, px: -meia } });
    expect(divisorias.map((d) => [d.chave, d.vertical])).toEqual([["v1-2", true], ["h2-3", false]]);
    expect(divisorias[0].quadro).toEqual({ x: { f: 0.25, px: -meia }, y: { f: 0, px: 0 }, w: { f: 0, px: DIVISORIA }, h: { f: 1, px: 0 } });
    expect(divisorias[1].dentro).toEqual(direito);
    expect(divisorias[1].quadro.y).toEqual({ f: 0.5, px: -meia });
  });

  test("os lados somam a divisão inteira, a divisória no meio", () => {
    const { paineis } = dispoe(arvore, {});
    const [a, b] = [paineis.get(1)!, paineis.get(2)!];
    expect(a.w.f + b.w.f).toBe(1);
    expect(a.w.px + DIVISORIA + b.w.px).toBe(0);
    expect(b.x).toEqual({ f: 0.5, px: meia });
  });
});

describe("no celular, o painel da divisão sob os flutuantes", () => {
  const quadro: [number, number, number, number] = [1500, 1500, 7000, 7000];
  const abas = [
    aba(1),
    aba(2, 1, { direcao: "direita" }),
    aba(3, 1, { direcao: "abaixo", flutua: { modo: "mostrado", quadro } }),
    aba(4, 1, { direcao: "abaixo", flutua: { modo: "guardado", quadro } }),
  ];

  test("o da divisão com o teclado fica embaixo", () => {
    expect(baseNoCelular(abaDesenhada(abas, 2)!, 2, 1)).toBe(2);
  });

  test("com o teclado num flutuante ou num guardado, o da divisão em que ele esteve por último", () => {
    expect(baseNoCelular(abaDesenhada(abas, 3)!, 3, 2)).toBe(2);
    expect(baseNoCelular(abaDesenhada(abas, 4)!, 4, 2)).toBe(2);
  });

  test("sem um da divisão antes (ou um que saiu dela), o primeiro da divisão", () => {
    expect(baseNoCelular(abaDesenhada(abas, 3)!, 3, null)).toBe(1);
    expect(baseNoCelular(abaDesenhada(abas, 3)!, 3, 4)).toBe(1);
    expect(baseNoCelular(abaDesenhada(abas, 3)!, 3, 99)).toBe(1);
  });
});
