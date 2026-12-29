// The pictures a program draws in the tab (docs/android.md, "Arquivos da conversa"): the Claude Code's thumbnails, sent
// by the Kitty graphics protocol and placed by cells of U+10EEEE, coloured with the picture's id and marked with the
// row and the column of it each one shows. xterm.js skips the pictures and draws the cells as blanks: here the pictures
// are read off the same bytes, and each cell's place in the page gets its piece, so they roll and flow with the text.

import type { IBufferCell, IBufferLine, Terminal } from "@xterm/xterm";

/** How much is kept, in the base64 it comes in, the oldest going first: as the computer keeps (keep-vt, images.rs). */
const LIMITE = 6 << 20;
const LUGAR = "\u{10eeee}";

/** The protocol's marks for 0, 1, 2… (kitty's rowcolumn-diacritics.txt): each a code point, and how many follow it. */
const MARCAS = new Map(
  `305 30d+1 310 312 33d+2 346 34a+2 350+2 357 35b 363+12 483+4 592+3 597+2 59c+5 5a8+1 5ab+1 5af 5c4 610+7 657+4 65d+1
  6d6+6 6df+3 6e4 6e7+1 6eb+1 730 732+1 735+1 73a 73d 73f+2 743 745 747 749+1 7eb+6 7f3 816+3 81b+8 825+2 829+4 951
  953+1 f82+1 f86+1 135d+2 17dd 193a 1a17 1a75+7 1b6b 1b6d+6 1cd0+2 1cda+1 1ce0 1dc0+1 1dc3+6 1dcb+1 1dd1+21 1dfe
  20d0+1 20d4+3 20db+1 20e1 20e7 20e9 20f0 2cef+2 2de0+31 a66f a67c+1 a6f0+1 a8e0+17 aab0 aab2+1 aab7+1 aabe+1 aac1
  fe20+6 10a0f 10a38 1d185+4 1d1aa+3 1d242+2`
    .split(/\s+/)
    .flatMap((faixa) => {
      const [de, mais = "0"] = faixa.split("+");
      return Array.from({ length: Number(mais) + 1 }, (_, k) => parseInt(de, 16) + k);
    })
    .map((ponto, n) => [ponto, n] as const),
);

interface Larguras {
  version: string;
  wcwidth: (ponto: number) => 0 | 1 | 2;
  charProperties: (ponto: number, antes: number) => number;
}

/** The marks taken for what they are: xterm.js counts by Unicode 6, which lacks some (that of column 34 first), and gave
 *  each a cell of its own. The rest of its widths as they are, which only its own parts have. */
export function juntaAsMarcas(term: Terminal) {
  const nucleo = (term as unknown as { _core?: { unicodeService?: { _providers?: Record<string, Larguras> } } })._core;
  const dela = nucleo?.unicodeService?._providers?.[term.unicode.activeVersion];
  if (!dela) return;
  const version = `${dela.version}+marcas`;
  const wcwidth = (ponto: number) => (ponto >= 0x305 && MARCAS.has(ponto) ? 0 : dela.wcwidth(ponto));
  term.unicode.register(Object.assign(Object.create(dela) as Larguras, { version, wcwidth }));
  term.unicode.activeVersion = version;
}

export interface Miniatura {
  url: string;
  /** Its own size, in pixels. */
  largura: number;
  altura: number;
  /** The cells it is placed over; none until it is placed. */
  colunas: number;
  fileiras: number;
  peso: number;
}

const latin = new TextDecoder("latin1");

/** The pictures sent to a tab, read off what is written to its terminal, in the same pieces. */
export class Miniaturas {
  private fase: "texto" | "esc" | "apc" | "imagem" = "texto";
  private comando = "";
  /** One begun and not finished (`m=1`). */
  private vindo: { chaves: Map<string, string>; carga: string } | null = null;
  private guardadas = new Map<number, Miniatura>();

  de(id: number): Miniatura | undefined {
    return this.guardadas.get(id);
  }

