// A computer's grid on the phone, at the tab's font, wider than the phone (docs/android.md, "O tamanho da aba"): its
// rows flow at the phone's width as text does, a rule or a frame cut at the side instead of broken in pieces, the
// grid itself (and the computer's window) as they are: the program still draws for the computer's columns (pedido
// de 11/12/2026: "o texto tem de caber na largura do celular, com letra legível, sem mudar a janela do Mac"). Only
// the drawing flows: xterm.js's DOM renderer draws each row as a line of text, which the page wraps (estilo.css,
// `.terminal.reflui`). What reckons cells by the grid (the copy mode, a tap on a path) asks `mapaDaGrade` instead.

import type { IBufferCell, Terminal } from "@xterm/xterm";
import type { Box, CellMap } from "@keep/ui/copyModeView";

/** A row that only draws a rule or a frame (box drawing and spaces): cut at the phone's width, not broken. */
export const ehRegua = (texto: string) => /\S/.test(texto) && /^[\s─-▟]+$/.test(texto);

/** How far a row's lines after the first go in: as far as its own text does, up to 6 (a label pushed to the right
 *  side of the computer's width comes back to the left). */
export const recuo = (texto: string) => (/\S/.test(texto) ? Math.min(6, texto.length - texto.trimStart().length) : 0);

/** Where each cell of a row starts in the text xterm.js's DOM renderer draws for it (its cells' characters in order,
 *  the right half of a wide one adding nothing, a blank one a space), and the text's end after the last. */
export function inicios(celulas: string[]): number[] {
  const r: number[] = [];
  let n = 0;
  for (const c of celulas) {
    r.push(n);
    n += c.length;
  }
  r.push(n);
  return r;
}

/** The cell a character of that text is drawn for (past the text, the cell after its last). */
export function celulaDoCaractere(inicio: number[], caractere: number): number {
  const ultima = inicio.length - 1;
  for (let c = 0; c < ultima; c++) if (caractere >= inicio[c] && caractere < inicio[c + 1]) return c;
  return ultima;
}

/** A row's cells as `inicios` reads them. */
function celulas(term: Terminal, y: number): string[] {
  const linha = term.buffer.active.getLine(y);
  const r: string[] = [];
  let cell: IBufferCell | undefined;
  for (let x = 0; linha && x < linha.length; x++) {
    cell = linha.getCell(x, cell);
    r.push(!cell ? " " : cell.getWidth() === 0 ? "" : cell.getChars() || " ");
  }
  return r;
}

/** The text nodes a row is drawn with, in order, and their lengths summed. */
function textos(el: HTMLElement): { nos: Text[]; total: number } {
  const nos: Text[] = [];
  let total = 0;
  const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  while (w.nextNode()) {
    nos.push(w.currentNode as Text);
    total += (w.currentNode as Text).length;
  }
  return { nos, total };
}

/** The node and offset of a character of a row's text (its end at `total`). */
function noDoCaractere(nos: Text[], k: number): [Text, number] {
  let n = 0;
  for (const t of nos) {
    if (k < n + t.length) return [t, k - n];
    n += t.length;
  }
  const ultimo = nos[nos.length - 1];
  return [ultimo, ultimo.length];
}

/** The cells of the computer's grid as the flowing rows draw them, for the copy mode and a tap: rows are the
 *  screen's (the `.xterm-rows` children), from the history's line on the screen's top. */
export function mapaDaGrade(term: Terminal): CellMap | null {
  const linhas = term.element?.querySelector<HTMLElement>(".xterm-rows");
  const tela = term.element?.querySelector<HTMLElement>(".xterm-screen");
  if (!linhas || !tela || term.cols <= 0) return null;
  // The grid's cell, as xterm.js measured it: what a blank cell past a row's text takes.
  const largura = parseFloat(tela.style.width) / term.cols || 8;
  const range = document.createRange();
  const filho = (row: number) => linhas.children[Math.max(0, Math.min(linhas.children.length - 1, row))] as HTMLElement;
  const caixas = (nos: Text[], a: number, b: number): DOMRect[] => {
    range.setStart(...noDoCaractere(nos, a));
    range.setEnd(...noDoCaractere(nos, b));
    return [...range.getClientRects()].filter((r) => r.width > 0 && r.height > 0);
  };
  const doCaractere = (nos: Text[], k: number) => caixas(nos, k, k + 1).at(-1);
  return {
    boxes(row, from, to): Box[] {
      const el = filho(row);
      const { nos, total } = textos(el);
      const inicio = inicios(celulas(term, term.buffer.active.viewportY + row));
      const a = Math.min(inicio[Math.min(from, inicio.length - 1)], total);
      const b = Math.min(inicio[Math.min(to + 1, inicio.length - 1)], total);
      if (b > a) {
        const r = caixas(nos, a, b);
        if (r.length) return r;
      }
      // Blank cells past the text: after its last character, on its last line, or from the row's start.
      const linha = el.getBoundingClientRect();
      const alta = parseFloat(el.style.height) || linha.height;
      const fim = total > 0 ? doCaractere(nos, total - 1) : undefined;
      const depois = Math.max(0, from - celulaDoCaractere(inicio, Math.max(0, total - 1)) - (total > 0 ? 1 : 0));
      const left = Math.min(linha.right - largura, (fim ? fim.right : linha.left) + depois * largura);
      return [{ left, top: fim ? fim.top : linha.top, width: largura * (to - from + 1), height: fim ? fim.height : alta }];
    },
    at(x, y) {
      const n = linhas.children.length;
      let row = 0;
      while (row < n - 1 && (linhas.children[row] as HTMLElement).getBoundingClientRect().bottom <= y) row++;
      // Past the last one drawn (the AI's box is not, with the phone's own in its place), that one.
      while (row > 0 && (linhas.children[row] as HTMLElement).offsetHeight === 0) row--;
      const el = filho(row);
      const { nos, total } = textos(el);
      const inicio = inicios(celulas(term, term.buffer.active.viewportY + row));
      const linha = el.getBoundingClientRect();
      if (total === 0) return { row, col: Math.max(0, Math.floor((x - linha.left) / largura)) };
      // The last character not after the point, as the text reads: by line, then from the left.
      const antes = (r: DOMRect) => y < r.top || (y < r.bottom && x < r.left);
      let lo = 0;
      let hi = total - 1;
      let achado = 0;
      while (lo <= hi) {
        const meio = (lo + hi) >> 1;
        const r = doCaractere(nos, meio);
        if (r && antes(r)) hi = meio - 1;
        else {
          achado = meio;
          lo = meio + 1;
        }
      }
      const col = celulaDoCaractere(inicio, achado);
      const r = doCaractere(nos, achado);
      // Past the text's last character on its line: the blank cells after it.
      if (r && achado === total - 1 && y >= r.top && y < r.bottom && x >= r.right) {
        return { row, col: col + 1 + Math.floor((x - r.right) / largura) };
      }
      return { row, col };
    },
  };
}
