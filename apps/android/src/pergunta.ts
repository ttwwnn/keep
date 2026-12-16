// A question of the Claude or the Codex at the bottom of a tab (a permission, the folder's trust, a choice): its
// options, the one under the pointer, and the keys that answer it, for the buttons over the keys bar
// (docs/android.md). The same reading as the computer's (keep_ia::tela::situacao): options in a list, one under the
// pointer, and the question's hint below them. And the wait a tab only declared, with no question on its screen.

import type { Espera } from "./api";

/** An option, as the screen shows it: its text, without the number or the pointer. */
export interface Opcao {
  texto: string;
}

export interface Pergunta {
  /** The line over the options ("Do you want to proceed?"), when there is one. */
  titulo: string;
  /** The letters over the title, up to the rule or the box's edge over the dialog (the Claude draws one) or up to the
   *  top of the lines read: the command or the file asked about, and its description. Two questions alike for two
   *  commands are two questions, and the conversation over the dialog, which goes on under a question, does not make
   *  it another one. Only the letters, in one line: a countdown over the question, a spinner's frames, or a line
   *  wrapped at another word on a narrow screen do not make it another one either. */
  contexto: string;
  opcoes: Opcao[];
  /** Which option the pointer is on. */
  ponteiro: number;
}

const PONTEIROS = ["❯", "›", "»"];
const DICAS = ["esc to cancel", "enter to confirm", "enter continue", "esc back", "enter to submit", "enter submit"];
/** How far up from the last line a question is looked for: a dialog sits at the bottom of the screen. Also how many
 *  lines of the history over the screen the terminal hands with it (perguntaNaTela). */
export const ALCANCE = 24;

/** What the Claude Code 2.1.348 draws under the hint of its trust in the folder on a screen too short for the whole
 *  question: the folder it asks about, in one line, cut in the middle. */
const PASTA = /^\s*Folder: \S/;

/** Whether a line is the question's hint ("Esc to cancel", "Enter to confirm · Esc to cancel"). */
const ehDica = (l: string) => DICAS.some((d) => l.toLowerCase().includes(d));

/** How many of the last lines are the question's hint: 1, the last one; 2, a hint the program wrapped on a narrow
 *  screen, with a piece of it on each ("Enter to confirm · Esc to" / "cancel"); 0, none. A hint whole on the line
 *  over the last is not one: what is under it came after the question. */
function linhasDaDica(baixo: string[]): number {
  const [antes, ultima] = baixo.slice(-2).map((l) => l.trim().toLowerCase());
  if (ultima === undefined) return ehDica(antes) ? 1 : 0;
  if (DICAS.some((d) => !antes.includes(d) && !ultima.includes(d) && `${antes} ${ultima}`.includes(d))) return 2;
  return ehDica(ultima) ? 1 : 0;
}

/** A rule or a box's edge over a dialog ("────", "╭────╮"): what the letters over the title stop at. */
const ehRegua = (l: string) => /[─━═]/.test(l) && /^[\s─━═╭╮╰╯┌┐└┘┏┓┗┛╔╗╚╝]+$/.test(l);

/** A line without the box drawn around it ("│ … │"). */
function semMoldura(l: string): string {
  return l.replace(/^\s*[│┃|]\s?/, "").replace(/\s*[│┃|]\s*$/, "").trimEnd();
}

/** An option line: the pointer, if it is on it, a number ("1." or "1)") or none, and the text. */
function opcao(l: string): { ponteiro: boolean; texto: string } | null {
  const m = /^\s*([❯›»])?\s*(?:(\d{1,2})[.)]\s+)?(\S.*)$/.exec(l);
  if (!m) return null;
  return { ponteiro: m[1] !== undefined, texto: m[3].trim() };
}

/** The question at the bottom of the screen, or null when there is none: from the screen's lines, the last one at the
 *  bottom, and the ALCANCE lines of the history over them (`historia`, the last one just over the screen). The
 *  question is read in both, as one: a screen made shorter (by the keyboard) scrolls the top of the question and the
 *  lines over it into the history, and the question stays the same. Its hint has to be
 *  on the screen: a blank screen has none, also with one in the history. With the screen's width (`colunas`), an
 *  option without a number that wrapped on a narrow screen is one option, not two. */
