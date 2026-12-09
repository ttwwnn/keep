// How the terminals look on this phone (docs/android.md, "Aparência"): a theme of the computers' catalogue (Ghostty's,
// packages/ui/themes) or the phone's light or dark, and the font's size, which the pinch also changes. Kept on the
// phone; a change reaches the open terminals at once (`MUDOU`).

import { unpackTheme, xtermColors } from "@keep/ui/themes/ghostty";
import { FONTE, FONTE_MAX, FONTE_MIN } from "./teclas";
import { guarda } from "./preferencias";

/** The theme chosen, by its name in the catalogue; none is the phone's light or dark. */
export const TEMA = "keep.tema";
/** Said on the window when the theme or the font changed here. */
export const MUDOU = "keep-aparencia";
export const FONTE_PADRAO = 13;

let catalogo: Promise<Map<string, string>> | null = null;

/** The catalogue, read once, when a theme is first asked for. */
function le(): Promise<Map<string, string>> {
  catalogo ??= import("@keep/ui/themes/catalog.json").then(
    (m) => new Map(m.default.themes as [string, string][]),
    (e) => {
      catalogo = null;
      throw e;
    },
  );
  return catalogo;
}

export async function nomesDosTemas(): Promise<string[]> {
  return [...(await le()).keys()];
}

/** A theme's colours as xterm.js wears them; none for a name the catalogue does not have. */
export async function coresDoTema(nome: string) {
  const empacotado = (await le()).get(nome);
  const cores = empacotado === undefined ? undefined : unpackTheme(empacotado);
  return cores && xtermColors(cores);
}

export const temaEscolhido = () => localStorage.getItem(TEMA) ?? "";

export function escolheTema(nome: string) {
  guarda(TEMA, nome || null);
  window.dispatchEvent(new Event(MUDOU));
}

export const fonteAtual = () => Number(localStorage.getItem(FONTE)) || FONTE_PADRAO;

/** The font kept, and the open terminals told. */
export function guardaFonte(nova: number) {
  guarda(FONTE, String(nova));
  window.dispatchEvent(new Event(MUDOU));
}

/** The font one step bigger (`+1`) or smaller, within the pinch's bounds, or back to the default (`0`). */
export function mudaFonte(passo: -1 | 0 | 1): number {
  const nova = passo === 0 ? FONTE_PADRAO : Math.min(FONTE_MAX, Math.max(FONTE_MIN, fonteAtual() + passo));
  guardaFonte(nova);
  return nova;
}

/** The names a search keeps: every word of it in the name, case and accents aside. */
export function filtraTemas(nomes: readonly string[], busca: string): string[] {
  const sem = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const palavras = sem(busca).split(/\s+/).filter(Boolean);
  return nomes.filter((n) => palavras.every((p) => sem(n).includes(p)));
}
