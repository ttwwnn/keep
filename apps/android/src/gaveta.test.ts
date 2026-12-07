import { expect, test, vi } from "vitest";
import { sidebarMode } from "@keep/ui/layout";
import { abreSobreposta, esqueceSobreposta, fechaSobreposta, quantasSaem, temSobreposta, voltaPilha } from "./voltar";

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

test("a aba fechada leva junto as telas dela do topo, gaveta incluída, nunca a primeira", () => {
  const dela = (t: string) => t.startsWith("aba A");
  expect(quantasSaem(["inicio", "lista", "aba A"], dela)).toBe(1);
  expect(quantasSaem(["inicio", "lista", "aba A", "aba A gaveta"], dela)).toBe(2);
  // A notification opened another tab over it: the one on top is not of it, and nothing goes.
  expect(quantasSaem(["inicio", "lista", "aba A", "aba B"], dela)).toBe(0);
  expect(quantasSaem(["aba A"], dela)).toBe(0);
});

test("com uma aberta, outra não abre nem põe entrada no histórico: um voltar fecha a que está aberta", () => {
  const entradas: unknown[] = [];
  vi.stubGlobal("history", { pushState: (e: unknown) => entradas.push(e) });
  let fechou = 0;
  expect(abreSobreposta(() => fechou++)).toBe(true);
  expect(abreSobreposta(() => (fechou = -1))).toBe(false);
  expect(entradas).toHaveLength(1);
  expect(fechaSobreposta()).toBe(true);
  expect(fechou).toBe(1);
  expect(temSobreposta()).toBe(false);
  vi.unstubAllGlobals();
});

test("o painel que some esquece só o que ele abriu: o voltar ainda fecha o que o outro painel abriu", () => {
  let voltas = 0;
  vi.stubGlobal("history", { pushState() {}, back: () => voltas++ });
  let fechou = false;
  abreSobreposta(() => (fechou = true));
  esqueceSobreposta(null);
  esqueceSobreposta(() => {});
  expect(voltas).toBe(0);
  expect(fechaSobreposta()).toBe(true);
  expect(fechou).toBe(true);
  vi.unstubAllGlobals();
});

test("o painel que some com a sobreposta aberta leva a entrada dela: o voltar dado por ele não fecha nada nem tira a tela", () => {
  let voltas = 0;
  vi.stubGlobal("history", { pushState() {}, back: () => voltas++ });
  let fechou = false;
  const dele = () => (fechou = true);
  abreSobreposta(dele);
  esqueceSobreposta(dele);
  expect(voltas).toBe(1);
  // The back it gave lands where every back lands: it closed "one", and the screen stays.
  expect(fechaSobreposta()).toBe(true);
  expect(fechou).toBe(false);
  expect(temSobreposta()).toBe(false);
  vi.unstubAllGlobals();
});