export function perguntaNaTela(linhas: string[], historia: string[] = [], colunas?: number): Pergunta | null {
  const fim = [...historia, ...linhas].map(semMoldura);
  while (fim.length > historia.length && fim[fim.length - 1].trim() === "") fim.pop();
  const pasta = PASTA.test(fim[fim.length - 1] ?? "") ? fim.pop()!.trim() : "";
  if (fim.length <= historia.length) return null;
  const baixo = fim.slice(-ALCANCE);
  // The hint closes the question, on the screen's last line (a hint of two lines, on the last two): a question with
  // anything under it was answered already, as one the Claude left on the screen under the shell's prompt.
  const dica = linhasDaDica(baixo);
  if (dica === 0) return null;
  // The options: the block of lines over the hint with the pointer in it, numbered in order when numbered.
  let i = baixo.length - 1 - dica;
  while (i >= 0 && (baixo[i].trim() === "" || ehDica(baixo[i]))) i--;
  const bloco: { ponteiro: boolean; texto: string; numero: number | null; recuo: number; coluna: number; largura: number }[] = [];
  for (; i >= 0; i--) {
    const l = baixo[i];
    if (l.trim() === "") break;
    const o = opcao(l);
    if (!o) break;
    const n = /^\s*[❯›»]?\s*(\d{1,2})[.)]\s+/.exec(l);
    const recuo = l.length - l.trimStart().length;
    // Where its text starts: after the number, or after the pointer, or after the indent.
    const coluna = n ? n[0].length : o.ponteiro ? (/^\s*[❯›»]\s*/.exec(l)?.[0].length ?? recuo) : recuo;
    bloco.unshift({ ...o, numero: n ? Number(n[1]) : null, recuo, coluna, largura: [...l].length });
  }
  const numeradas = bloco.filter((o) => o.numero !== null);
  // Numbered, the options are the numbered lines, and a long one that wrapped on a narrow screen goes on in the lines
  // under it indented to its text; else every line.
  if (numeradas.length >= 2) {
    for (let k = 0; k < bloco.length; k++) {
      const o = bloco[k];
      if (o.numero === null) continue;
      for (let j = k + 1; j < bloco.length && bloco[j].numero === null && !bloco[j].ponteiro && bloco[j].recuo >= o.coluna; j++) {
        o.texto += ` ${bloco[j].texto}`;
      }
    }
  }
  let opcoes = numeradas;
  if (numeradas.length < 2) {
    // Without numbers, the options are the lines next to the pointer's whose text starts where its text does: a title
    // stuck over them, or the box drawn around them, is not one. One pointer only, in the whole block.
    const k = bloco.findIndex((o) => o.ponteiro);
    if (k < 0 || bloco.filter((o) => o.ponteiro).length !== 1) return null;
    let de = k;
    let ate = k;
    while (de > 0 && bloco[de - 1].recuo === bloco[k].coluna) de--;
    while (ate < bloco.length - 1 && bloco[ate + 1].recuo === bloco[k].coluna) ate++;
    opcoes = bloco.slice(de, ate + 1);
    // A line that is the option over it, wrapped: the first word of it did not fit at the end of that line (the Claude
    // leaves the screen's last column empty: its trust in the folder, 27 letters, fits in 28 columns, not in 27), and
    // it does not start as an option does, with a capital. A long last line of an option does not take the next one.
    if (colunas !== undefined) {
      const juntas: typeof opcoes = [];
      opcoes.forEach((o, j) => {
        const palavra = [...o.texto.split(/\s/)[0]].length;
        const quebrou = j > 0 && !o.ponteiro && !/^\p{Lu}/u.test(o.texto) && opcoes[j - 1].largura + 1 + palavra >= colunas;
        if (quebrou) juntas[juntas.length - 1].texto += ` ${o.texto}`;
        else juntas.push(o);
      });
      opcoes = juntas;
    }
  }
  if (opcoes.length < 2 || opcoes.filter((o) => o.ponteiro).length !== 1) return null;
  if (numeradas.length >= 2 && numeradas.some((o, k) => o.numero !== k + 1)) return null;
  const primeira = bloco.indexOf(opcoes[0]);
  const inicio = i + 1 + primeira;
  let t = inicio - 1;
  while (t >= 0 && baixo[t].trim() === "") t--;
  const acima = t >= 0 && !ehRegua(baixo[t]) && !PONTEIROS.some((p) => baixo[t].trimStart().startsWith(p)) ? baixo[t].trim() : "";
  const titulo = pasta || acima;
  let contexto = "";
  for (let c = acima && !pasta ? t - 1 : t; c >= 0 && !ehRegua(baixo[c]); c--) {
    const letras = baixo[c].replace(/[^\p{L}\s]/gu, " ").replace(/\s+/g, " ").trim();
    if (letras) contexto = contexto ? `${letras} ${contexto}` : letras;
  }
  return {
    titulo,
    contexto,
    opcoes: opcoes.map((o) => ({ texto: o.texto })),
    ponteiro: opcoes.findIndex((o) => o.ponteiro),
  };
}

/** With no question read on these lines: whether it is the trust in the folder on a screen too short for its options
 *  (under 10 rows), where the Claude draws only the one under the pointer. */
export function faltaAltura(linhas: string[]): boolean {
  const cheias = linhas.filter((l) => l.trim() !== "");
  return PASTA.test(cheias.pop() ?? "") && cheias.slice(-2).some(ehDica);
}

