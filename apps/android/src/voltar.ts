// Android's back closes what is open over a screen (the text to copy over a tab) before it takes the screen off.
// What opens one puts an entry in the history, so the back the WebView makes (history.back) lands here first.

let fecha: (() => void) | null = null;

export const temSobreposta = () => fecha !== null;

export function voltaPilha<T>(pilha: T[], abaEscolhida: T | null, fechouSobreposta = false): T[] {
  if (abaEscolhida !== null) return [...pilha.slice(0, fechouSobreposta ? -1 : -2), abaEscolhida];
  if (fechouSobreposta) return pilha;
  return pilha.length > 1 ? pilha.slice(0, -1) : pilha;
}

export function abreSobreposta(f: () => void) {
  fecha = f;
  history.pushState(null, "");
}

/** Called on every popstate: true when it closed one, and the screen stays. */
export function fechaSobreposta(): boolean {
  if (!fecha) return false;
  const f = fecha;
  fecha = null;
  f();
  return true;
}

/** The screen under it went first: nothing left to close. */
export function esqueceSobreposta() {
  fecha = null;
}
