import { describe, expect, test } from "vitest";
import type { Aba } from "./api";
import { abaDoAviso } from "./estado";
import {
  acoesDaAba,
  acoesDoWorkspace,
  alvosParaJuntar,
  antesDe,
  antesDoPasso,
  emArvore,
  movida,
  naOrdem,
  nomeRecusado,
  ordemLida,
  pastaDaNova,
  raiz,
  umDeCadaVez,
} from "./operacoes";

const aba = (id: number, painel_de: number | null = null, mais: Partial<Aba> = {}): Aba => ({
  ...abaDoAviso(id, `aba ${id}`),
  painel_de,
  ...mais,
});

describe("nomes", () => {
  test("o Keep de lá não aceita controle nem mais de 200 caracteres, sem contar o espaço em volta", () => {
    expect(nomeRecusado("testes")).toBeNull();
    expect(nomeRecusado("")).toBeNull();
    expect(nomeRecusado("a\nb")).toContain("quebra de linha");
    expect(nomeRecusado("a\u0085b")).toContain("controle");
    expect(nomeRecusado("ç".repeat(200))).toBeNull();
    expect(nomeRecusado(`  ${"x".repeat(200)}  `)).toBeNull();
    expect(nomeRecusado("x".repeat(201))).toContain("200");
  });
});

describe("a árvore das abas", () => {
  // 1 ─┬ 2 ── 4
  //    └ 3        5        6 (painel de uma aba que não está na lista)
  const abas = [aba(1), aba(2, 1), aba(5), aba(3, 1), aba(4, 2), aba(6, 9)];

  test("cada aba e, embaixo dela, os painéis, cada um sob o de onde saiu", () => {
    expect(emArvore(abas).map(({ aba, nivel }) => [aba.id, nivel])).toEqual([
      [1, 0], [2, 1], [4, 2], [3, 1], [5, 0], [6, 0],
    ]);
  });

  test("a ordem do celular vale para as abas, e as que ela não conhece vêm depois", () => {
    expect(emArvore(abas, [5, 6]).map(({ aba }) => aba.id)).toEqual([5, 6, 1, 2, 4, 3]);
  });

  test("a raiz de um painel é a aba dele", () => {
    expect(raiz(abas, 4)).toBe(1);
    expect(raiz(abas, 5)).toBe(5);
    expect(raiz(abas, 6)).toBe(6);
  });

  test("um painel junta-se a qualquer um, menos a si e aos que saíram dele", () => {
    expect(alvosParaJuntar(abas[1], abas).map((a) => a.id)).toEqual([1, 5, 3, 6]);
    expect(alvosParaJuntar(abas[0], [aba(1), aba(2, 1)])).toEqual([]);
  });
});

describe("as ações", () => {
  test("uma aba sozinha não flutua: o keepd não deixa a divisão sem painel", () => {
    const sozinha = aba(1);
    expect(acoesDaAba(sozinha, [sozinha], [1])).toEqual(["renomear", "dividir-direita", "dividir-abaixo", "mover", "fechar"]);
  });

  test("com outro painel na divisão, flutua; um painel também sai para uma aba só dele", () => {
    const abas = [aba(1), aba(2, 1), aba(3)];
    expect(acoesDaAba(abas[1], abas, [1, 3])).toEqual([
      "renomear", "dividir-direita", "dividir-abaixo", "flutuar", "soltar", "juntar", "mover", "fechar",
    ]);
    expect(acoesDaAba(abas[0], abas, [1, 3])).toContain("flutuar");
  });

  test("o flutuante se guarda, se mostra e volta à divisão; o último na divisão não flutua", () => {
    const quadro: [number, number, number, number] = [1500, 1200, 7000, 7200];
    const mostrado = aba(2, 1, { flutua: { modo: "mostrado", quadro } });
    const guardado = aba(2, 1, { flutua: { modo: "guardado", quadro } });
    expect(acoesDaAba(mostrado, [aba(1), mostrado], [1])).toEqual(expect.arrayContaining(["guardar", "voltar-a-divisao"]));
    expect(acoesDaAba(guardado, [aba(1), guardado], [1])).toEqual(expect.arrayContaining(["mostrar", "voltar-a-divisao"]));
    expect(acoesDaAba(aba(1), [aba(1), mostrado], [1])).not.toContain("flutuar");
  });

  test("subir e descer só onde há para onde ir", () => {
    const abas = [aba(1), aba(2), aba(3)];
    expect(acoesDaAba(abas[0], abas, [1, 2, 3])).not.toContain("subir");
    expect(acoesDaAba(abas[1], abas, [1, 2, 3])).toEqual(expect.arrayContaining(["subir", "descer"]));
    expect(acoesDaAba(abas[2], abas, [1, 2, 3])).not.toContain("descer");
  });

  test("onde roda um Claude ou um Codex, os arquivos da conversa vêm primeiro", () => {
    const comIa = aba(1, null, { ia: "trabalhando" });
    expect(acoesDaAba(comIa, [comIa], [1])[0]).toBe("arquivos");
    expect(acoesDaAba(aba(2), [aba(2)], [2])).not.toContain("arquivos");
  });

  test("uma aba que acabou só se fecha", () => {
    expect(acoesDaAba(aba(1, null, { acabou: true }), [aba(1, null, { acabou: true })], [1])).toEqual(["fechar"]);
  });

  test("o workspace: aba nova, nome, ordem e fechar", () => {
    expect(acoesDoWorkspace(0, 1)).toEqual(["nova-aba", "renomear", "fechar"]);
    expect(acoesDoWorkspace(1, 3)).toEqual(["nova-aba", "renomear", "subir", "descer", "fechar"]);
    // Where the computer keeps no order of them (no Mac app there), none to change.
    expect(acoesDoWorkspace(-1, 3)).toEqual(["nova-aba", "renomear", "fechar"]);
  });
});

