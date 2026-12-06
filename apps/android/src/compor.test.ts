import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", () => ({ escolheArquivo: vi.fn(), enviaArquivo: vi.fn() }));

import { enviaArquivo, escolheArquivo } from "./api";
import { anexa } from "./compor";
import { muda, ouve, rascunho } from "./composicao";

const vez = () => new Promise((ok) => setTimeout(ok, 0));

describe("anexo da caixa de composição", () => {
  beforeEach(() => {
    vi.mocked(escolheArquivo).mockResolvedValue({ caminho: "/cache/anexos/1", nome: "foto.jpg", tamanho: 3 });
  });

  it("põe o caminho no texto de agora, não no do começo do envio, com a caixa fechada no meio", async () => {
    let chega!: (caminho: string) => void;
    vi.mocked(enviaArquivo).mockReturnValue(new Promise((ok) => (chega = ok)));
    muda("pc\nw\n1", () => ({ texto: "veja ", arquivos: [] }));
    const envio = anexa("pc\nw\n1", "pc");
    await vez();
    expect(rascunho("pc\nw\n1").arquivos.map((a) => a.estado)).toEqual(["enviando"]);
    muda("pc\nw\n1", (r) => ({ ...r, texto: "veja esta foto e diga o que acha" }));
    chega("/home/a/.cache/keep/anexos/20261205-221503-foto.jpg");
    await envio;
    expect(rascunho("pc\nw\n1").texto).toBe(
      "veja esta foto e diga o que acha /home/a/.cache/keep/anexos/20261205-221503-foto.jpg ",
    );
    expect(rascunho("pc\nw\n1").arquivos.map((a) => a.estado)).toEqual(["enviado"]);
  });

  it("diz por que o arquivo não foi, e o seletor fechado não é falha", async () => {
    vi.mocked(enviaArquivo).mockRejectedValue("o arquivo tem 120 MB, e o limite é de 100 MB");
    await anexa("pc\nw\n2", "pc");
    expect(rascunho("pc\nw\n2").arquivos).toEqual([
      { id: expect.any(Number), nome: "foto.jpg", estado: "falhou", motivo: "o arquivo tem 120 MB, e o limite é de 100 MB" },
    ]);
    vi.mocked(escolheArquivo).mockRejectedValue("cancelado");
    await anexa("pc\nw\n3", "pc");
    expect(rascunho("pc\nw\n3")).toEqual({ texto: "", arquivos: [] });
  });

  it("guarda por aba e avisa quem a ouve", () => {
    const ouvido = vi.fn();
    const para = ouve("pc\nw\n4", ouvido);
    muda("pc\nw\n4", (r) => ({ ...r, texto: "rascunho" }));
    expect(ouvido).toHaveBeenCalledTimes(1);
    expect(rascunho("pc\nw\n5").texto).toBe("");
    para();
    muda("pc\nw\n4", () => ({ texto: "", arquivos: [] }));
    expect(ouvido).toHaveBeenCalledTimes(1);
    expect(rascunho("pc\nw\n4")).toEqual({ texto: "", arquivos: [] });
  });
});
