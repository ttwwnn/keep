import { expect, test } from "vitest";
import { cellAt } from "@keep/ui/copyModeView";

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