  le(dados: Uint8Array) {
    for (let i = 0; i < dados.length; ) {
      if (this.fase === "texto") {
        const esc = dados.indexOf(0x1b, i);
        if (esc < 0) return;
        i = esc + 1;
        this.fase = "esc";
      } else if (this.fase === "imagem") {
        // An escape ends it, `ESC \` included; CAN and SUB cancel it.
        let fim = i;
        while (fim < dados.length && dados[fim] !== 0x1b && dados[fim] !== 0x18 && dados[fim] !== 0x1a) fim++;
        if (this.comando.length <= LIMITE) this.comando += latin.decode(dados.subarray(i, fim));
        if (fim === dados.length) return;
        const comando = this.comando;
        this.comando = "";
        this.fase = dados[fim] === 0x1b ? "esc" : "texto";
        i = fim + 1;
        if (this.fase === "esc") this.executa(comando);
      } else {
        const b = dados[i++];
        if (b === 0x1b) this.fase = "esc";
        else if (this.fase === "esc" && b === 0x5f) this.fase = "apc";
        else this.fase = this.fase === "apc" && b === 0x47 ? "imagem" : "texto";
      }
    }
  }

  apagaTodas() {
    this.vindo = null;
    for (const id of [...this.guardadas.keys()]) this.apaga(id);
  }

  private apaga(id: number) {
    const m = this.guardadas.get(id);
    if (m) URL.revokeObjectURL(m.url);
    this.guardadas.delete(id);
  }

  private executa(comando: string) {
    const corte = comando.indexOf(";");
    const chaves = new Map((corte < 0 ? comando : comando.slice(0, corte)).split(",").map((p) => [p[0], p.slice(2)] as const));
    const acao = chaves.get("a") ?? "t";
    if (acao === "d") {
      // Only what frees the picture (a capital): the cells of a placement that goes are the program's to erase.
      this.vindo = null;
      if ((chaves.get("d") ?? "a") === "A") this.apagaTodas();
      else if (chaves.get("d") === "I") this.apaga(Number(chaves.get("i")));
    } else if (acao === "p") {
      const m = this.guardadas.get(Number(chaves.get("i")));
      if (m) [m.colunas, m.fileiras] = celulasDe(chaves);
    } else if (acao === "t" || acao === "T") {
      // A piece after the first says only whether more come.
      if ([...chaves.keys()].some((k) => k && k !== "m" && k !== "q")) this.vindo = { chaves, carga: "" };
      if (!this.vindo) return;
      if (this.vindo.carga.length <= LIMITE && corte >= 0) this.vindo.carga += comando.slice(corte + 1);
      if (chaves.get("m") === "1") return;
      const inteira = this.vindo;
      this.vindo = null;
      this.guarda(inteira.chaves, inteira.carga);
    }
  }

  private guarda(chaves: Map<string, string>, carga: string) {
    const id = Number(chaves.get("i"));
    // The picture itself as a PNG, the way the Claude Code sends it: not a file of the computer's, nor bare pixels.
    if (!(id > 0) || chaves.get("f") !== "100" || (chaves.get("t") ?? "d") !== "d" || carga.length > LIMITE) return;
    let png: Uint8Array<ArrayBuffer>;
    try {
      png = Uint8Array.from(atob(carga), (c) => c.charCodeAt(0));
    } catch {
      return;
    }
    if (png.length < 24 || latin.decode(png.subarray(1, 4)) !== "PNG") return;
    const cabeca = new DataView(png.buffer);
    const [largura, altura] = [cabeca.getUint32(16), cabeca.getUint32(20)];
    if (!largura || !altura) return;
    this.apaga(id);
    const [colunas, fileiras] = celulasDe(chaves);
    const url = URL.createObjectURL(new Blob([png], { type: "image/png" }));
    this.guardadas.set(id, { url, largura, altura, colunas, fileiras, peso: carga.length });
    let total = [...this.guardadas.values()].reduce((soma, m) => soma + m.peso, 0);
    for (const [velha, m] of this.guardadas) {
      if (total <= LIMITE) break;
      total -= m.peso;
      this.apaga(velha);
    }
  }
}

const celulasDe = (chaves: Map<string, string>) => [Number(chaves.get("c")) || 0, Number(chaves.get("r")) || 0] as const;

