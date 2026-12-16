import { describe, expect, it, vi } from "vitest";
import { aEnviar, comCaminho, linhaALinha, nomeNoComputador } from "./composicao";

describe("caixa de composição", () => {
  it("dá ao arquivo no computador a hora do envio antes do nome", () => {
    expect(nomeNoComputador("foto.jpg", new Date(2026, 11, 5, 22, 15, 3))).toBe("20261205-221503-foto.jpg");
    expect(nomeNoComputador("a b.pdf", new Date(2027, 0, 9, 7, 4, 59))).toBe("20270109-070459-a b.pdf");
  });

  it("põe o caminho onde está o cursor, separado das palavras por um espaço", () => {
    expect(comCaminho("", 0, 0, "/h/a.png")).toEqual({ texto: "/h/a.png ", cursor: 9 });
    expect(comCaminho("veja", 4, 4, "/h/a.png")).toEqual({ texto: "veja /h/a.png ", cursor: 14 });
    expect(comCaminho("veja  e diga", 5, 5, "/p")).toEqual({ texto: "veja /p e diga", cursor: 7 });
    expect(comCaminho("veja\n", 5, 5, "/p")).toEqual({ texto: "veja\n/p ", cursor: 8 });
    expect(comCaminho("compare comX", 8, 8, "/p")).toEqual({ texto: "compare /p comX", cursor: 11 });
  });

  it("troca pelo caminho o que estava escolhido", () => {
    expect(comCaminho("veja ISTO agora", 5, 9, "/p")).toEqual({ texto: "veja /p agora", cursor: 7 });
  });

  it("manda o texto sem o branco do fim", () => {
    expect(aEnviar("linha 1\nlinha 2\n\n  ")).toBe("linha 1\nlinha 2");
    expect(aEnviar("  recuo fica")).toBe("  recuo fica");
    expect(aEnviar(" \n ")).toBe("");
  });
});

describe("envio linha a linha", () => {
  it("só avisa quando o programa da aba não recebe colagem e o texto tem mais de uma linha", () => {
    expect(linhaALinha("echo um\necho dois", false)).toBe(true);
    expect(linhaALinha("echo um\necho dois", true)).toBe(false);
    expect(linhaALinha("uma linha só", false)).toBe(false);
  });
});

describe("o rascunho guardado no aparelho", () => {
  it("volta com o app aberto de novo, por aba, e some quando a mensagem vai", async () => {
    const guardado = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (c: string) => guardado.get(c) ?? null,
      setItem: (c: string, v: string) => void guardado.set(c, v),
      removeItem: (c: string) => void guardado.delete(c),
    });
    const abre = async () => {
      vi.resetModules();
      return import("./composicao");
    };
    let app = await abre();
    app.muda("pc\nw\n1", (r) => ({ ...r, texto: "pela metade" }));
    app.muda("pc\nw\n2", (r) => ({ ...r, texto: "outra aba" }));
    app = await abre();
    expect(app.rascunho("pc\nw\n1").texto).toBe("pela metade");
    app.muda("pc\nw\n1", (r) => ({ ...r, texto: "" }));
    app = await abre();
    expect([app.rascunho("pc\nw\n1").texto, app.rascunho("pc\nw\n2").texto]).toEqual(["", "outra aba"]);
    vi.unstubAllGlobals();
  });

  it("o que está na caixa da IA aparece no texto da aba, e some daqui quando sai de lá; o que a pessoa escreve aqui fica", async () => {
    const guardado = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (c: string) => guardado.get(c) ?? null,
      setItem: (c: string, v: string) => void guardado.set(c, v),
      removeItem: (c: string) => void guardado.delete(c),
    });
    vi.resetModules();
    const app = await import("./composicao");
    const aba = "pc\nw\n1";
    const escreve = (texto: string) => app.muda(aba, (r) => ({ ...r, texto }));
    app.espelha(aba, "recado preso");
    expect(app.rascunho(aba).texto).toBe("recado preso");
    // Only the AI's: not kept on the phone, where it would come back after it went.
    expect(guardado.size).toBe(0);
    // The end of the same text, in a tab made lower by the keyboard, does not take its place; the whole takes the end's.
    app.espelha(aba, "…preso");
    expect(app.rascunho(aba).texto).toBe("recado preso");
    app.espelha(aba, "");
    expect(app.rascunho(aba).texto).toBe("");
    app.espelha(aba, "…preso");
    app.espelha(aba, "recado preso");
    expect(app.rascunho(aba).texto).toBe("recado preso");
    // Gone on with here: it stays, known to come from there while that box has it, and the phone's own after.
    escreve("recado preso, com mais");
    app.espelha(aba, "recado preso");
    expect(app.rascunho(aba)).toMatchObject({ texto: "recado preso, com mais", daIa: "recado preso" });
    app.espelha(aba, "");
    expect(app.rascunho(aba)).toMatchObject({ texto: "recado preso, com mais", daIa: undefined });
    app.espelha(aba, "outro");
    expect(app.rascunho(aba).texto).toBe("recado preso, com mais");
    expect(guardado.size).toBe(1);
    // Erased here, it is not brought again until it is gone from there.
    escreve("");
    app.espelha(aba, "outro");
    escreve("");
    app.espelha(aba, "outro");
    expect(app.rascunho(aba).texto).toBe("");
    vi.unstubAllGlobals();
  });
});
