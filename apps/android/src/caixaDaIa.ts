// The text box the Claude Code or the Codex draws at the foot of a tab, read off the screen as the computer's keep
// reads it (keep_ia::tela::caixa): whether it is there (a window of theirs open over it has none) and what is in it.

import type { IBufferCell, Terminal } from "@xterm/xterm";

/** A rule over or under a text box ("────", "╭────"), also with the conversation's name in it ("──── nome ─"). */
const REGUA = /^(?: *[╰╭└┌])?[─━]{3,}/;
/** The Claude Code's rule over a text taller than the room left: its first lines, and the ❯ with them, are above. */
const REGUA_CHEIA = /^─+ ↑ \d+ more ─/;
/** The effort the Claude Code says over its box ("◉ xhigh · /effort"), alone on the row its notices come and go on. */
const ESFORCO = /^\s*\S+ [\w-]+ · \/effort\s*$/u;
const marca = (linha: string) => /^[│ ]*(.)/u.exec(linha)?.[1];
const ultima = (linhas: string[], sim: (l: string) => boolean) => {
  let i = linhas.length - 1;
  while (i >= 0 && !sim(linhas[i])) i--;
  return i;
};

/** The rows of the box among the screen's, its text's first one and the one after its last; null with none. */
export function ondeFica(linhas: string[], programa: string | null): { de: number; ate: number } | null {
  const fim = ultima(linhas, (l) => l.trim() !== "") + 1;
  if (programa === "codex") {
    const de = ultima(linhas, (l) => marca(l) === "›" || marca(l) === "»");
    if (de < 0) return null;
    // To the last blank row (or rule) over the status line: what is written may have blank rows in it.
    const separa = ultima(linhas.slice(de + 1, fim), (l) => l.trim() === "" || REGUA.test(l));
    return { de, ate: separa < 0 ? fim : de + 1 + separa };
  }
  for (let i = fim - 1; i > 0; i--) {
    const acima = linhas[i - 1];
    const cheia = REGUA_CHEIA.test(acima);
    if (!cheia) {
      if (marca(linhas[i]) !== "❯") continue;
      // In a narrow tab the conversation's name takes the rule, all but its last dash; the ❯ is then the row's first.
      if (!REGUA.test(acima) && !(linhas[i].startsWith("❯") && acima.trimEnd().endsWith(" ─"))) continue;
    }
    const regua = linhas.findIndex((l, j) => j > i && REGUA.test(l));
    return { de: i, ate: regua < 0 ? fim : regua };
  }
  return null;
}

/** The rows that are the box and nothing else: its frame (with the name on it, and the effort over it), its text's and
 *  the blank ones around it. Not a notice over it, nor what is written under it. None with no box in sight. */
export function fileirasDaCaixa(linhas: string[], programa: string | null): number[] {
  const caixa = ondeFica(linhas, programa);
  if (!caixa) return [];
  const vazia = (y: number) => linhas[y]?.trim() === "";
  let de = caixa.de - (programa === "codex" ? 0 : 1);
  if (vazia(de - 1) || (programa !== "codex" && ESFORCO.test(linhas[de - 1] ?? ""))) de--;
  return linhas.flatMap((l, y) => (y >= de && (y < caixa.ate || vazia(y) || (y === caixa.ate && REGUA.test(l))) ? [y] : []));
}

/** The first row of the box in the screen's texts: what is from there down does not roll. Their number with no box in
 *  sight. */
export const ondeComeca = (linhas: string[], programa: string | null): number =>
  fileirasDaCaixa(linhas, programa)[0] ?? linhas.length;

/** A row's text without what is dimmed, the suggestion in an empty box; with the cursor drawn over its first letter,
 *  that letter goes too. */
function semEsmaecido(term: Terminal, y: number): string {
  const b = term.buffer.active;
  const linha = b.getLine(b.baseY + y);
  let celula: IBufferCell | undefined;
  let texto = "";
  let sobOCursor = "";
  for (let x = 0; linha && x < linha.length; x++) {
    celula = linha.getCell(x, celula);
    if (!celula || celula.getWidth() === 0) continue;
    const letra = celula.getChars() || " ";
    if (celula.isDim()) {
      sobOCursor = "";
      continue;
    }
    texto += sobOCursor;
    sobOCursor = "";
    if (celula.isInverse()) sobOCursor = letra;
    else texto += letra;
  }
  return texto + sobOCursor;
}

export const linhasDaTela = (term: Terminal): string[] => {
  const b = term.buffer.active;
  return Array.from({ length: term.rows }, (_, y) => b.getLine(b.baseY + y)?.translateToString(true) ?? "");
};

/** What is in the box on the screen: "" when it is empty (a dimmed suggestion is not text), null with no box there. */
export function leCaixa(term: Terminal, programa: string | null): string | null {
  const linhas = linhasDaTela(term);
  const onde = ondeFica(linhas, programa);
  if (!onde) return null;
  const textos = linhas.slice(onde.de, onde.ate).map((_, i) => semEsmaecido(term, onde.de + i));
  textos[0] = textos[0].replace(/^[│ ]*[❯›»]/u, "");
  const texto = semAsQuebras(textos.map((l) => l.trim()), term.cols - MARGENS);
  // Its first lines above the room left: it has text, whatever is in sight of it.
  return programa !== "codex" && REGUA_CHEIA.test(linhas[onde.de - 1] ?? "") ? `…${texto}` : texto;
}

/** The columns of the tab the box leaves out of its text: the ❯ and the space after it, and two at the other side. */
const MARGENS = 4;
/** The rows as the text was written: a row that ends only because the next word did not fit goes on in the next one;
 *  one that is all a piece of a word larger than the row, with nothing in between. */
function semAsQuebras(linhas: string[], largura: number): string {
  let texto = linhas[0] ?? "";
  for (let i = 1; i < linhas.length; i++) {
    const palavra = linhas[i].split(" ", 1)[0].length;
    const quebrada = palavra > 0 && linhas[i - 1].length + 1 + palavra > largura;
    const pedaco = linhas[i - 1].length >= largura && !linhas[i - 1].includes(" ");
    texto += (quebrada ? (pedaco ? "" : " ") : "\n") + linhas[i];
  }
  return texto.trim();
}
