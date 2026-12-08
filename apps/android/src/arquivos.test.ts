import { expect, test } from "vitest";
import { arquivoDoCaminho, aspasDoShell, nomeInteiro, quandoMudou, tamanhoLegivel } from "./arquivos";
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
