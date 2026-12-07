// A tab as the phone draws it: its split and the panes floating over it, from the list there (`keep ls --json`),
// by the same rules the computer's apps draw it (packages/ui/panes.ts).

import {
  FLOAT_MINIMIZED,
  FLOAT_SHOWN,
  SPLIT_DOWN,
  SPLIT_RIGHT,
  type Float,
  type PaneTree,
  buildTree,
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
