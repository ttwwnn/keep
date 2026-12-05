// The keys in force for the palette's commands (docs/atalhos.md): the
// defaults, under config.lua's, under atalhos.json — read when the window
// starts and again within two seconds of a change, and written when a key is
// chosen in the palette (ui/Picker.tsx). What the keys mean is atalhos.ts;
// the keyboard reads the keys in force here (input.ts).

import { computed, signal } from "@preact/signals";
import * as api from "./api";
import { editFile, keyCaps, readFile, resolve, type Changes } from "./atalhos";
import type { CommandId } from "./commands";
import { capsText } from "./palette/caps";

/** What atalhos.json gives, by command ("" for none); left as it was while the file does not read. */
const fileLayer = signal<ReadonlyMap<string, string>>(new Map());
/** What the file had that was left out, and why; or why it does not read. */
const fileProblems = signal<readonly string[]>([]);

/**
 * `keep.config.atalhos` of config.lua, between the defaults and the file: the
 * one place that layer comes in, for when the window reads config.lua. Empty
 * until it does.
 */
export const luaLayer = signal<ReadonlyMap<string, string>>(new Map());

const resolved = computed(() => resolve([luaLayer.value, fileLayer.value]));

/** The key in force for each command that can have one ("" for none). */
export const commandKeys = computed<ReadonlyMap<string, string>>(() => resolved.value.keys);

/** What the palette says about the keys chosen: entries of the file left out, one key given to two commands, a file that does not read. */
export const keyProblems = computed(() => [...fileProblems.value, ...resolved.value.problems]);

/** A command's key in force as a menu writes it beside the entry that does the same; none when it has no key. */
export function keyHint(id: CommandId, mac: boolean): string | undefined {
  const key = commandKeys.value.get(id) ?? "";
  return key === "" ? undefined : capsText(keyCaps(key), mac);
}

/** The version of the file last read or written; undefined before the first look. */
let seen: string | null | undefined;

function take(text: string): void {
  const reading = readFile(text);
  if ("unreadable" in reading) {
    fileProblems.value = [`o atalhos.json ${reading.unreadable}: seguem as teclas de antes`];
    return;
  }
  fileLayer.value = reading.layer;
  fileProblems.value = reading.problems;
}

async function look(): Promise<void> {
  const file = await api.atalhosRead(seen ?? null).catch(() => null);
  if (!file || file.stamp === seen) return;
  seen = file.stamp;
  if (file.stamp === null) {
    // No file: nothing chosen.
    fileLayer.value = new Map();
    fileProblems.value = [];
  } else if (file.text === null) {
    fileProblems.value = ["o atalhos.json não se lê: seguem as teclas de antes"];
  } else {
    take(file.text);
  }
}

/** Read the file now, and again whenever it changes. */
export function startAtalhos(): void {
  void look();
  setInterval(() => void look(), 2_000);
}

/** Write `changes` into the file, every other entry left as it is; why not, when it could not be. */
export async function saveKeys(changes: Changes): Promise<string | null> {
  try {
    const now = await api.atalhosRead(null);
    if (now.stamp !== null && now.text === null) return "o atalhos.json não se lê: nada foi gravado";
    const text = editFile(now.text, changes);
    if (typeof text !== "string") return `o atalhos.json ${text.unreadable}: nada foi gravado`;
    // A choice that changes nothing (the default chosen again, with no file) writes nothing.
    if (text === editFile(now.text, {})) return null;
    seen = await api.atalhosWrite(text);
    take(text);
    return null;
  } catch (error) {
    return `não deu para gravar o atalhos.json: ${String(error)}`;
  }
}
