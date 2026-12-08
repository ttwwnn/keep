import { expect, test } from "vitest";
import { cellAt, edgeOf } from "@keep/ui/copyModeView";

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

test("o dedo que escolhe texto rola a tela na borda: meia linha do topo ou do pé, ou além deles", () => {
  // 20 rows of 10 px from y = 20: half a row is 5 px. Held in the middle.
  expect(edgeOf(24, caixa, 20, 120)).toBe(-1);
  expect(edgeOf(-30, caixa, 20, 120)).toBe(-1);
  expect(edgeOf(25, caixa, 20, 120)).toBe(0);
  expect(edgeOf(120, caixa, 20, 120)).toBe(0);
  expect(edgeOf(215, caixa, 20, 120)).toBe(0);
  expect(edgeOf(216, caixa, 20, 120)).toBe(1);
  expect(edgeOf(900, caixa, 20, 120)).toBe(1);
});

test("o dedo segurado na primeira ou na última linha escolhe ao longo dela sem a tela rolar", () => {
  // Held on the top half of the first row, and moved along it: no roll, until it goes half a row up.
  expect(edgeOf(22, caixa, 20, 22)).toBe(0);
  expect(edgeOf(20, caixa, 20, 22)).toBe(0);
  expect(edgeOf(16, caixa, 20, 22)).toBe(-1);
  // Likewise on the foot of the last.
  expect(edgeOf(218, caixa, 20, 218)).toBe(0);
  expect(edgeOf(223, caixa, 20, 218)).toBe(0);
  expect(edgeOf(224, caixa, 20, 218)).toBe(1);
});
