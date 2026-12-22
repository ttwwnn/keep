import { expect, test } from "vitest";
import { arquivoDoCaminho, aspasDoShell, imagemDaConversa, imagemNaTela, nomeInteiro, numeroDaImagem, quandoMudou, tamanhoLegivel } from "./arquivos";
import { sabor } from "./caminhos";

test("o caminho vai como está quando o shell não lê nada nele, senão entre aspas simples", () => {
  expect(aspasDoShell("/Users/ana/keep/relatório_final.pdf")).toBe("/Users/ana/keep/relatório_final.pdf");
  expect(aspasDoShell("/tmp/com espaço.txt")).toBe("'/tmp/com espaço.txt'");
  expect(aspasDoShell("/tmp/it's.txt")).toBe("'/tmp/it'\\''s.txt'");
  expect(aspasDoShell("/tmp/$(rm -rf ~).txt")).toBe("'/tmp/$(rm -rf ~).txt'");
  expect(aspasDoShell("/tmp/a;b|c&d")).toBe("'/tmp/a;b|c&d'");
});

test("o nome com o tipo, o tamanho e a data como uma lista os diz", () => {
  expect(nomeInteiro({ caminho: "", nome: "relatorio", tipo: "pdf", modificadoMs: 0, tamanho: 0, pasta: false })).toBe("relatorio.pdf");
  expect(nomeInteiro({ caminho: "", nome: "LEIAME", tipo: "", modificadoMs: 0, tamanho: 0, pasta: false })).toBe("LEIAME");
  expect(tamanhoLegivel(999)).toBe("999 B");
  expect(tamanhoLegivel(1500)).toBe("1,5 KB");
  expect(tamanhoLegivel(48213)).toBe("48 KB");
  expect(tamanhoLegivel(12_400_000)).toBe("12 MB");
  const agora = new Date(2026, 11, 7, 15, 30);
  expect(quandoMudou(new Date(2026, 11, 7, 9, 5).getTime(), agora)).toBe("09:05");
  expect(quandoMudou(new Date(2026, 2, 1, 9, 5).getTime(), agora)).toBe("01/03");
  expect(quandoMudou(new Date(2025, 2, 1, 9, 5).getTime(), agora)).toBe("01/03/2025");
});

test("um caminho tocado vira o arquivo da folha, com o nome e o tipo como o computador os separa", () => {
  const pdf = arquivoDoCaminho("/Users/ana/keep/Relatorio.final.PDF", false);
  expect([pdf.nome, pdf.tipo, nomeInteiro(pdf), pdf.pasta]).toEqual(["Relatorio.final", "pdf", "Relatorio.final.pdf", false]);
  expect(nomeInteiro(arquivoDoCaminho("/home/ana/.bashrc", false))).toBe(".bashrc");
  expect(arquivoDoCaminho("/home/ana/.bashrc", false).tipo).toBe("");
  // A folder's dot is part of its name.
  const pasta = arquivoDoCaminho("/etc/keep.d/", true);
  expect([pasta.nome, pasta.tipo, pasta.pasta]).toEqual(["keep.d", "", true]);
  expect(nomeInteiro(arquivoDoCaminho("C:\\Users\\ana\\nota.txt", false))).toBe("nota.txt");
});

test("a casa do computador diz como ele escreve os caminhos", () => {
  expect(sabor("/Users/ana")).toBe("posix");
  expect(sabor("/home/ana")).toBe("posix");
  expect(sabor("C:\\Users\\ana")).toBe("windows");
  expect(sabor("\\\\srv\\ana")).toBe("windows");
  expect(sabor("")).toBe("posix");
});

test("um toque no [Image #N] acha a imagem mais nova desse número na pasta da conversa", () => {
  const linha = "⎿  [Image #1] e [Image #12] veja";
  expect([numeroDaImagem(linha, 3), numeroDaImagem(linha, 12), numeroDaImagem(linha, 16), numeroDaImagem(linha, 13)]).toEqual([1, 1, 12, null]);
  const de = (caminho: string) => arquivoDoCaminho(caminho, false);
  const pasta = "/Users/ana/.cache/keep/conversas/s1";
  const lidos = {
    conversa: { transcricao: "/t.jsonl", sessao: "s1" },
    // Os mais novos primeiro, como o computador manda.
    enviados: [de(`${pasta}/Imagem 12.png`), de(`/Users/ana/Desktop/Imagem 1.png`), de(`${pasta}/Imagem 1 (2).jpg`), de(`${pasta}/Imagem 1.png`)],
    feitos: [],
    downloads: [],
    downloadsNegado: false,
  };
  expect(imagemDaConversa(lidos, 1)?.caminho).toBe(`${pasta}/Imagem 1 (2).jpg`);
  expect(imagemDaConversa(lidos, 12)?.caminho).toBe(`${pasta}/Imagem 12.png`);
  expect(imagemDaConversa(lidos, 2)).toBeNull();
  expect(imagemDaConversa({ ...lidos, conversa: null }, 1)).toBeNull();
});

test("a imagem se acha pelo rótulo quebrado, sem número e pela moldura dela", () => {
  // Como o Claude Code 2.1.354 a mostra; na moldura, só um terminal que desenha imagens a tem.
  const tela = [
    "❯ olha isto na tela [Image",
    "  #5] e me diga",
    "  ⎿ \u00a0[Image #5]",
    "  ╭──────╮",
    "  │      │",
    "  ╰──────╯",
    "  ⎿  [Image sent to Claude]",
    "┌────┐",
    "│ um │",
    "clique num [Image #N] aqui",
  ];
  const em = (y: number, coluna: number) => imagemNaTela((k) => tela[y + k] ?? null, coluna);
  expect([em(0, 22), em(0, 5), em(1, 3), em(1, 8)]).toEqual([5, null, 5, null]);
  expect([em(2, 6), em(3, 4), em(4, 5), em(5, 4)]).toEqual([5, 5, 5, 5]);
  expect([em(6, 8), em(8, 2), em(9, 13), em(4, -1)]).toEqual([5, null, null, null]);
});
