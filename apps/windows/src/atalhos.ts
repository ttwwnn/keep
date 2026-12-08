// The keys the person gives the palette's commands (docs/atalhos.md): a key
// in text, read and written as the Mac app and the core (`keep lua conferir`)
// read it; the keys no command may take, and why; how a key is drawn; which
// key a keypress is; and the file atalhos.json, read into a layer over the
// defaults and written back with one entry changed.
//
// The defaults and the keys refused by name are the cases' own table
// (atalhos.cases.json), which the other two readers are held to as well; the
// rules beside them are here. Windows' keys are places on the keyboard named
// as on a US one, matched on `code` as all of keys.ts is, so a key means the
// same on an ABNT2 layout; on a Mac, where the app is only developed, ⌘
// stands in for Ctrl, as it does there.

import cases from "@keep/ui/atalhos.cases.json";
import type { CommandId } from "./commands";
import { COMMAND_OF, shortcut, typedWithAltGr, type Chord, type KeyLike } from "./keys";

/** The key each command has when nobody chose one ("" for none): every command the person may give a key to. */
export const DEFAULT_KEYS: Readonly<Record<string, string>> = cases.comandos.windows;

/** Whether the person may give the command a key: the drop-down window's is not, since the system holds it (Settings choose it). */
export const rebindable = (id: string): boolean => Object.hasOwn(DEFAULT_KEYS, id);

// ------------------------------------------------------------------ a key in text

export type ReadError = "sem-tecla" | "modificador" | "repetido" | "tecla";

export const READ_ERRORS: Readonly<Record<ReadError, string>> = {
  "sem-tecla": "falta a tecla depois dos modificadores",
  modificador: "antes da tecla só vão cmd, ctrl, alt (opt) e shift",
  repetido: "um modificador repetido",
  tecla: "não é uma tecla da lista (a–z, 0–9, símbolos, enter, tab, esc, setas, f1–f12…)",
};

/** The modifiers, in the order a key is written: ctrl+alt+shift+cmd+key. */
const MODIFIERS = ["ctrl", "alt", "shift", "cmd"] as const;
const MODIFIER_AT = new Map<string, number>([
  ["ctrl", 0],
  ["alt", 1],
  ["opt", 1],
  ["option", 1],
  ["shift", 2],
  ["cmd", 3],
]);
const NAMED = new Set(["plus", "enter", "tab", "esc", "space", "backspace", "delete", "up", "down", "left", "right", "home", "end", "pageup", "pagedown"]);

const isFunctionKey = (key: string) => /^f(?:[1-9]|1[0-2])$/.test(key);
const isKey = (key: string) => (key.length === 1 ? /^[a-z0-9]$/.test(key) || "[];',./\\-=`".includes(key) : NAMED.has(key) || isFunctionKey(key));

/** A key as written by a person — any case, modifiers in any order — as the apps write it, or what is wrong with it. "" is no key. */
export function readKey(text: string): { key: string } | { error: ReadError } {
  const trimmed = text.trim().toLowerCase();
  if (trimmed === "") return { key: "" };
  let parts = trimmed.split("+").map((p) => p.trim());
  // `ctrl++` is the plus key.
  if (parts.length >= 3 && parts.at(-1) === "" && parts.at(-2) === "") parts = [...parts.slice(0, -2), "plus"];
  const last = parts.pop() ?? "";
  if (last === "" || MODIFIER_AT.has(last)) return { error: "sem-tecla" };
  const has = [false, false, false, false];
  for (const part of parts) {
    const at = MODIFIER_AT.get(part);
    if (at === undefined) return { error: "modificador" };
    if (has[at]) return { error: "repetido" };
    has[at] = true;
  }
  const key = last === "return" ? "enter" : last === "escape" ? "esc" : last;
  if (!isKey(key)) return { error: "tecla" };
  return { key: [...MODIFIERS.filter((_, i) => has[i]), key].join("+") };
}

// ------------------------------------------------------------------ what cannot be taken

export type Refusal = "terminal" | "sistema" | "keep" | "desligada";

export const REFUSALS: Readonly<Record<Refusal, string>> = {
  terminal: "é do programa do terminal: no Windows todo atalho leva o Ctrl, e o Ctrl sozinho só com F1–F12",
  sistema: "é do sistema",
  keep: "é do Keep e não muda",
  desligada: "está desligada de propósito",
};

const listed = (por: Refusal) =>
  new Set(cases.recusas.filter((r) => r.plataforma === "windows" && r.por === por).map((r) => r.tecla));
const SYSTEM = listed("sistema");
const KEEPS = listed("keep");

/**
 * Why a key (as `readKey` writes it) cannot be a command's, asked in the order
 * the apps ask (desligada, sistema, keep, terminal), or null when it can. The
 * Windows key, and what the system or the Keep keeps by name, are refused
 * first; then what is the program's in the terminal: a key without Ctrl, and
 * Ctrl on its own with anything but F1–F12.
 */