describe("a ordem dos workspaces, a do computador", () => {
  test("o workspace vai logo antes do outro, ou para o fim, como o keep workspace mover o põe", () => {
    expect(antesDe(["a", "b", "c", "d"], "d", "b")).toEqual(["a", "d", "b", "c"]);
    expect(antesDe(["a", "b", "c", "d"], "a", "d")).toEqual(["b", "c", "a", "d"]);
    expect(antesDe(["a", "b", "c", "d"], "b", null)).toEqual(["a", "c", "d", "b"]);
    // One the list does not have (it closed meanwhile): the end, as there.
    expect(antesDe(["a", "b", "c"], "a", "z")).toEqual(["b", "c", "a"]);
  });

  test("subir e descer dizem quem fica logo depois", () => {
    const nomes = ["a", "b", "c"];
    expect(antesDoPasso(nomes, "b", -1)).toBe("a");
    expect(antesDoPasso(nomes, "a", 1)).toBe("c");
    expect(antesDoPasso(nomes, "b", 1)).toBeNull();
    expect(antesDoPasso(nomes, "a", -1)).toBeUndefined();
    expect(antesDoPasso(nomes, "c", 1)).toBeUndefined();
    for (const [nome, passo] of [["b", -1], ["a", 1], ["b", 1]] as const) {
      const antes = antesDoPasso(nomes, nome, passo);
      const em = nomes.indexOf(nome);
      expect(antesDe(nomes, nome, antes ?? null).indexOf(nome)).toBe(em + passo);
    }
  });
});

describe("a ordem guardada no celular", () => {
  test("a ordem dada vem primeiro, o resto na ordem do computador", () => {
    expect(naOrdem(["a", "b", "c", "d"], (x) => x, ["c", "x", "a"])).toEqual(["c", "a", "b", "d"]);
  });

  test("subir e descer trocam com o vizinho; nas pontas, nada muda", () => {
    expect(movida(["a", "b", "c"], "b", -1)).toEqual(["b", "a", "c"]);
    expect(movida(["a", "b", "c"], "b", 1)).toEqual(["a", "c", "b"]);
    expect(movida(["a", "b", "c"], "a", -1)).toEqual(["a", "b", "c"]);
    expect(movida(["a", "b", "c"], "z", 1)).toEqual(["a", "b", "c"]);
  });

  test("os números das abas valem só para o keepd que os deu", () => {
    // The workspaces an earlier version kept are not read: their order is the computer's.
    const guardada = JSON.stringify({ workspaces: ["b", "a", 3], inicio: 10, abas: { a: [2, 1, "x"] } });
    expect(ordemLida(guardada, 10)).toEqual({ inicio: 10, abas: { a: [2, 1] } });
    expect(ordemLida(guardada, 11)).toEqual({ inicio: 11, abas: {} });
    expect(ordemLida("{lixo", 5)).toEqual({ inicio: 5, abas: {} });
    expect(ordemLida(null, 5)).toEqual({ inicio: 5, abas: {} });
  });
});

test("a aba nova começa na pasta da aba na tela, senão na da primeira que diz uma", () => {
  const abas = [aba(1, null, { pasta: "/p/um" }), aba(2, null, { pasta: "/p/dois" }), aba(3, null, { pasta: "" })];
  expect(pastaDaNova(abas, 2)).toBe("/p/dois");
  expect(pastaDaNova(abas, 3)).toBe("/p/um");
  expect(pastaDaNova(abas, null)).toBe("/p/um");
  expect(pastaDaNova([aba(4)], null)).toBeUndefined();
});

test("o segundo toque, antes de o computador responder ao primeiro, não manda outro pedido", async () => {
  let pedidos = 0;
  let responde = () => {};
  const reabre = umDeCadaVez(() => {
    pedidos++;
    return new Promise<void>((ok) => (responde = ok));
  });
  const primeiro = reabre();
  void reabre();
  expect(pedidos).toBe(1);
  responde();
  await primeiro;
  void reabre();
  expect(pedidos).toBe(2);
});
