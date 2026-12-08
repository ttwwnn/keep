// What reaches the terminal when Android's keyboard changes the text of xterm.js's hidden field by itself, outside a
// composition: a suggestion or a correction tapped, a word deleted, each key when the keyboard composes nothing.
// xterm.js 6 looks at that field a moment after the keyboard's key (keyCode 229) and sends only an addition at its
// end right; any other change went as the field's whole text (CompositionHelper._handleAnyTextareaChanges, still so in
// xterm.js's master), and the field keeps all that was typed since the last Enter: each suggestion tapped with Gboard
// pasted all of it again after what the tab had. A change landing after that moment was lost (xterm.js #6259).

import type { Terminal } from "@xterm/xterm";

/** What takes the text the terminal has from `antes` to `depois`: one DEL for each character gone after the part
 *  both begin with, then what is new from there. The keyboard writes where its cursor is, at the end of the field. */
export function mudanca(antes: string, depois: string): { apaga: number; poe: string } {
  const a = Array.from(antes);
  const d = Array.from(depois);
  let comum = 0;
  while (comum < a.length && comum < d.length && a[comum] === d[comum]) comum++;
  return { apaga: a.length - comum, poe: d.slice(comum).join("") };
}

/** The part of xterm.js's CompositionHelper this replaces, as xterm.js 6 names it (not public API: the tests read
 *  these names in the xterm.js the app ships). */
interface Ajudante {
  _textarea: HTMLTextAreaElement;
  _isComposing: boolean;
  /** What a composition ending right after this must not send again. */
  _dataAlreadySent: string;
  _coreService: { triggerDataEvent(dados: string, daPessoa?: boolean): void };
  _handleAnyTextareaChanges(): void;
}

/** Makes `term` (already open) send what the keyboard changed in its field, instead of the field's whole text.
 *  False when this xterm.js no longer has the part replaced: the terminal works as xterm.js has it. */
export function corrigeOTeclado(term: Terminal): boolean {
  const ajudante = (term as unknown as { _core?: { _compositionHelper?: Ajudante } })._core?._compositionHelper;
  const caixa = term.element;
  if (typeof ajudante?._handleAnyTextareaChanges !== "function" || !ajudante._textarea || !ajudante._coreService || !caixa) {
    console.warn("teclado: o xterm.js mudou por dentro; as sugestões do teclado podem repetir o texto na aba");
    return false;
  }
  const campo = ajudante._textarea;
  // The field when the keyboard's key came, while the change it brings is awaited.
  let antes: string | null = null;
  // `ultima`: the key's change has surely landed (its keyup, another key, the focus going): stop waiting for it.
  const olha = (ultima: boolean) => {
    if (antes === null) return;
    // A composition begun meanwhile sends its own text when it ends.
    if (ajudante._isComposing) return void (antes = null);
    const { apaga, poe } = mudanca(antes, campo.value);
    if (apaga === 0 && poe === "") {
      if (ultima) antes = null;
      return;
    }
    antes = null;
    ajudante._dataAlreadySent = poe;
    ajudante._coreService.triggerDataEvent("\x7f".repeat(apaga) + poe, true);
  };
  ajudante._handleAnyTextareaChanges = () => {
    // What an earlier key changed goes first: a suggestion comes as two keys, the word deleted and the new one put.
    olha(true);
    antes = campo.value;
    setTimeout(() => olha(false), 0);
  };
  // Chromium sends the key's keyup after its change. Another key, or the focus going, looks before xterm.js handles
  // them (capture, on the terminal around the field): an Enter or a blur empties the field.
  campo.addEventListener("keyup", (e) => e.keyCode === 229 && olha(true));
  caixa.addEventListener("keydown", (e) => e.keyCode !== 229 && olha(true), true);
  caixa.addEventListener("blur", () => olha(true), true);
  return true;
}
