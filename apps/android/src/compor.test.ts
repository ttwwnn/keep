import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", () => ({ escolheArquivos: vi.fn(), tiraFoto: vi.fn(), enviaArquivo: vi.fn() }));

import { enviaArquivo, escolheArquivos } from "./api";
import { anexa, doSeletor, quantosRecebidos, recebe, recebeCaminhos } from "./compor";
import { muda, ouve, rascunho, todosOsArquivos } from "./composicao";

const vez = () => new Promise((ok) => setTimeout(ok, 0));

describe("anexo da caixa de composição", () => {
  beforeEach(() => {
    vi.mocked(escolheArquivos).mockResolvedValue([{ caminho: "/cache/anexos/1", nome: "foto.jpg", tamanho: 3 }]);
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
    vi.mocked(escolheArquivos).mockRejectedValue("cancelado");
    await anexa("pc\nw\n3", "pc");
    expect(rascunho("pc\nw\n3")).toEqual({ texto: "", arquivos: [] });
  });

  it("vários de uma vez vão um a um, cada caminho no texto na ordem escolhida", async () => {
    vi.mocked(escolheArquivos).mockResolvedValue([
      { caminho: "/cache/anexos/a", nome: "a.pdf", tamanho: 1 },
      { caminho: "/cache/anexos/b", nome: "b.pdf", tamanho: 1 },
    ]);
    vi.mocked(enviaArquivo).mockImplementation(async (_, caminho) => `/la/${caminho.slice(-1)}`);
    await anexa("pc\nw\n6", "pc");
    expect(rascunho("pc\nw\n6").texto).toBe("/la/a /la/b ");
    expect(rascunho("pc\nw\n6").arquivos.map((a) => [a.nome, a.estado])).toEqual([["a.pdf", "enviado"], ["b.pdf", "enviado"]]);
  });

  it("o que outro app compartilhou espera uma caixa, e anexado sai da espera", async () => {
    vi.mocked(enviaArquivo).mockImplementation(async (_, caminho) => `/la/${caminho.slice(-1)}`);
    recebe([{ caminho: "/cache/anexos/r", nome: "r.png", tamanho: 1 }]);
    expect(quantosRecebidos()).toBe(1);
    const { recebidosParaAnexar } = await import("./compor");
    await anexa("pc\nw\n7", "pc", recebidosParaAnexar);
    expect(rascunho("pc\nw\n7").texto).toBe("/la/r ");
    expect(quantosRecebidos()).toBe(0);
  });

  it("do clipe da barra, o caminho vai para a aba que o recebe, e nada fica em Compor", async () => {
    vi.mocked(enviaArquivo).mockResolvedValue("/la/foto.jpg");
    const digitado: string[] = [];
    const solta = recebeCaminhos("pc\nw\n8", (caminho) => (digitado.push(caminho), true));
    await anexa("pc\nw\n8", "pc", doSeletor, true);
    expect(digitado).toEqual(["/la/foto.jpg"]);
    expect(rascunho("pc\nw\n8")).toEqual({ texto: "", arquivos: [] });
    // Asked for in the box, it goes to the box, the tab on the screen or not.
    await anexa("pc\nw\n8", "pc");
    expect(digitado).toHaveLength(1);
    expect(rascunho("pc\nw\n8").texto).toBe("/la/foto.jpg ");
    solta();
  });

  it("a aba que não o recebe agora (uma pergunta na tela) o deixa em Compor, e diz", async () => {
    vi.mocked(enviaArquivo).mockResolvedValue("/la/foto.jpg");
    const solta = recebeCaminhos("pc\nw\n9", () => false);
    await anexa("pc\nw\n9", "pc", doSeletor, true);
    solta();
    expect(rascunho("pc\nw\n9").texto).toBe("/la/foto.jpg ");
    expect(todosOsArquivos().filter((x) => x.chave === "pc\nw\n9").map((x) => x.arquivo.estado)).toEqual(["enviado"]);
    // And with the tab gone from the screen meanwhile.
    await anexa("pc\nw\n10", "pc", doSeletor, true);
    expect(rascunho("pc\nw\n10").texto).toBe("/la/foto.jpg ");
  });

  it("o que não foi do clipe é dito, com o motivo", async () => {
    vi.mocked(enviaArquivo).mockRejectedValue("sem rede");
    await anexa("pc\nw\n11", "pc", doSeletor, true);
    await anexa("pc\nw\n11", "pc", () => Promise.reject("o arquivo não abriu"), true);
    expect(todosOsArquivos().filter((x) => x.chave === "pc\nw\n11").map((x) => [x.arquivo.estado, x.arquivo.motivo]))
      .toEqual([["falhou", "sem rede"], ["falhou", "o arquivo não abriu"]]);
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
