import { expect, test } from "vitest";
import { sidebarMode } from "@keep/ui/layout";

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
