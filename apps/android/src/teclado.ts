// Android's keyboard over the terminal. It writes in xterm.js's hidden field, and what it changed there goes to the tab
// as it lands: one DEL for each letter gone, then what is new. xterm.js 6 never sees those events: it sends the field's
// whole text when a change is not an addition at its end, and, of a composition, only what lies past where the field
// ended as it began. Gboard composes the word already written over again to put a suggestion in its place (Android's
// setComposingRegion): "hello" over "helo" sent one "o", and the tab got "heloo" (until 0.3.252).

import type { Terminal } from "@xterm/xterm";

const segmentos = new Intl.Segmenter();
/** The letters of a text as a person sees them, an emoji of several characters as one: a DEL takes one of these. */
const letras = (texto: string) => Array.from(segmentos.segment(texto), (s) => s.segment);

/** What takes the text the tab has from `antes` to `depois`: one DEL for each letter gone after the part both begin
 *  with, then what is new from there. The tab's cursor is at the end of the field's text. */
export function mudanca(antes: string, depois: string): { apaga: number; poe: string } {
  const a = letras(antes);
  const d = letras(depois);
  let comum = 0;
  while (comum < a.length && comum < d.length && a[comum] === d[comum]) comum++;
  return { apaga: a.length - comum, poe: d.slice(comum).join("") };
}

/** What a typed Enter sends in place of xterm.js's own "\r", or null for that one: in a tab with an AI, a new line in its
 *  box (ESC CR, the computer's Shift+Enter, apps/windows/src/keys.ts; the Claude and the Codex both read it so), the
 *  message going by the bar's Enviar. A question on the screen takes Enter as it is: the ESC could cancel it. */
export function trocaDoEnter(
  ev: Pick<KeyboardEvent, "type" | "keyCode">, programa: string | null, pergunta: () => boolean,
): string | null {
  return ev.type === "keydown" && ev.keyCode === 13 && programa !== null && !pergunta() ? "\x1b\r" : null;
}

/** Makes `term` (already open) send what the keyboard changes in its field. The field has to hold what is written just
 *  before the tab's cursor, for what the keyboard takes back from it to be what the tab has: the function returned
 *  empties it, for what changes the tab's line or moves its cursor by another way (the bar's keys). */
export function espelhaOTeclado(term: Terminal): () => void {
  const campo = term.textarea!;
  const caixa = term.element!;
  const esquece = () => {
    if (campo.value) campo.value = "";
  };
  // Captured around the field, before xterm.js's listeners on it.
  caixa.addEventListener("keydown", (e) => e.keyCode === 229 && e.stopPropagation(), true);
  for (const tipo of ["compositionstart", "compositionupdate", "compositionend"]) {
    caixa.addEventListener(tipo, (e) => e.stopPropagation(), true);
  }
  let antes = "";
  caixa.addEventListener("beforeinput", () => (antes = campo.value), true);
  // Backspace or Delete of a keyboard plugged in (or adb's) over the text chosen in the field by a long press
  // (terminal.tsx): the chosen text goes, from the tab too, not one letter. Gboard's own goes by the field, as above.
  caixa.addEventListener("keydown", (e) => {
    const tecla = (e as KeyboardEvent).keyCode;
    if ((tecla !== 8 && tecla !== 46) || campo.selectionStart === campo.selectionEnd) return;
    e.stopPropagation();
    e.preventDefault();
    const depois = campo.value.slice(0, campo.selectionStart) + campo.value.slice(campo.selectionEnd);
    const { apaga, poe } = mudanca(campo.value, depois);
    campo.value = antes = depois;
    term.input("\x7f".repeat(apaga) + poe);
  }, true);
  caixa.addEventListener("input", (e) => {
    e.stopPropagation();
    const { apaga, poe } = mudanca(antes, campo.value);
    antes = campo.value;
    if (apaga > 0 || poe !== "") term.input("\x7f".repeat(apaga) + poe);
  }, true);
  // The keys xterm.js sends itself leave the field as it was: a Backspace takes its last letter too.
  term.onKey(({ key }) => {
    if (key === "\x7f" && campo.value) campo.value = letras(campo.value).slice(0, -1).join("");
    else esquece();
  });
  // A key of a keyboard plugged in that xterm.js sends at its keypress (a space, a capital): not in the field too,
  // which would send it again.
  caixa.addEventListener("keypress", (e) => e.preventDefault(), true);
  // A tap that goes to the program as the mouse's may move its cursor.
  caixa.addEventListener("mousedown", () => term.modes.mouseTrackingMode !== "none" && esquece(), true);
  return esquece;
}