export function refusal(key: string): Refusal | null {
  if (key === "") return null;
  const mods = key.split("+");
  const last = mods.pop()!;
  if (mods.includes("cmd") || SYSTEM.has(key)) return "sistema";
  if (KEEPS.has(key)) return "keep";
  if (!mods.includes("ctrl") || (mods.length === 1 && !isFunctionKey(last))) return "terminal";
  return null;
}

// ------------------------------------------------------------------ drawn

const CAPS = new Map([
  ["plus", "+"],
  ["-", "−"],
  ["enter", "Enter"],
  ["tab", "Tab"],
  ["esc", "Esc"],
  ["space", "Espaço"],
  ["backspace", "Backspace"],
  ["delete", "Delete"],
  ["up", "↑"],
  ["down", "↓"],
  ["left", "←"],
  ["right", "→"],
  ["home", "Home"],
  ["end", "End"],
  ["pageup", "PageUp"],
  ["pagedown", "PageDown"],
]);

/** A key as the caps it is drawn with, in Windows' order (Ctrl, Shift, Alt, key); none for no key. */
export function keyCaps(key: string): string[] {
  if (key === "") return [];
  const mods = key.split("+");
  const last = mods.pop()!;
  const named = (
    [
      ["ctrl", "Ctrl"],
      ["shift", "Shift"],
      ["alt", "Alt"],
      ["cmd", "Win"],
    ] as const
  )
    .filter(([m]) => mods.includes(m))
    .map(([, cap]) => cap);
  return [...named, CAPS.get(last) ?? last.toUpperCase()];
}

// ------------------------------------------------------------------ pressed

const CODES = new Map([
  ["BracketLeft", "["],
  ["BracketRight", "]"],
  ["Semicolon", ";"],
  ["Quote", "'"],
  ["Comma", ","],
  ["Period", "."],
  ["Slash", "/"],
  ["Backslash", "\\"],
  ["Minus", "-"],
  ["NumpadSubtract", "-"],
  ["Equal", "="],
  ["NumpadAdd", "plus"],
  ["Backquote", "`"],
  ["Enter", "enter"],
  ["NumpadEnter", "enter"],
  ["Tab", "tab"],
  ["Escape", "esc"],
  ["Space", "space"],
  ["Backspace", "backspace"],
  ["Delete", "delete"],
  ["ArrowUp", "up"],
  ["ArrowDown", "down"],
  ["ArrowLeft", "left"],
  ["ArrowRight", "right"],
  ["Home", "home"],
  ["End", "end"],
  ["PageUp", "pageup"],
  ["PageDown", "pagedown"],
]);

/**
 * The key pressed, written as the file writes it; null for one that has no
 * name there (a key only some layouts have), and for a character typed with
 * AltGr, which is text (keys.ts `typedWithAltGr`).
 */
export function keyOfEvent(ev: KeyLike, mac = false): string | null {
  if (!mac && typedWithAltGr(ev)) return null;
  const plain = /^Key([A-Z])$/.exec(ev.code) ?? /^(?:Digit|Numpad)([0-9])$/.exec(ev.code) ?? /^(F(?:[1-9]|1[0-2]))$/.exec(ev.code);
  const key = plain ? plain[1].toLowerCase() : CODES.get(ev.code);
  if (!key) return null;
  const ctrl = mac ? ev.metaKey : ev.ctrlKey;
  const win = mac ? ev.ctrlKey : ev.metaKey;
  return [ctrl && "ctrl", ev.altKey && "alt", ev.shiftKey && "shift", win && "cmd", key].filter(Boolean).join("+");
}

/**
 * What a keypress does at the window, `keys` being the keys in force (as
 * `resolve` gives them): the command the person gave that key wins; else the
 * window's own chord (keys.ts) — unless it is the default of a command that
 * has another key now, or none, which leaves it to the program in the tab.
 */
export function chordFor(ev: KeyLike, mac: boolean, keys: ReadonlyMap<string, string>): Chord | null {
  const pressed = keyOfEvent(ev, mac);
  if (pressed !== null) {
    for (const [id, key] of keys) if (key === pressed && key !== DEFAULT_KEYS[id]) return { kind: "command", id: id as CommandId };
  }
  const action = shortcut(ev, mac);
  const id = action && COMMAND_OF[action.kind];
  if (id && (keys.get(id) ?? DEFAULT_KEYS[id]) !== DEFAULT_KEYS[id]) return null;
  return action;
}

// ------------------------------------------------------------------ the file

/** The entries of the file a choice changes: a key ("" for none), or null to take the entry out, which is the default. */
export type Changes = Record<string, string | null>;

