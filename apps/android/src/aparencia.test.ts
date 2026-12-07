import { expect, test } from "vitest";
import { coresDoTema, filtraTemas, nomesDosTemas } from "./aparencia";

test("a busca acha o tema por todas as palavras, sem caixa nem acento", () => {
  const nomes = ["Catppuccin Mocha", "Catppuccin Latte", "Dracula", "Solarized Dark"];
  expect(filtraTemas(nomes, "catppuccin LAT")).toEqual(["Catppuccin Latte"]);
  expect(filtraTemas(nomes, "  ")).toEqual(nomes);
  expect(filtraTemas(["Tomorrow Night"], "tomórrow")).toEqual(["Tomorrow Night"]);
});

test("o catálogo é o do computador, e um tema vira as cores do xterm com as 16 da paleta", async () => {
  const nomes = await nomesDosTemas();
  expect(nomes.length).toBeGreaterThan(300);
  expect(nomes).toContain("Dracula");
  const cores = await coresDoTema("Dracula");
  expect(cores?.background).toMatch(/^#[0-9a-f]{6}$/);
  expect(cores?.brightWhite).toMatch(/^#[0-9a-f]{6}$/);
  expect(await coresDoTema("Tema que não existe")).toBeUndefined();
});
