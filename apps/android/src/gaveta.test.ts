import { expect, test } from "vitest";
import { sidebarMode } from "@keep/ui/layout";
import { voltaPilha } from "./voltar";

test("mostra a lista em tela estreita enquanto nenhuma aba estiver aberta", () => {
  expect(sidebarMode(true, false, false)).toBe("navigation");
});

test("dá a área inteira ao terminal e só abre a gaveta quando pedida", () => {
  expect(sidebarMode(true, true, false)).toBe("closed");
  expect(sidebarMode(true, true, true)).toBe("drawer");
});

test("mantém a barra lateral ao lado do terminal em largura de computador", () => {
  expect(sidebarMode(false, true, false)).toBe("docked");
});

test("Voltar da nova aba retorna à lista, sem reabrir a aba anterior", () => {
  const depoisDaTroca = voltaPilha(["lista", "aba A", "gaveta"], "aba B");
  expect(depoisDaTroca).toEqual(["lista", "aba B"]);
  expect(voltaPilha(depoisDaTroca, null)).toEqual(["lista"]);
});

test("trocar de aba com a composição aberta em tela larga preserva a lista no histórico", () => {
  expect(voltaPilha(["lista", "aba A"], "aba B", true)).toEqual(["lista", "aba B"]);
});
