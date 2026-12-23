import { expect, test } from "vitest";
import { grafiasComEspacos } from "./caminhos";

const onde = { flavor: "posix" as const, cwd: "/Users/ana/keep", home: "/Users/ana" };
const VIDEO = "/Users/ana/.cache/keep/entregas/Syn Nutrição - Vídeo.mp4";

/** Whether a tap on each word of the lines finds `arquivo`; false for a word where it does not. */
const toques = (linhas: string[], arquivo: string) =>
  linhas.flatMap((l, i) => [...l.matchAll(/\S+/g)].map((m) => grafiasComEspacos(linhas, i, m.index, onde).includes(arquivo)));

test("o arquivo com espaços no nome, quebrado na largura do celular, é achado pelo toque em qualquer parte dele", () => {
  expect(toques(["  /Users/ana/.cache/keep/entregas/Syn", "  Nutrição - Vídeo.mp4"], VIDEO)).toEqual([true, true, true, true]);
  // Broken in the middle of a word too, at a folder, and with the sentence going on.
  expect(toques(["/Users/ana/.cache/keep/", "entregas/Syn Nutrição -", "Vídeo.mp4."], VIDEO)).toEqual([true, true, true, true, true]);
  expect(toques(["~/.cache/keep/entregas/Syn Nutri", "ção - Vídeo.mp4"], VIDEO)).toEqual([true, true, true, true, true]);
  expect(grafiasComEspacos(["em docs/Plano final.pdf, veja"], 0, 14, onde)).toContain("/Users/ana/keep/docs/Plano final.pdf");
});

test("o toque em prosa, ou no caminho seguinte de uma lista, não vira esse arquivo", () => {
  expect(grafiasComEspacos(["o resumo e/ou a lista ficam para depois"], 0, 20, onde)).toEqual([]);
  expect(grafiasComEspacos(["veja https://a.com/x agora no relatorio.pdf"], 0, 34, onde)).toEqual([]);
  const lista = ["- /tmp/um dois.pdf", "- /tmp/tres quatro.pdf"];
  expect(grafiasComEspacos(lista, 1, 4, onde).every((c) => c.startsWith("/tmp/tres"))).toBe(true);
  expect(grafiasComEspacos(lista, 0, 4, onde)).toContain("/tmp/um dois.pdf");
});
