// A question of the Claude or the Codex at the bottom of a tab (a permission, the folder's trust, a choice): its
// options, the one under the pointer, and the keys that answer it, for the buttons over the keys bar
// (docs/android.md). The same reading as the computer's (keep_ia::tela::situacao): options in a list, one under the
// pointer, and the question's hint below them.

/** An option, as the screen shows it: its text, without the number or the pointer. */
export interface Opcao {
  texto: string;
}

export interface Pergunta {
  /** The line over the options ("Do you want to proceed?"), when there is one. */
  titulo: string;
  opcoes: Opcao[];
  /** Which option the pointer is on. */
  ponteiro: number;
}

const PONTEIROS = ["❯", "›", "»"];
const DICAS = ["esc to cancel", "enter to confirm", "enter continue", "esc back", "enter to submit", "enter submit"];
/** How far up from the last line a question is looked for: a dialog sits at the bottom of the screen. */
const ALCANCE = 24;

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
 *  bottom. */
export function perguntaNaTela(linhas: string[]): Pergunta | null {
  const fim = linhas.map(semMoldura);
  while (fim.length > 0 && fim[fim.length - 1].trim() === "") fim.pop();
  const baixo = fim.slice(-ALCANCE);
  // The hint closes the question, at the very bottom: a question with output under it was answered already.
  let dica = -1;
  for (let i = baixo.length - 1; i >= Math.max(0, baixo.length - 2) && dica < 0; i--) {
    const t = baixo[i].toLowerCase();
    if (DICAS.some((d) => t.includes(d))) dica = i;
  }
  if (dica < 0) return null;
  // The options: the block of lines over the hint with the pointer in it, numbered in order when numbered.
  let i = dica - 1;
  while (i >= 0 && baixo[i].trim() === "") i--;
  const bloco: { ponteiro: boolean; texto: string; numero: number | null; recuo: number; coluna: number }[] = [];
  for (; i >= 0; i--) {
    const l = baixo[i];
    if (l.trim() === "") break;
    const o = opcao(l);
    if (!o) break;
    const n = /^\s*[❯›»]?\s*(\d{1,2})[.)]\s+/.exec(l);
    bloco.unshift({ ...o, numero: n ? Number(n[1]) : null, recuo: l.length - l.trimStart().length, coluna: n ? n[0].length : 0 });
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
  const opcoes = numeradas.length >= 2 ? numeradas : bloco;
  if (opcoes.length < 2 || opcoes.filter((o) => o.ponteiro).length !== 1) return null;
  if (numeradas.length >= 2 && numeradas.some((o, k) => o.numero !== k + 1)) return null;
  const primeira = bloco.indexOf(opcoes[0]);
  const inicio = i + 1 + primeira;
  let t = inicio - 1;
  while (t >= 0 && baixo[t].trim() === "") t--;
  const titulo = t >= 0 && !PONTEIROS.some((p) => baixo[t].trimStart().startsWith(p)) ? baixo[t].trim() : "";
  return { titulo, opcoes: opcoes.map((o) => ({ texto: o.texto })), ponteiro: opcoes.findIndex((o) => o.ponteiro) };
}

/** How long a question is on the screen before a tap answers it: the second tap of a double tap, meant for the
 *  question before, does not answer the one drawn right after it. */
export const RECENTE = 500;

/** The question the buttons show: when it was drawn, and whether a tap answered it already (its Enter sent, the
 *  screen not changed since). */
export class Vista {
  // Never a question's text ("null" or "{…}"): the next screen read is a new question, also with none on it.
  private texto = "";
  private desde = 0;
  private respondida = false;

  /** The screen read again, at `agora` (ms): true when the question on it changed. */
  muda(p: Pergunta | null, agora: number): boolean {
    const texto = JSON.stringify(p);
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
    if (JSON.stringify(p) !== this.texto || this.respondida || n < 0 || n >= p.opcoes.length) return false;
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
 *  it, as the screen shows it. A question that changed or went, a key with no tab to go to (`manda` false), or a
 *  pointer that does not get there gets no Enter: a line read as an option that is not one (an option without a
 *  number that wrapped) is never chosen, nor is the option next to it. True when the Enter went. Each key goes on its
 *  own: a program reading the keys as they come (Ink, in the Claude) may take two arrows in one read as one unknown
 *  key. */
export async function escolhe(
  p: Pergunta,
  n: number,
  tela: () => Pergunta | null,
  manda: (tecla: string) => boolean,
  seta: (s: "A" | "B") => string,
  espera: (ms: number) => Promise<void> = (ms) => new Promise((ok) => setTimeout(ok, ms)),
): Promise<boolean> {
  const mesma = (q: Pergunta | null): q is Pergunta =>
    q !== null && q.titulo === p.titulo && JSON.stringify(q.opcoes) === JSON.stringify(p.opcoes);
  let q: Pergunta | null = p;
  // At most an arrow for each option and the Enter: a pointer that never gets there does not go on forever.
  for (let passo = 0; passo <= p.opcoes.length; passo++) {
    if (!mesma(q)) return false;
    if (q.ponteiro === n) return manda("\r");
    const antes = q.ponteiro;
    if (!manda(seta(n > antes ? "B" : "A"))) return false;
    for (let vez = 0; vez < PRAZO / INTERVALO; vez++) {
      await espera(INTERVALO);
      q = tela();
      // Mid-drawing (erased, not yet drawn again), the screen may show no question for a moment: only a question on
      // it says where the pointer went.
      if (q !== null && (!mesma(q) || q.ponteiro !== antes)) break;
    }
    if (q === null || (mesma(q) && q.ponteiro === antes)) return false;
  }
  return false;
}