/** The file's entries, or why there are none: a file that does not read deletes nothing. Blank is an empty one. */
function parseFile(text: string | null): { entries: Record<string, unknown> } | { unreadable: string } {
  if (text === null || text.trim() === "") return { entries: {} };
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return { unreadable: "não é JSON" };
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) return { unreadable: "não é um objeto JSON" };
  return { entries: value as Record<string, unknown> };
}

/** A key in a sentence: "Ctrl+Shift+K". */
export const keyText = (key: string) => keyCaps(key).join("+");

/**
 * What atalhos.json gives, by command ("" for none), and each entry left out
 * with the reason; or why the file cannot be read at all. A command's own
 * default is always its to have; anything else is refused as the palette
 * would refuse it.
 */
export function readFile(text: string): { layer: Map<string, string>; problems: string[] } | { unreadable: string } {
  const parsed = parseFile(text);
  if ("unreadable" in parsed) return parsed;
  const layer = new Map<string, string>();
  const problems: string[] = [];
  for (const [id, entry] of Object.entries(parsed.entries)) {
    if (!rebindable(id)) {
      problems.push(id === "quickWindow" ? "quickWindow: a tecla da janela rápida se escolhe nas Configurações" : `${id}: não há esse comando no Keep do Windows`);
      continue;
    }
    if (entry === false) {
      layer.set(id, "");
      continue;
    }
    if (typeof entry !== "string") {
      problems.push(`${id}: a tecla vai em texto, ou false para nenhuma`);
      continue;
    }
    const read = readKey(entry);
    if ("error" in read) {
      problems.push(`${id}: "${entry}": ${READ_ERRORS[read.error]}`);
      continue;
    }
    const why = read.key === DEFAULT_KEYS[id] ? null : refusal(read.key);
    if (why) {
      problems.push(`${id}: ${keyText(read.key)} ${REFUSALS[why]}`);
      continue;
    }
    layer.set(id, read.key);
  }
  return { layer, problems };
}

/**
 * The key in force for each command: the defaults, under each layer in turn
 * (config.lua's, then the file's). A key two commands end up with goes to the
 * one whose key was chosen last in that order — a key chosen beats a default —
 * and, between two of the same layer, to the first in the table of defaults;
 * the other is left with none, and two of one layer are said.
 */
export function resolve(layers: readonly ReadonlyMap<string, string>[]): { keys: Map<string, string>; problems: string[] } {
  const keys = new Map<string, string>();
  const level = new Map<string, number>();
  for (const [id, key] of Object.entries(DEFAULT_KEYS)) {
    keys.set(id, key);
    level.set(id, 0);
    layers.forEach((layer, i) => {
      const chosen = layer.get(id);
      if (chosen === undefined) return;
      keys.set(id, chosen);
      level.set(id, i + 1);
    });
  }
  const problems: string[] = [];
  const holder = new Map<string, string>();
  // The latest layer first; the sort keeps the table's order between equals.
  for (const id of [...keys.keys()].sort((a, b) => level.get(b)! - level.get(a)!)) {
    const key = keys.get(id)!;
    if (key === "") continue;
    const first = holder.get(key);
    if (first === undefined) {
      holder.set(key, id);
      continue;
    }
    keys.set(id, "");
    if (level.get(id) === level.get(first)) problems.push(`${first} e ${id} com a mesma tecla, ${keyText(key)}: fica com ${first}`);
  }
  return { keys, problems };
}

/**
 * What choosing `key` for the command `id` does to the file, `keys` being the
 * keys in force: refused, as the palette says it; or the entries to write,
 * and — when another command has the key now — which one loses it, which the
 * palette says before Enter takes it. The command's own default is always
 * taken, and is the entry taken out.
 */
export function planKey(id: string, key: string, keys: ReadonlyMap<string, string>): { refused: Refusal } | { changes: Changes; taken?: string } {
  const fallback = DEFAULT_KEYS[id];
  if (key !== fallback) {
    const why = refusal(key);
    if (why) return { refused: why };
  }
  const changes: Changes = { [id]: key === fallback ? null : key };
  if (key === "") return { changes };
  const taken = [...keys].find(([other, held]) => other !== id && held === key)?.[0];
  if (taken === undefined) return { changes };
  changes[taken] = DEFAULT_KEYS[taken] === "" ? null : "";
  return { changes, taken };
}

/** The file with `changes` made and every other entry as it was, by hand or not; or why it is left alone. */
export function editFile(text: string | null, changes: Changes): string | { unreadable: string } {
  const parsed = parseFile(text);
  if ("unreadable" in parsed) return parsed;
  const next: Record<string, unknown> = { ...parsed.entries };
  for (const [id, key] of Object.entries(changes)) {
    if (key === null) delete next[id];
    else next[id] = key;
  }
  return `${JSON.stringify(next, null, 2)}\n`;
}
