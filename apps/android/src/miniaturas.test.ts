import { Terminal } from "@xterm/xterm";
import { expect, test } from "vitest";
import { encaixe, juntaAsMarcas, lugaresDaLinha, Miniaturas } from "./miniaturas";

const ID = 1_656_628;
const bytes = (s: string) => new TextEncoder().encode(s);
/** A PNG as far as its size goes: 40 by 20, and enough after it for two commands. */
const PNG = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 40, 0, 0, 0, 20, ...Array(4000).fill(7)]);
const carga = btoa(String.fromCharCode(...PNG));

/** What the Claude Code 2.1.354 writes for a thumbnail (keep-vt, images.rs), of 3 cells by 2, in its frame. */
const cor = `\x1b[38;2;${ID >> 16};${(ID >> 8) & 255};${ID & 255}m`;
const fileira = (marca: string) => `│${cor}${["\u0305", "\u030d", "\u030e"].map((c) => `\u{10eeee}${marca}${c}`).join("")}\x1b[39m│`;
const MINIATURA =
  `[Image #1]\r\n\x1b_Ga=T,U=1,q=2,f=100,i=${ID},c=3,r=2,p=1,m=1;${carga.slice(0, 4096)}\x1b\\` +
  `\x1b_Gm=0,q=2;${carga.slice(4096)}\x1b\\\x1b_Ga=p,U=1,q=2,i=${ID},c=3,r=2,p=1\x1b\\` +
  `╭───╮\r\n${fileira("\u0305")}\r\n${fileira("\u030d")}\r\n╰───╯`;

test("a imagem é lida do que se escreve na aba, cortado em qualquer lugar", () => {
  const tudo = bytes(MINIATURA);
  for (const passo of [1, 7, 4096, tudo.length]) {
    const m = new Miniaturas();
    for (let i = 0; i < tudo.length; i += passo) m.le(tudo.subarray(i, i + passo));
    expect(m.de(ID), `de ${passo} em ${passo}`).toMatchObject({ largura: 40, altura: 20, colunas: 3, fileiras: 2, peso: carga.length });
  }
});

test("o que o computador repete ao reabrir a aba vale, e o que o programa apaga some", () => {
  const m = new Miniaturas();
  m.le(bytes(MINIATURA));
  const antes = m.de(ID)!.url;
  // keep-vt, `images_again`: all deleted, each sent again without being placed, and then its place.
  m.le(bytes(`\x1b_Ga=d,d=A,q=2\x1b\\`));
  expect(m.de(ID)).toBeUndefined();
  m.le(bytes(`\x1b_Ga=t,q=2,i=${ID},f=100,m=0;${carga}\x1b\\`));
  expect(m.de(ID)).toMatchObject({ colunas: 0, fileiras: 0 });
  m.le(bytes(`\x1b_Ga=p,U=1,q=2,i=${ID},p=1,c=3,r=2\x1b\\`));
  expect(m.de(ID)).toMatchObject({ colunas: 3, fileiras: 2 });
  expect(m.de(ID)!.url).not.toBe(antes);
  m.le(bytes(`\x1b_Ga=d,d=I,i=${ID},q=2\x1b\\`));
  expect(m.de(ID)).toBeUndefined();
});

test("o que não é uma imagem PNG inteira na própria aba fica de fora", () => {
  const m = new Miniaturas();
  m.le(bytes(`\x1b_Ga=T,f=24,s=1,v=1,i=1;AAAA\x1b\\\x1b_Ga=T,t=f,f=100,i=2;L3RtcC94\x1b\\\x1b_Ga=T,f=100,i=3;não é base64\x1b\\`));
  m.le(bytes(`\x1b_Ga=T,f=100,i=4;${btoa("texto que não é um PNG de verdade")}\x1b\\\x1b_Ga=T,f=100,i=5;${carga}\x18`));
  expect([1, 2, 3, 4, 5].map((id) => m.de(id))).toEqual(Array(5).fill(undefined));
});

test("as mais antigas saem quando passam do que se guarda", () => {
  const m = new Miniaturas();
  const grande = btoa(String.fromCharCode(...PNG.subarray(0, 24)) + "\0".repeat(3 << 20));
  for (const i of [1, 2]) m.le(bytes(`\x1b_Ga=T,f=100,i=${i};${grande}\x1b\\`));
  expect([m.de(1), m.de(2)?.largura]).toEqual([undefined, 40]);
});

test("cada célula da tela diz de que imagem é, a fileira e a coluna dela", async () => {
  const t = new Terminal({ cols: 12, rows: 6, allowProposedApi: true });
  await new Promise<void>((pronto) => t.write(bytes(MINIATURA), pronto));
  const linha = (y: number) => lugaresDaLinha(t.buffer.active.getLine(y)!);
  expect(linha(1)).toEqual({ lugares: [], outras: 5 });
  expect(linha(3)).toEqual({ lugares: [0, 1, 2].map((coluna) => ({ id: ID, fileira: 1, coluna })), outras: 2 });
  // The marks left out go on from the cell to the left; the third one is the id's high byte.
  await new Promise<void>((pronto) => t.write(`\x1b[H\x1b[2J${cor}\u{10eeee}\u030d\u0305\u030e\u{10eeee}`, pronto));
  expect(linha(0).lugares).toEqual([{ id: 2 * 2 ** 24 + ID, fileira: 1, coluna: 0 }, { id: ID, fileira: 1, coluna: 1 }]);
});

test("a imagem cabe inteira nas células dela, na proporção dela e no meio", () => {
  const m = { url: "", largura: 40, altura: 20, colunas: 3, fileiras: 2, peso: 0 };
  // 30 by 40 px of cells: 30 by 15 of picture.
  expect(encaixe(m, 10, 20)).toEqual({ largura: 30, altura: 15, x: 0, y: 12.5 });
});

test("uma imagem de mais de 34 colunas não ganha células que o computador não tem", async () => {
  // U+0483, U+0487 and U+0592: columns 30, 34 and 35. Unicode 6, xterm.js's, does not have the second.
  const texto = `${cor}${["\u0483", "\u0487", "\u0592"].map((c) => `\u{10eeee}\u0305${c}`).join("")}\x1b[39m│ação`;
  const colunas = async (junta: boolean) => {
    const t = new Terminal({ cols: 12, rows: 2, allowProposedApi: true });
    if (junta) juntaAsMarcas(t);
    await new Promise<void>((pronto) => t.write(texto, pronto));
    const linha = t.buffer.active.getLine(0)!;
    return { ...lugaresDaLinha(linha), depois: linha.translateToString(true).slice(-5) };
  };
  expect((await colunas(false)).outras).toBe(6);
  const { lugares, outras, depois } = await colunas(true);
  expect([lugares.map((l) => l.coluna), outras, depois]).toEqual([[30, 34, 35], 5, "│ação"]);
});