/** The cell of a picture that a cell of the terminal shows. */
interface Lugar {
  id: number;
  fileira: number;
  coluna: number;
}

/** The cells of a line that show pictures, in order, and how many others it has up to its last one written. A mark left
 *  out goes on from the cell to the left, as the protocol has it. */
export function lugaresDaLinha(linha: IBufferLine): { lugares: Lugar[]; outras: number } {
  const lugares: Lugar[] = [];
  let antes = null as Lugar | null;
  let fim = 0;
  let cell: IBufferCell | undefined;
  for (let x = 0; x < linha.length; x++) {
    cell = linha.getCell(x, cell);
    const texto = cell?.getChars() ?? "";
    if (texto.trim() !== "") fim = x + 1;
    if (!cell || !texto.startsWith(LUGAR)) {
      antes = null;
      continue;
    }
    const [fileira, coluna, alto] = [...texto].slice(1).map((c) => MARCAS.get(c.codePointAt(0)!));
    antes = {
      id: (alto ?? 0) * 2 ** 24 + cell.getFgColor(),
      fileira: fileira ?? antes?.fileira ?? 0,
      coluna: coluna ?? (antes ? antes.coluna + 1 : 0),
    };
    lugares.push(antes);
  }
  return { lugares, outras: fim - lugares.length };
}

/** Where a picture is drawn over its cells, each `largura` by `altura`: whole, in its own proportion, in the middle. */
export function encaixe(m: Miniatura, largura: number, altura: number) {
  const [w, h] = [m.colunas * largura, m.fileiras * altura];
  const escala = Math.min(w / m.largura, h / m.altura);
  const [l, a] = [m.largura * escala, m.altura * escala];
  return { largura: l, altura: a, x: (w - l) / 2, y: (h - a) / 2 };
}

/** Whether a row's text has a picture's cells. */
export const temMiniatura = (texto: string) => texto.includes(LUGAR);

/** The pictures drawn on the rows xterm.js has just drawn (its DOM renderer: an element per row, a run of like cells a
 *  span). `fluem`: the rows flow at the phone's width (reflui.ts), and a picture wider than that is drawn narrower. */
export function desenhaMiniaturas(term: Terminal, miniaturas: Miniaturas, fluem: boolean) {
  const linhas = term.element?.querySelector<HTMLElement>(".xterm-rows");
  const tela = term.element?.querySelector<HTMLElement>(".xterm-screen");
  const comElas = [...(linhas?.children ?? [])].map((el, i) => [el, i] as const).filter(([el]) => temMiniatura(el.textContent ?? ""));
  if (!linhas || !tela || comElas.length === 0) return;
  const b = term.buffer.active;
  const daGrade = parseFloat(tela.style.width) / term.cols || 8;
  const cabe = fluem ? linhas.clientWidth : Infinity;
  for (const [el, i] of comElas) {
    const linha = b.getLine(b.viewportY + i);
    if (!linha) continue;
    const altura = parseFloat((el as HTMLElement).style.height) || daGrade * 2;
    const { lugares, outras } = lugaresDaLinha(linha);
    const largura = Math.max(1, Math.min(daGrade, (cabe - outras * daGrade) / lugares.length));
    let k = 0;
    for (const span of el.children as HTMLCollectionOf<HTMLElement>) {
      const quantas = (span.textContent ?? "").split(LUGAR).length - 1;
      if (quantas === 0) continue;
      const lugar = lugares[k];
      k += quantas;
      const m = lugar && miniaturas.de(lugar.id);
      span.classList.add("miniatura");
      span.style.width = `${quantas * largura}px`;
      span.style.setProperty("height", `${altura}px`, "important");
      if (!m || !m.colunas || !m.fileiras) continue;
      const e = encaixe(m, largura, altura);
      span.style.backgroundImage = `url("${m.url}")`;
      span.style.backgroundSize = `${e.largura}px ${e.altura}px`;
      span.style.backgroundPosition = `${e.x - lugar.coluna * largura}px ${e.y - lugar.fileira * altura}px`;
    }
  }
}
