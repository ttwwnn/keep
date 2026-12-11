import { expect, test, vi } from "vitest";
import {
  FONTES_DAS_ABAS,
  coresDoTema,
  filtraTemas,
  fonteAtual,
  fonteDaAba,
  guardaFonteDaAba,
  mudaFonte,
  nomesDosTemas,
} from "./aparencia";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

test("cada aba guarda a fonte da pinça, e a Aparência muda a de todas", () => {
  const itens = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => itens.get(k) ?? null,
    setItem: (k: string, v: string) => itens.set(k, v),
    removeItem: (k: string) => itens.delete(k),
  });
  vi.stubGlobal("window", new EventTarget());
  const [syn, keep] = ["mac\nSyn\n1", "mac\nKeep\n2"];
  guardaFonteDaAba(syn, 20);
  expect([fonteDaAba(syn), fonteDaAba(keep)]).toEqual([20, undefined]);
  guardaFonteDaAba(keep, 18);
  guardaFonteDaAba(syn, 8);
  expect([fonteDaAba(syn), fonteDaAba(keep)]).toEqual([8, 18]);
  // The 0.3.270 keys, one per size, are not read.
  itens.set(FONTES_DAS_ABAS, JSON.stringify({ [`${syn}\ngrade`]: 20 }));
  expect(fonteDaAba(syn)).toBeUndefined();
  itens.set(FONTES_DAS_ABAS, "estragado");
  expect(fonteDaAba(keep)).toBeUndefined();
  guardaFonteDaAba(keep, 18);
  mudaFonte(1);
  expect([fonteDaAba(keep), fonteAtual()]).toEqual([undefined, 14]);
  vi.unstubAllGlobals();
});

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
