import { expect, test } from "vitest";
import { CopyMode } from "@keep/ui/copyMode";
import { cellAt, edgeOf, edgeZone, inSight, rowsAtDepth } from "@keep/ui/copyModeView";

// A screen 400 × 200 px from (10, 20), showing 80 × 20 cells from row 100 of 150: each cell 5 × 10 px.
const caixa = { left: 10, top: 20, width: 400, height: 200 };
const sob = (x: number, y: number) => cellAt(x, y, caixa, 80, 20, 100, 150);

test("o dedo põe o cursor do modo de cópia na célula sob ele, contada da linha do topo da tela", () => {
  expect(sob(10, 20)).toEqual({ row: 100, col: 0 });
  expect(sob(16, 31)).toEqual({ row: 101, col: 1 });
  expect(sob(409, 219)).toEqual({ row: 119, col: 79 });
});

test("fora da tela, a célula da tela mais perto; nunca além das linhas que há", () => {
  expect(sob(-50, -50)).toEqual({ row: 100, col: 0 });
  expect(sob(999, 999)).toEqual({ row: 119, col: 79 });
  // The screen's foot past the history's last row: the last row there is.
  expect(cellAt(10, 219, caixa, 80, 20, 140, 150)).toEqual({ row: 149, col: 0 });
  expect(cellAt(0, 0, { left: 0, top: 0, width: 0, height: 0 }, 80, 20, 3, 10)).toEqual({ row: 3, col: 0 });
});

test("o dedo que escolhe texto rola a tela na borda do que está à vista: uma linha do topo ou do pé (um dedo, 24 px), ou além deles", () => {
  // 20 rows of 10 px from y = 20: the zone is 24 px, a fingertip, more than a row. Held in the middle.
  expect(edgeZone(10)).toBe(24);
  expect(edgeZone(30)).toBe(30);
  expect(edgeOf(43, caixa, 10, 120)).toBe(-1);
  expect(edgeOf(-30, caixa, 10, 120)).toBe(-1);
  expect(edgeOf(44, caixa, 10, 120)).toBe(0);
  expect(edgeOf(120, caixa, 10, 120)).toBe(0);
  expect(edgeOf(196, caixa, 10, 120)).toBe(0);
  expect(edgeOf(197, caixa, 10, 120)).toBe(1);
  expect(edgeOf(900, caixa, 10, 120)).toBe(1);
  // A computer's grid on a phone: only its part in sight counts, rows 5 to 14 here (y 70 to 170).
  const vista = { top: 70, height: 100 };
  expect(edgeOf(80, vista, 10, 120)).toBe(-1);
  expect(edgeOf(160, vista, 10, 120)).toBe(1);
  expect(edgeOf(120, vista, 10, 100)).toBe(0);
});

test("o dedo segurado na primeira ou na última linha escolhe ao longo dela sem a tela rolar", () => {
  // Held on the top half of the first row, and moved along it: no roll, until it goes half a row up.
  expect(edgeOf(22, caixa, 10, 22)).toBe(0);
  expect(edgeOf(20, caixa, 10, 22)).toBe(0);
  expect(edgeOf(16, caixa, 10, 22)).toBe(-1);
  // Likewise on the foot of the last.
  expect(edgeOf(218, caixa, 10, 218)).toBe(0);
  expect(edgeOf(223, caixa, 10, 218)).toBe(0);
  expect(edgeOf(224, caixa, 10, 218)).toBe(1);
});

test("a tela rola mais depressa quanto mais o dedo entra na borda ou passa dela (pedido de 11/12/2026)", () => {
  // A 24 px zone: a row a tick as the finger comes in, two halfway to the edge, three on it, up to six past it.
  expect([0, 11, 12, 23, 24, 36, 48, 60, 500].map((d) => rowsAtDepth(d, 24))).toEqual([1, 1, 2, 2, 3, 4, 5, 6, 6]);
  expect(rowsAtDepth(-5, 24)).toBe(1);
});

// Rows as the terminal has them: a character per cell, `wrapped` when the row runs on into the next.
const linhas = (...rs: (string | [string, true])[]) =>
  rs.map((r) => (typeof r === "string" ? { cells: [...r] } : { cells: [...r[0]], wrapped: true }));
const modo = (...rs: (string | [string, true])[]) => new CopyMode(linhas(...rs), 20, 5, { row: 0, col: 0 }, 0);
const palavra = (m: CopyMode, row: number, col: number) => {
  const { start, end } = m.wordAt({ row, col });
  return `${start.row}:${start.col}-${end.row}:${end.col}`;
};

test("o dedo segurado escolhe a palavra sob ele, um caminho ou um endereço inteiros", () => {
  const m = modo("ls src/a.ts -la", "veja https://x.io/a");
  expect(palavra(m, 0, 5)).toBe("0:3-0:10");
  expect(palavra(m, 0, 0)).toBe("0:0-0:1");
  expect(palavra(m, 1, 12)).toBe("1:5-1:18");
});

test("a palavra para nos espaços, parênteses, aspas e vírgulas, e deixa o ponto que fecha a frase", () => {
  const m = modo('f("um", (dois)) fim.', "isso: sim!");
  expect(palavra(m, 0, 4)).toBe("0:3-0:4");
  expect(palavra(m, 0, 10)).toBe("0:9-0:12");
  expect(palavra(m, 0, 17)).toBe("0:16-0:18");
  expect(palavra(m, 1, 2)).toBe("1:0-1:3");
  expect(palavra(m, 1, 7)).toBe("1:6-1:8");
});

test("a palavra segue na linha que o terminal quebrou, não na linha seguinte de verdade", () => {
  const m = modo(["abc de", true], "fgh ij", "kl");
  expect(palavra(m, 0, 4)).toBe("0:4-1:2");
  expect(palavra(m, 1, 0)).toBe("0:4-1:2");
  expect(palavra(m, 1, 5)).toBe("1:4-1:5");
});

test("num espaço, só ele; além do fim da linha, a última palavra dela; numa linha vazia, a primeira célula", () => {
  const m = modo("um  dois", "", "três");
  expect(palavra(m, 0, 2)).toBe("0:2-0:2");
  expect(palavra(m, 0, 15)).toBe("0:4-0:7");
  expect(palavra(m, 1, 9)).toBe("1:0-1:0");
});

test("Selecionar tudo escolhe do começo do histórico ao último texto, sem mudar a tela", () => {
  const m = modo("primeira", "", "última linha", "", "");
  m.selectAll();
  expect(m.selection).toBe("chars");
  expect(m.anchor).toEqual({ row: 0, col: 0 });
  expect(m.cursor).toEqual({ row: 2, col: 11 });
  expect(m.top).toBe(0);
  expect(m.selectedText()).toBe("primeira\n\núltima linha");
});

test("a barra do texto escolhido conta só a parte da tela à vista, na grade do Mac rolada para o lado e para baixo", () => {
  // The computer's grid 1000 × 800 px, rolled 300 px right and 500 px down in a box 400 × 600 px at (0, 100).
  const tela = { left: -300, top: -400, width: 1000, height: 800 };
  expect(inSight(tela, { left: 0, top: 100, width: 400, height: 600 })).toEqual({ top: 500, bottom: 800, left: 300, right: 700 });
  // Cut by nothing narrower than itself: all of it.
  expect(inSight({ left: 4, top: 50, width: 392, height: 500 }, { left: 0, top: 0, width: 400, height: 900 })).toEqual({ top: 0, bottom: 500, left: 0, right: 392 });
});
