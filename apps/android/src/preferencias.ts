// The phone's preferences (the notifications' switch, the bar's keys, the font, the theme, each computer's order and
// folded workspaces): read in localStorage, at once, and each change also handed to the core, which writes it to a
// file before it answers (nucleo/src/preferencias.rs). Chromium writes localStorage to the disk in batches, seconds
// apart, and the process ends with the activity (docs/android.md): a change made just before the app was taken off
// the recents was lost. The file's are put back in localStorage before the page draws.

import { invoke } from "@tauri-apps/api/core";

/** The page's own keys: nothing else of localStorage is a preference. */
const NOSSA = /^keep\./;

/** A preference changed (null takes it out): in localStorage now, and on the disk a moment later. */
export function guarda(chave: string, valor: string | null): void {
  if (valor === null) localStorage.removeItem(chave);
  else localStorage.setItem(chave, valor);
  void invoke("prefere", { mudancas: [[chave, valor]] }).catch(() => {});
}

function nossas(): string[] {
  const chaves: string[] = [];
  for (let i = 0; i < localStorage.length; i++) {
    const chave = localStorage.key(i);
    if (chave !== null && NOSSA.test(chave)) chaves.push(chave);
  }
  return chaves;
}

/** The file's preferences in localStorage, before anything reads them: the file has the last change. With no file yet
 *  (an app updated from a version without it), what localStorage has goes into it. A core that does not answer
 *  leaves localStorage as it is. */
export async function carrega(): Promise<void> {
  let salvas: Record<string, string> | null;
  try {
    salvas = await invoke<Record<string, string> | null>("preferencias");
  } catch {
    return;
  }
  if (salvas === null) {
    const mudancas = nossas().map((chave) => [chave, localStorage.getItem(chave)]);
    if (mudancas.length > 0) await invoke("prefere", { mudancas }).catch(() => {});
    return;
  }
  for (const chave of nossas()) if (!Object.hasOwn(salvas, chave)) localStorage.removeItem(chave);
  for (const [chave, valor] of Object.entries(salvas)) if (NOSSA.test(chave)) localStorage.setItem(chave, valor);
}
