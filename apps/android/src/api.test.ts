import { describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import nucleo from "../src-tauri/nucleo/src/lib.rs?raw";
import { decodifica, protege, SENHA_PERDIDA, senhaPerdida, SENHA_RECUSADA, senhaRecusada, SO_SENHA, soSenha } from "./api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined), Channel: class {} }));

describe("decodifica", () => {
  it("lê cada tipo de mensagem de uma aba, em qualquer forma que o canal entregue", () => {
    const anexada = [1, 0, 0, 1, 2];
    expect(decodifica(anexada)).toEqual({ tipo: "anexada", aba: 258 });
    expect(decodifica(new Uint8Array(anexada).buffer)).toEqual({ tipo: "anexada", aba: 258 });
    expect(decodifica(new Uint8Array([2, 65, 66]))).toEqual({ tipo: "tela", dados: new Uint8Array([65, 66]) });
    expect(decodifica([3, 10])).toEqual({ tipo: "saida", dados: new Uint8Array([10]) });
    const motivo = Array.from(new TextEncoder().encode("a conexão caiu"));
    expect(decodifica([4, ...motivo])).toEqual({ tipo: "caiu", motivo: "a conexão caiu" });
    expect(decodifica([5])).toEqual({ tipo: "acabou" });
    expect(decodifica([6, ...motivo])).toEqual({ tipo: "erro", motivo: "a conexão caiu" });
    expect(decodifica([7, 0, 160, 0, 48])).toEqual({ tipo: "grade", cols: 160, rows: 48 });
    expect(decodifica([7, 0, 0, 0, 0])).toEqual({ tipo: "grade", cols: 0, rows: 0 });
  });

  it("ignora o que não entende", () => {
    expect(decodifica([])).toBeNull();
    expect(decodifica([9, 1])).toBeNull();
    expect(decodifica([1, 0, 0])).toBeNull();
    expect(decodifica([7, 0, 160])).toBeNull();
  });
});

describe("protege", () => {
  it("a tela fica fora das capturas enquanto alguma parte a pede, e só sai quando a última larga", async () => {
    const pedidos = vi.mocked(invoke);
    pedidos.mockClear();
    const codigo = {};
    const folha = {};
    await protege(codigo, true);
    await protege(folha, true);
    await protege(codigo, false);
    expect(pedidos.mock.calls).toEqual([["protege", { sim: true }]]);
    await protege(folha, false);
    expect(pedidos.mock.calls).toEqual([["protege", { sim: true }], ["protege", { sim: false }]]);
  });
});

describe("os erros da senha", () => {
  it("são conhecidos pelas palavras que o núcleo diz", () => {
    expect(nucleo).toContain(SO_SENHA);
    expect(nucleo).toContain(SENHA_RECUSADA);
    expect(nucleo).toContain(SENHA_PERDIDA);
    expect(senhaPerdida("este aparelho não abriu a senha guardada deste computador: digite-a de novo")).toBe(true);
    expect(senhaPerdida("o computador recusou a senha")).toBe(false);
    expect(soSenha("este computador só aceita senha: entre com a senha dele")).toBe(true);
    expect(senhaRecusada("o computador recusou a senha")).toBe(true);
    expect(soSenha("o computador não aceitou a chave deste aparelho; pareie de novo")).toBe(false);
    expect(senhaRecusada("o computador não aceitou a chave deste aparelho; pareie de novo")).toBe(false);
  });
});
