// A tab as the phone draws it: its split and the panes floating over it, from the list there (`keep ls --json`),
// by the same rules the computer's apps draw it (packages/ui/panes.ts).

import {
  FLOAT_MINIMIZED,
  FLOAT_SHOWN,
  HALF,
  SPLIT_DOWN,
  SPLIT_RIGHT,
  type Float,
  type PaneTree,
  buildTree,
  firstLeaf,
  grounded,
  leaves,
} from "@keep/ui/panes";
import type { Aba, Flutua } from "./api";
import { raiz } from "./operacoes";

export interface AbaDesenhada {
  /** The tab the panes belong to. */
  raiz: number;
  /** The split, the floating panes left out. */
  arvore: PaneTree;
  /** Over the split, and put away as capsules at the tab's foot. */
  flutuantes: Aba[];
  guardados: Aba[];
  /** Every pane: the split's in the order the tree lists them, then the floating ones, then the ones put away. */
  todos: Aba[];
}

/** The daemon's frame of a pane that floats. */
export function quadroDe(f: Flutua): Float {
  const [x, y, w, h] = f.quadro;
  return { mode: f.modo === "guardado" ? FLOAT_MINIMIZED : FLOAT_SHOWN, x, y, w, h };
}

/** The tab `painel` is a pane of, among the live tabs and panes of its workspace; null when the list does not have
 *  it (a tab opened from a notification before the list came). */
export function abaDesenhada(doWorkspace: Aba[], painel: number): AbaDesenhada | null {
  const vivas = doWorkspace.filter((a) => !a.acabou);
  if (!vivas.some((a) => a.id === painel)) return null;
  const r = raiz(vivas, painel);
  const membros = vivas.filter((a) => a.id !== r && raiz(vivas, a.id) === r);
  const floats = new Map(
    [...vivas.filter((a) => a.id === r), ...membros].filter((a) => a.flutua).map((a) => [a.id, quadroDe(a.flutua!)] as const),
  );
  const desenho = grounded(
    r,
    membros.map((a) => ({
      tab: a.id,
      splitOf: a.painel_de ?? r,
      splitDir: a.direcao === "abaixo" ? SPLIT_DOWN : SPLIT_RIGHT,
    })),
    floats,
  );
  const arvore = buildTree(desenho.root, desenho.panes);
  const porId = new Map(vivas.map((a) => [a.id, a]));
  const de = (ids: number[]) => ids.map((id) => porId.get(id)).filter((a): a is Aba => a !== undefined);
  const flutuantes = de(desenho.floating);
  const guardados = de(desenho.minimized);
  return { raiz: r, arvore, flutuantes, guardados, todos: [...de(leaves(arvore)), ...flutuantes, ...guardados] };
}

/** On a phone, the pane of the split drawn under the floating ones: the one with the keyboard when it is in the split,
 *  else the one of the split it was on last (`antes`), else the split's first. */
export function baseNoCelular(desenho: AbaDesenhada, focado: number, antes: number | null): number {
  const daDivisao = leaves(desenho.arvore);
  if (daDivisao.includes(focado)) return focado;
  if (antes !== null && daDivisao.includes(antes)) return antes;
  return firstLeaf(desenho.arvore);
}

/** A length on the tab's area: a share of its side plus pixels (what the dividers take). */
export interface Medida {
  f: number;
  px: number;
}
/** Where a pane or a divider stands on the tab's area. */
export interface Quadro {
  x: Medida;
  y: Medida;
  w: Medida;
  h: Medida;
}
export interface Divisoria {
  chave: string;
  /** Between panes side by side. */
  vertical: boolean;
  quadro: Quadro;
  /** The split it divides. */
  dentro: Quadro;
}

/** A divider's thickness, as the finger takes it. */
export const DIVISORIA = 12;
export const TUDO: Quadro = { x: { f: 0, px: 0 }, y: { f: 0, px: 0 }, w: { f: 1, px: 0 }, h: { f: 1, px: 0 } };

/** What a divider is known by: the panes at the head of its two sides (packages/ui/panes.ts, as splits.ts). */
export const chaveDaDivisao = (no: Extract<PaneTree, { kind: "split" }>) =>
  `${no.vertical ? "v" : "h"}${firstLeaf(no.first)}-${firstLeaf(no.second)}`;

/** Where each pane of the split and each divider stand, every divider at its share (`partes`, by `chaveDaDivisao`;
 *  half when it has none): the near side gets its share less half the divider, the far side the rest. All of them
 *  laid side by side in one place, so that a change of shape moves a pane's terminal and never makes it again. */
export function dispoe(arvore: PaneTree, partes: Record<string, number>): { paineis: Map<number, Quadro>; divisorias: Divisoria[] } {
  const paineis = new Map<number, Quadro>();
  const divisorias: Divisoria[] = [];
  const em = (n: PaneTree, q: Quadro) => {
    if (n.kind === "leaf") {
      paineis.set(n.id, q);
      return;
    }
    const chave = chaveDaDivisao(n);
    const parte = partes[chave] ?? HALF;
    const pos = n.vertical ? "x" : "y";
    const lado = n.vertical ? "w" : "h";
    const perto = { f: q[lado].f * parte, px: q[lado].px * parte - DIVISORIA / 2 };
    const meio = { f: q[pos].f + perto.f, px: q[pos].px + perto.px };
    em(n.first, { ...q, [lado]: perto });
    divisorias.push({ chave, vertical: n.vertical, quadro: { ...q, [pos]: meio, [lado]: { f: 0, px: DIVISORIA } }, dentro: q });
    em(n.second, {
      ...q,
      [pos]: { f: meio.f, px: meio.px + DIVISORIA },
      [lado]: { f: q[lado].f - perto.f, px: q[lado].px - perto.px - DIVISORIA },
    });
  };
  em(arvore, TUDO);
  return { paineis, divisorias };
}
