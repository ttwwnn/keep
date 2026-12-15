// The conversation pieced together while a finger chooses text in a program that rolls its own screen (the Claude Code
// and the Codex draw in the alternate screen, which has no history): each screen that comes after a turn of the wheel
// is laid over the rows known so far where the two agree, and what is new goes in before or after them, no row twice
// and none missing. The program moves as many rows as it wants for a turn (a burst goes faster), so only the rows say
// how far it went.

import type { Row } from "@keep/ui/copyMode";

/** The rows nearest the view's edges that may not be the conversation's: the Claude Code pins the person's message on
 *  the first, and lays "Jump to bottom" and a notice over the last two. */
const NO_ALTO = 1;
const NO_PE = 2;

const texto = (r: Row) => r.cells.join("").trimEnd();

export class Costura {
  /** The first known row on the screen. */
  topo = 0;
  /** How many rows of the screen roll: the rest, at its foot, is the program's box and its notices. */
  altura: number;
  /** The wheel brought nothing more that way: the conversation's start (-1) or its end (1). */
  readonly acabou: Record<-1 | 1, boolean> = { [-1]: false, 1: false };
  private textos: string[];
  /** How far from the view's nearest edge each row was when it was read: what lay over it there is gone once it is
   *  read further in. */
  private fundo: number[];
  private tela: string[] | null = null;

  /** `linhas`: the rows on the screen when the choosing began, kept up to date here (the copy mode's own); `pe`: the
   *  first row of the program's box in a screen's texts, or their number with no box in sight. */
  constructor(readonly linhas: Row[], private readonly pe: (textos: string[]) => number) {
    this.altura = pe(linhas.map(texto));
    linhas.length = this.altura;
    this.textos = linhas.map(texto);
    this.fundo = linhas.map((_, i) => Math.min(i, this.altura - 1 - i));
  }

  /** The first and the last known rows a finger can choose now: the ones in view that are surely the conversation's. */
  get alcance(): [number, number] {
    const primeira = this.topo + (this.acabou[-1] ? 0 : NO_ALTO);
    return [primeira, Math.max(primeira, this.topo + this.altura - 1 - (this.acabou[1] ? 0 : NO_PE))];
  }

  /** Where the screen's first row falls among the known ones: the place where most rows agree, the nearest one for a
   *  text that repeats itself; null where they do not. A frame half drawn agrees in part: not taken, unless `assim`. */
  private lugar(textos: string[], altura: number, assim: boolean): number | null {
    let melhor: { t: number; iguais: number } | null = null;
    for (let t = 1 - altura; t < this.textos.length; t++) {
      let iguais = 0;
      let outras = 0;
      for (let i = Math.max(0, -t); i < altura && t + i < this.textos.length; i++) {
        if (textos[i] !== this.textos[t + i]) outras++;
        else if (textos[i] !== "") iguais++;
      }
      const folga = assim ? Math.max(NO_ALTO + NO_PE, (iguais + outras) / 4) : NO_ALTO + NO_PE;
      if (iguais < 3 || outras > folga) continue;
      const perto = Math.abs(t - this.topo) < Math.abs((melhor?.t ?? Infinity) - this.topo);
      if (!melhor || iguais > melhor.iguais || (iguais === melhor.iguais && perto)) melhor = { t, iguais };
    }
    return melhor?.t ?? null;
  }

  /** The screen as it is now: how many rows went in before the known ones and how many the view moved (up, negative);
   *  null for one that does not fit them, or not yet. */
  le(novas: Row[], assim = false): { antes: number; andou: number } | null {
    const textos = novas.map(texto);
    let altura = this.pe(textos);
    const t = this.lugar(textos, altura, assim);
    if (t === null) return null;
    const andou = t - this.topo;
    // What stood still at the foot while the rest moved is the program's, also with no box found there.
    if (this.tela && this.tela.length === textos.length && andou !== 0) {
      let parado = textos.length;
      while (parado > 1 && textos[parado - 1] === this.tela[parado - 1]) parado--;
      altura = Math.min(altura, parado);
    }
    const antes = Math.max(0, -t);
    if (antes > 0) {
      this.linhas.unshift(...novas.slice(0, antes));
      this.textos.unshift(...textos.slice(0, antes));
      this.fundo.unshift(...Array<number>(antes).fill(-1));
    }
    this.topo = t + antes;
    this.altura = altura;
    for (let i = 0; i < altura; i++) {
      const p = this.topo + i;
      const fundo = Math.min(i, altura - 1 - i);
      if (p < this.linhas.length && fundo <= this.fundo[p]) continue;
      this.linhas[p] = novas[i];
      this.textos[p] = textos[i];
      this.fundo[p] = fundo;
    }
    this.tela = textos;
    if (andou !== 0) this.acabou[-1] = this.acabou[1] = false;
    return { antes, andou };
  }
}
