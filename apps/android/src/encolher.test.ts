import { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";
import { guardaOFundo, quantasSobem } from "./encolher";
import { perguntaNaTela } from "./pergunta";

// The Claude Code 2.1.340's trust in the folder on the phone with the font of 23 px, as the emulator's test saw it:
// the cursor left on the option under the pointer (row 6), the hint under it.
const CONFIANCA = [
  " this folder first.",
  " Claude Code'll be able to",
  " read, edit, and execute",
  " files here.",
  " Security guide",
  "",
  " ❯ No, exit",
  "   Yes, I trust this folder",
  "",
  " Enter to confirm · Esc to",
  " cancel",
  "",
];

const novo = (rows = 12) => new Terminal({ cols: 29, rows, allowProposedApi: true });
const escreve = (t: Terminal, dados: string) => new Promise<void>((pronto) => t.write(dados, pronto));
const tela = (t: Terminal) => {
  const b = t.buffer.active;
  return Array.from({ length: t.rows }, (_, i) => b.getLine(b.baseY + i)?.translateToString(true) ?? "");
};
const historia = (t: Terminal) => {
  const b = t.buffer.active;
  return Array.from({ length: b.baseY }, (_, i) => b.getLine(i)?.translateToString(true) ?? "");
};

describe("o terminal que encolhe guarda o que está abaixo do cursor", () => {
  it("quantas linhas sobem: só as que tiram do fundo uma linha com texto", () => {
    // 12 rows to 9, the cursor on row 6, the last row blank: 2 go up, and the 3 that go are blank.
    expect(quantasSobem(12, 9, 6, 1)).toBe(2);
    // Blank enough under the cursor, or the cursor on the last row: none.
    expect(quantasSobem(12, 9, 6, 3)).toBe(0);
    expect(quantasSobem(12, 9, 11, 0)).toBe(0);
    expect(quantasSobem(12, 12, 6, 0)).toBe(0);
    // Never the cursor's own line: at most the lines over it.
    expect(quantasSobem(12, 4, 2, 0)).toBe(2);
  });

  it("a pergunta do Claude com o cursor na opção: a dica fica embaixo, e o alto vai para o histórico", async () => {
    const sem = novo();
    await escreve(sem, `\x1b[H${CONFIANCA.join("\r\n")}\x1b[7;2H`);
    sem.resize(29, 9);
    // What xterm does by itself: the hint gone, and the question with it.
    expect(tela(sem).join("\n")).not.toContain("Enter to confirm");
    expect(perguntaNaTela(tela(sem), historia(sem))).toBeNull();

    const t = novo();
    // Not waited for: what waits to be written is written before the cursor is read.
    t.write(`\x1b[H${CONFIANCA.join("\r\n")}\x1b[7;2H`);
    guardaOFundo(t, 9);
    t.resize(29, 9);
    expect(tela(t)).toEqual(CONFIANCA.slice(2, 11));
    expect(historia(t)).toEqual(CONFIANCA.slice(0, 2));
    // The cursor on the line it was on, where the program draws next.
    expect([t.buffer.active.cursorX, t.buffer.active.cursorY]).toEqual([1, 4]);
    expect(perguntaNaTela(tela(t), historia(t))).toMatchObject({
      opcoes: [{ texto: "No, exit" }, { texto: "Yes, I trust this folder" }],
      ponteiro: 0,
    });
    // Written to the screen only: a mark written next lands on the cursor's line.
    await escreve(t, "X");
    expect(tela(t)[4]).toBe(" X No, exit");
  });

  it("a linha do shell no alto, com a tela vazia embaixo: nada sobe", async () => {
    const t = novo();
    await escreve(t, "$ ls\r\na b\r\n$ ");
    guardaOFundo(t, 5);
    t.resize(29, 5);
    expect(t.buffer.active.baseY).toBe(0);
    expect(tela(t).slice(0, 3)).toEqual(["$ ls", "a b", "$ "]);
  });

  it("a tela alternativa e a região de rolagem ficam como o xterm as deixa", async () => {
    const alternativa = novo();
    await escreve(alternativa, `\x1b[?1049h\x1b[H${CONFIANCA.join("\r\n")}\x1b[7;2H`);
    guardaOFundo(alternativa, 9);
    expect(alternativa.buffer.active.cursorY).toBe(6);
    const regiao = novo();
    await escreve(regiao, `\x1b[H${CONFIANCA.join("\r\n")}\x1b[1;10r\x1b[7;2H`);
    guardaOFundo(regiao, 9);
    expect(regiao.buffer.active.cursorY).toBe(6);
    expect(regiao.buffer.active.baseY).toBe(0);
  });
});
