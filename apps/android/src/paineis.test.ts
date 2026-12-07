import { describe, expect, test } from "vitest";
import type { Aba } from "./api";
import { abaDesenhada } from "./paineis";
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
