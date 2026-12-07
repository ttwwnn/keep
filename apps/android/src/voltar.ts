// Android's back closes what is open over a screen (the text to copy over a tab) before it takes the screen off.
// What opens one puts an entry in the history, so the back the WebView makes (history.back) lands here first.

let fecha: (() => void) | null = null;

export const temSobreposta = () => fecha !== null;

export function voltaPilha<T>(pilha: T[], abaEscolhida: T | null, fechouSobreposta = false): T[] {
  if (abaEscolhida !== null) return [...pilha.slice(0, fechouSobreposta ? -1 : -2), abaEscolhida];
  if (fechouSobreposta) return pilha;
  return pilha.length > 1 ? pilha.slice(0, -1) : pilha;
}

/** How many screens on top of the stack go when the tab under them closed (`dela` says which are of it): those, in a
 *  row from the top, never the first screen. */
export function quantasSaem<T>(pilha: T[], dela: (t: T) => boolean): number {
  let n = 0;
  while (n < pilha.length - 1 && dela(pilha[pilha.length - 1 - n])) n++;
  return n;
}

/** False, and nothing done, while one is open: a second entry in the history would outlive the one back closing both
 *  (the Buscar key tapped again with the search bar open). */
export function abreSobreposta(f: () => void): boolean {
  if (fecha) return false;
  fecha = f;
  history.pushState(null, "");
  return true;
}

/** Called on every popstate: true when it closed one, and the screen stays. */
export function fechaSobreposta(): boolean {
  if (!fecha) return false;
  const f = fecha;
  fecha = null;
  f();
  return true;
}

/** Closes what is open over the screen as the back does, once the page has taken that back: what comes next (a
 *  screen pushed, another back) lands on the screen under it, not on the history entry it had. */
export function fechaSobrepostaAgora(): Promise<void> {
  if (!fecha) return Promise.resolve();
  return new Promise((ok) => {
    window.addEventListener("popstate", () => setTimeout(ok, 0), { once: true });
    history.back();
  });
}

/** The pane under what `dela` closes went with it open (the screen changed under it): its history entry goes too, by
 *  a back that closes nothing, so that no later back is spent on it. What another pane opened stays open (a pane
 *  that goes away while the one with the keyboard has its search bar open). */
export function esqueceSobreposta(dela: (() => void) | null) {
  if (dela === null || fecha !== dela) return;
  fecha = () => {};
  history.back();
}
