// A keyboard plugged into the phone (docs/android.md, "Atalhos"): the palette's commands on the keys the Windows app
// gives them by default, read from the same table the Mac, the core and the Windows app are held to
// (packages/ui/atalhos.cases.json), for the commands the phone has; and its fixed ones: the palette on
// Ctrl+Shift+Alt+P and renaming on F2. A key is a place on the keyboard (`code`), as on Windows.

import cases from "@keep/ui/atalhos.cases.json";
import type { Comando } from "./paleta";

export type Atalho = Comando | "paleta" | "fonte-maior" | "fonte-menor";

/** The Windows app's commands the phone has, by the phone's name. */
const DO_WINDOWS: Record<string, Atalho> = {
  splitRight: "dividir-direita",
  splitDown: "dividir-abaixo",
  toggleFloat: "flutuar",
  minimizeFloat: "guardar",
  copyMode: "modo-de-copia",
  focusBack: "voltar",
  focusForward: "avancar",
  newTab: "nova-aba",
  newWorkspace: "novo-workspace",
  reopenClosedTab: "reabrir",
  settings: "aparencia",
  fontBigger: "fonte-maior",
  fontSmaller: "fonte-menor",
};

const SIMBOLOS: Record<string, string> = {
  "[": "BracketLeft", "]": "BracketRight", "=": "Equal", "-": "Minus", ",": "Comma", ".": "Period", "/": "Slash",
  ";": "Semicolon", "'": "Quote", "`": "Backquote", "\\": "Backslash", enter: "Enter", tab: "Tab", esc: "Escape",
  space: "Space",
};

interface Tecla {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  code: string;
}

/** A key as the table writes it ("ctrl+alt+[", "f11"), as the place it is; none for one the phone does not read. */
export function tecla(texto: string): Tecla | null {
  const partes = texto.toLowerCase().split("+");
  const nome = partes.pop() ?? "";
  const code = /^[a-z]$/.test(nome) ? `Key${nome.toUpperCase()}` : /^[0-9]$/.test(nome) ? `Digit${nome}`
    : /^f([1-9]|1[0-2])$/.test(nome) ? nome.toUpperCase() : SIMBOLOS[nome];
  if (!code || partes.some((p) => !["ctrl", "alt", "shift"].includes(p))) return null;
  return { ctrl: partes.includes("ctrl"), alt: partes.includes("alt"), shift: partes.includes("shift"), code };
}

const TECLAS: [Tecla, Atalho][] = [
  ...Object.entries(cases.comandos.windows as Record<string, string>).flatMap(([id, texto]): [Tecla, Atalho][] => {
    const t = texto ? tecla(texto) : null;
    return t && DO_WINDOWS[id] ? [[t, DO_WINDOWS[id]]] : [];
  }),
  [{ ctrl: true, alt: true, shift: true, code: "KeyP" }, "paleta"],
  [{ ctrl: false, alt: false, shift: false, code: "F2" }, "renomear"],
];

/** The command a keypress is, or none (then it goes to the terminal). */
export function atalhoDe(e: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): Atalho | null {
  if (e.metaKey) return null;
  const achada = TECLAS.find(([t]) => t.code === e.code && t.ctrl === e.ctrlKey && t.alt === e.altKey && t.shift === e.shiftKey);
  return achada?.[1] ?? null;
}