/** The wait a tab declared (`keep estado --nivel bloqueado`), as the sheet shows it. */
export interface Declarada {
  texto: string;
  desde: number;
  mensagem: string | null;
  /** Why an answer does not go now: answered already, or what the computer says of the tab. */
  recusa: string | null;
}

/** The wait the sheet shows after another reading: the one the tab declares now; or the one it showed, answered on the
 *  computer meanwhile; null when there never was one. A reading that failed (`lida` null) changes nothing. */
export function declaradaLida(antes: Declarada | null, lida: Espera | null): Declarada | null {
  if (lida === null) return antes;
  if (lida.espera === null) return antes && { ...antes, recusa: "Esta pergunta já foi respondida: nada será enviado." };
  return { ...lida.espera, mensagem: lida.mensagem, recusa: lida.impede && `Não dá para enviar agora: ${lida.impede}.` };
}

/** How long a question is on the screen before a tap answers it: the second tap of a double tap, meant for the
 *  question before, does not answer the one drawn right after it. */
export const RECENTE = 500;

/** What tells a question from another: all of it but the pointer, which the person and the arrows move. */
const identidade = (p: Pergunta | null) => (p === null ? "null" : JSON.stringify([p.titulo, p.contexto, p.opcoes]));

/** The question the buttons show: when it was drawn, and whether a tap answered it already (its Enter sent, the
 *  screen not changed since). The pointer moved, by the person or by the arrows, is the same question: a tap right
 *  after it is not held, and an answered one stays answered. */
export class Vista {
  // Never a question's identity ("null" or "[…]"): the next screen read is a new question, also with none on it.
  private texto = "";
  private desde = 0;
  private respondida = false;

  /** The screen read again, at `agora` (ms): true when the question on it changed. */
  muda(p: Pergunta | null, agora: number): boolean {
    const texto = identidade(p);
    if (texto === this.texto) return false;
    this.texto = texto;
    this.desde = agora;
    this.respondida = false;
    return true;
  }

  /** The screen drawn again from the start (the tab attached again, after a drop): what is on it next is new, and an
   *  Enter that may have got lost does not hold the buttons. */
  esquece(): void {
    this.texto = "";
  }

  /** Whether a tap on option `n` answers `p`, the question on the screen now: the one the buttons show, there for a
   *  moment, and not answered yet. */
  responde(p: Pergunta, n: number, agora: number): boolean {
    if (identidade(p) !== this.texto || this.respondida || n < 0 || n >= p.opcoes.length) return false;
    return agora - this.desde >= RECENTE;
  }

  /** The Enter went: the question on the screen is answered, until the screen changes (a slow connection, where a
   *  second tap would send the keys again). */
  respondeu(): void {
    this.respondida = true;
  }
}

/** How long the screen has to show an arrow (the pointer moved) before the choosing stops, and how often it is read
 *  meanwhile. */
const PRAZO = 2000;
const INTERVALO = 50;

/** Chooses option `n` of `p`, the question the buttons show, as a person would with the keys: one arrow at a time
 *  toward it, each only after the screen shows the one before (the pointer moved), and Enter only with the pointer on
 *  it, as the screen shows it. A question that changed or went (also for one alike, for another command), a key with
 *  no tab to go to (`manda` false), or a pointer that does not get there gets no Enter: a line read as an option that
 *  is not one (an option without a number that wrapped) is never chosen, nor is the option next to it. True when the
 *  Enter went. Each key goes on its own: a program reading the keys as they come (Ink, in the Claude) may take two
 *  arrows in one read as one unknown key. The screen may be read, and the keys sent, far away (from the list, by the
 *  computer's `keep`): `tela` and `manda` may take their time. */
export async function escolhe(
  p: Pergunta,
  n: number,
  tela: () => Pergunta | null | Promise<Pergunta | null>,
  manda: (tecla: string) => boolean | Promise<boolean>,
  seta: (s: "A" | "B") => string,
  espera: (ms: number) => Promise<void> = (ms) => new Promise((ok) => setTimeout(ok, ms)),
): Promise<boolean> {
  const mesma = (q: Pergunta | null): q is Pergunta => q !== null && identidade(q) === identidade(p);
  let q: Pergunta | null = p;
  // At most an arrow for each option and the Enter: a pointer that never gets there does not go on forever.
  for (let passo = 0; passo <= p.opcoes.length; passo++) {
    if (!mesma(q)) return false;
    if (q.ponteiro === n) return manda("\r");
    const antes = q.ponteiro;
    if (!(await manda(seta(n > antes ? "B" : "A")))) return false;
    for (let vez = 0; vez < PRAZO / INTERVALO; vez++) {
      await espera(INTERVALO);
      q = await tela();
      // Mid-drawing (erased, not yet drawn again), the screen may show no question for a moment: only a question on
      // it says where the pointer went.
      if (q !== null && (!mesma(q) || q.ponteiro !== antes)) break;
    }
    if (q === null || (mesma(q) && q.ponteiro === antes)) return false;
  }
  return false;
}
