// The paths a tab prints, tappable (docs/android.md, "Caminhos tocáveis"): the words around a tap spelled every way
// they may have been meant (@keep/ui/paths, the reader of the computer's apps), and the computer asked which of them
// is there (`keep caminhos`). Only what is there is a link: the words around it are not, for nothing.

import type { IBuffer } from "@xterm/xterm";
import { around, indexAt, reachesEdge } from "@keep/ui/lines";
import { expand, flatten, foldersNear, tokenAt, unescape, type Flavor, type Where } from "@keep/ui/paths";
import { addressesIn } from "@keep/ui/urls";
import * as api from "./api";
import { imagemDaConversa, imagemNaTela } from "./arquivos";

/** The home of each computer, asked once a run of the app; asked again after a failure. */
const casas = new Map<string, Promise<string>>();
function casaDe(id: string): Promise<string> {
  let casa = casas.get(id);
  if (!casa) {
    casa = api.caminhos(id, []).then((r) => r.casa);
    casas.set(id, casa);
    casa.catch(() => casas.delete(id));
  }
  return casa;
}

/** Windows' paths for a home on a drive or a share; POSIX's otherwise. */
export const sabor = (casa: string): Flavor => (/^(?:[A-Za-z]:[\\/]|\\\\)/.test(casa) ? "windows" : "posix");

/** The most words, rows' breaks and spellings of a path with spaces in it. */
const PALAVRAS = 14;
const QUEBRAS = 4;
const GRAFIAS = 256;

/**
 * The spellings of a file whose name has spaces, with the tap at `coluna` of `linhas[linha]` on any word of it, the
 * longest first. On a phone's width such a path is broken across rows ("…/entregas/Syn", "Nutrição - Vídeo.mp4"), at a
 * space or in the middle of a word: both are tried at each break. Only what ends as a file does, in an extension, so
 * that a tap on prose asks the computer nothing.
 */
