import { expect, test } from "vitest";
import { aspasDoShell, nomeInteiro, quandoMudou, tamanhoLegivel } from "./arquivos";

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
