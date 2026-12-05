import { describe, expect, it } from "vitest";
import { decodifica } from "./api";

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
  });

  it("ignora o que não entende", () => {
    expect(decodifica([])).toBeNull();
    expect(decodifica([9, 1])).toBeNull();
    expect(decodifica([1, 0, 0])).toBeNull();
  });
});