export function grafiasComEspacos(linhas: string[], linha: number, coluna: number, onde: Where): string[] {
  let de = linha;
  let ate = linha;
  while (de > 0 && linhas[de - 1].trim() !== "") de--;
  while (ate < linhas.length - 1 && linhas[ate + 1].trim() !== "") ate++;
  const palavras: { texto: string; quebra: boolean }[] = [];
  let tocada = -1;
  for (let l = de; l <= ate; l++) {
    for (const m of linhas[l].matchAll(/\S+/g)) {
      if (l < linha || (l === linha && m.index <= coluna)) tocada = palavras.length;
      palavras.push({ texto: m[0], quebra: palavras.length > 0 && linhas[l].slice(0, m.index).trim() === "" });
    }
  }
  if (tocada < 0) return [];
  const daRaiz = (t: string) => /^(?:~?[\\/]|[A-Za-z]:[\\/])/.test(t);
  const semAbertura = (t: string) => t.replace(/^["'`(<[{]+/, "");
  const inicios: number[] = [];
  for (let i = tocada; i >= 0 && tocada - i < PALAVRAS; i--) {
    const t = semAbertura(palavras[i].texto);
    if (!/[\\/]/.test(t) || /^[a-z][a-z0-9+.-]+:\/\//i.test(t)) continue;
    inicios.unshift(i);
    if (daRaiz(t)) break;
  }
  const achadas: string[] = [];
  for (const inicio of inicios) {
    let fim = inicio;
    while (fim + 1 < palavras.length && fim + 1 - inicio < PALAVRAS && (fim < tocada || !daRaiz(semAbertura(palavras[fim + 1].texto)))) fim++;
    for (; fim >= Math.max(tocada, inicio + 1); fim--) {
      let grafias = [semAbertura(palavras[inicio].texto)];
      let quebras = 0;
      for (const p of palavras.slice(inicio + 1, fim + 1)) {
        if (p.quebra && ++quebras > QUEBRAS) grafias = [];
        grafias = grafias.flatMap((g) => (p.quebra ? [`${g} ${p.texto}`, g + p.texto] : [`${g} ${p.texto}`]));
      }
      for (const g of grafias) {
        const limpa = g.replace(/["'`)>\]}.,;:!?]+$/, "");
        if (!/\s/.test(limpa) || !/[^\s.\\/]\.[\p{L}\p{N}]{1,9}(?::\d+){0,2}$/u.test(limpa)) continue;
        for (const c of expand(unescape(limpa, onde.flavor), onde)) if (!achadas.includes(c)) achadas.push(c);
      }
    }
  }
  return achadas.slice(0, GRAFIAS);
}

/**
 * The file or folder of the computer `id` under a tap at `coluna` of buffer line `y` (both from 0), in a tab whose
 * shell is in `pasta` there (empty when unknown): null when the tap is on none that is there, or on a web address
 * (the terminal's own links open those).
 */
export async function caminhoTocado(
  id: string,
  buffer: IBuffer,
  cols: number,
  y: number,
  coluna: number,
  pasta: string,
): Promise<{ caminho: string; pasta: boolean } | null> {
  const { lines, row } = around(buffer, y);
  const index = indexAt(lines[row], y + 1, coluna);
  if (index < 0) return null;
  const textos = lines.map((l) => l.text);
  const emEndereco = addressesIn(textos, row, (i) => reachesEdge(lines[i], cols)).some((hit) =>
    hit.pieces.some((p) => p.line === row && index >= p.start && index < p.end),
  );
  if (emEndereco) return null;
  // A word that is no path, on either kind of computer, asks the computer nothing: most taps on a terminal only bring
  // the keyboard up, and each question is a command run there.
  const pareceCaminho = (flavor: Flavor) => {
    const qualquer: Where = { flavor, cwd: pasta || "/", home: "/" };
    return tokenAt(textos, row, index, qualquer, foldersNear(buffer, y, qualquer)) !== undefined
      || grafiasComEspacos(textos, row, index, qualquer).length > 0;
  };
  if (!pareceCaminho("posix") && !pareceCaminho("windows")) return null;
  const casa = await casaDe(id);
  const onde: Where = { flavor: sabor(casa), cwd: pasta, home: casa };
  const palavra = tokenAt(textos, row, index, onde, foldersNear(buffer, y, onde));
  // The longest first: a file of that whole name is what is meant, not the folder its first word may name.
  const grafias = [...grafiasComEspacos(textos, row, index, onde), ...(palavra ? flatten(palavra).map((f) => f.path) : [])];
  if (grafias.length === 0) return null;
  const { achados } = await api.caminhos(id, grafias);
  return achados.find((a) => a !== null) ?? null;
}

/** The number of the conversation's picture under a tap at `coluna` of buffer line `y`, or null (`imagemNaTela`). */
export function imagemTocada(buffer: IBuffer, y: number, coluna: number): number | null {
  const { lines, row } = around(buffer, y);
  const { text, cells } = lines[row];
  if (cells.length === 0) return null;
  const [primeira, ultima] = [cells[0].y - 1, cells[cells.length - 1].y - 1];
  const linha = (k: number) =>
    k === 0 ? text : (buffer.getLine(k < 0 ? primeira + k : ultima + k)?.translateToString(true) ?? null);
  return imagemNaTela(linha, indexAt(lines[row], y + 1, coluna));
}

/** Picture `n` of the conversation in tab `aba` of `workspace` on the computer `id`, as `caminhoTocado` gives a file:
 *  the computer asked for the conversation's files (`keep aba arquivos`, which writes its pictures out). */
export async function arquivoDaImagem(
  id: string,
  workspace: string,
  aba: number,
  n: number,
): Promise<{ caminho: string; pasta: boolean } | null> {
  const imagem = imagemDaConversa(await api.arquivos(id, workspace, aba), n);
  return imagem && { caminho: imagem.caminho, pasta: false };
}
