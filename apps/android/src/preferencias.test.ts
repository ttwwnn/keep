import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { carrega, guarda } from "./preferencias";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

/** The WebView's localStorage, as a page sees it. */
class Armazem {
  private itens = new Map<string, string>();
  get length() {
    return this.itens.size;
  }
  key(i: number) {
    return [...this.itens.keys()][i] ?? null;
  }
  getItem(k: string) {
    return this.itens.get(k) ?? null;
  }
  setItem(k: string, v: string) {
    this.itens.set(k, String(v));
  }
  removeItem(k: string) {
    this.itens.delete(k);
  }
  tudo() {
    return Object.fromEntries(this.itens);
  }
}

let armazem: Armazem;
const pedidos = vi.mocked(invoke);

beforeEach(() => {
  armazem = new Armazem();
  vi.stubGlobal("localStorage", armazem);
  pedidos.mockReset();
  pedidos.mockImplementation(async () => undefined);
});

describe("guarda", () => {
  it("muda o localStorage na hora e manda a mudança ao núcleo, que a grava no disco", () => {
    guarda("keep.fonte", "17");
    guarda("keep.tema", null);
    expect(armazem.tudo()).toEqual({ "keep.fonte": "17" });
    expect(pedidos.mock.calls).toEqual([
      ["prefere", { mudancas: [["keep.fonte", "17"]] }],
      ["prefere", { mudancas: [["keep.tema", null]] }],
    ]);
  });
});

describe("carrega", () => {
  it("o arquivo tem a última mudança: o que o localStorage não gravou a tempo volta, e o que saiu não fica", async () => {
    // localStorage as Chromium left it: the batch with the last second's changes never reached the disk.
    armazem.setItem("keep.teclas", "Esc Tab");
    armazem.setItem("keep.tema", "Dracula");
    armazem.setItem("outra.coisa", "fica");
    pedidos.mockImplementation(async (comando) =>
      comando === "preferencias" ? { "keep.teclas": "Esc git F10", "keep.fonte": "20" } : undefined,
    );
    await carrega();
    expect(armazem.tudo()).toEqual({ "keep.teclas": "Esc git F10", "keep.fonte": "20", "outra.coisa": "fica" });
    expect(pedidos.mock.calls).toEqual([["preferencias"]]);
  });

  it("sem arquivo ainda (o app de antes dele), o que o localStorage tem vai para o núcleo", async () => {
    armazem.setItem("keep.avisos", "1");
    armazem.setItem("keep.ordem.abc", "{\"workspaces\":[]}");
    armazem.setItem("outra.coisa", "não é nossa");
    pedidos.mockImplementation(async (comando) => (comando === "preferencias" ? null : undefined));
    await carrega();
    expect(pedidos.mock.calls).toEqual([
      ["preferencias"],
      ["prefere", { mudancas: [["keep.avisos", "1"], ["keep.ordem.abc", "{\"workspaces\":[]}"]] }],
    ]);
    expect(armazem.getItem("keep.avisos")).toBe("1");
  });

  it("sem arquivo e sem nada guardado, nada é mandado", async () => {
    pedidos.mockImplementation(async (comando) => (comando === "preferencias" ? null : undefined));
    await carrega();
    expect(pedidos.mock.calls).toEqual([["preferencias"]]);
  });

  it("um núcleo que não responde deixa o localStorage como está", async () => {
    armazem.setItem("keep.fonte", "15");
    pedidos.mockImplementation(async () => {
      throw new Error("sem núcleo");
    });
    await carrega();
    expect(armazem.tudo()).toEqual({ "keep.fonte": "15" });
  });
});

describe("quem grava no localStorage", () => {
  it("só este módulo: uma chave gravada direto não iria ao arquivo, e a abertura seguinte a apagaria", () => {
    const fontes = import.meta.glob<string>(["./**/*.{ts,tsx}", "!./**/*.test.{ts,tsx}", "!./preferencias.ts"], {
      query: "?raw",
      import: "default",
      eager: true,
    });
    expect(Object.keys(fontes)).toContain("./main.tsx");
    const diretas = Object.entries(fontes)
      .filter(([, texto]) => /localStorage\s*\.\s*(setItem|removeItem|clear)\b|localStorage\s*\[/.test(texto))
      .map(([arquivo]) => arquivo);
    expect(diretas).toEqual([]);
  });
});
