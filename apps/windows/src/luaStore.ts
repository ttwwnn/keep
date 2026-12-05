// config.lua in the window (docs/lua.md, fatia 3): the app's readings of it (src-tauri lua.rs), the theme, font and
// keys each window takes from them — the look by the window that leads, which the others hear through windowSync —
// and the footer's line of what is wrong in it.

import { computed, signal } from "@preact/signals";
import { listen } from "@tauri-apps/api/event";
import * as api from "./api";
import { luaLayer } from "./atalhosStore";
import { lineOf, mergeLook, parseReading, themeNames, type Look, type LuaEstado, type LuaReading } from "./luaConfig";
import { gui, update } from "./store";
import { listThemes, loadThemes, themeColors } from "./themes";
import { isLeader } from "./windowPeers";

const estado = signal<LuaEstado | null>(null);
/** Every name of every family installed here, in lower case; empty while unknown or when they cannot be listed. */
const families = signal<ReadonlySet<string>>(new Set());

/** What the file names that this computer does not have, and which fields of the look that leaves as they are. */
function missingHere(reading: LuaReading | null): { problems: string[]; kept: (keyof Look)[] } {
  const problems: string[] = [];
  const kept: (keyof Look)[] = [];
  if (!reading?.ran) return { problems, kept };
  if (reading.theme !== null && listThemes().length > 0) {
    const missing = themeNames(reading.theme).filter((name) => themeColors(name) === undefined);
    if (missing.length > 0) {
      problems.push(`keep.config.tema: não há ${missing.join(" nem ")} neste computador`);
      kept.push("theme");
    }
  }
  if (reading.family !== null && families.value.size > 0 && !families.value.has(reading.family.toLowerCase())) {
    problems.push(`keep.config.fonte.familia: não há ${reading.family} neste computador`);
    kept.push("family");
  }
  return { problems, kept };
}

/** The footer's line of what is wrong in config.lua; null when nothing is, or it was put away. */
export const luaLine = computed(() => lineOf(estado.value, missingHere(parseReading(estado.value?.leitura)).problems));

/** The footer's ×: away in every window, until something else is wrong. */
export function dismissLua(): void {
  const line = luaLine.value;
  if (line) void api.luaDispensar(line);
}

let adopted = -1;
let fontsListed: Promise<unknown> = Promise.resolve();

async function take(next: LuaEstado): Promise<void> {
  estado.value = next;
  const reading = parseReading(next.leitura);
  if (!reading?.ran) return;
  luaLayer.value = new Map(Object.entries(reading.shortcuts));
  if (!isLeader.value || next.leituras === adopted) return;
  adopted = next.leituras;
  await Promise.all([loadThemes().catch(() => {}), fontsListed]);
  const s = gui.value;
  const current: Look = { theme: s.theme || null, family: s.font.family || null, size: s.font.size || null };
  const file: Look = { theme: reading.theme, family: reading.family, size: reading.size };
  const { next: look, applied } = mergeLook(current, next.aplicado, file, missingHere(reading).kept);
  if (JSON.stringify(look) !== JSON.stringify(current)) {
    update((state) => {
      state.theme = look.theme ?? "";
      state.font = { family: look.family ?? "", size: look.size ?? 0 };
    });
  }
  if (JSON.stringify(applied) !== JSON.stringify(next.aplicado)) await api.luaAplicado(applied).catch(() => {});
}

/** Hear the app's readings; the window that leads, once the tabs of a restart are back, has the app start them. */
export async function startLua(): Promise<void> {
  fontsListed = api
    .installedFonts()
    .then((list) => (families.value = new Set(list.flat().map((name) => name.toLowerCase()))))
    .catch(() => {});
  await listen<LuaEstado>("keep://lua", (event) => void take(event.payload));
  void take(await api.luaEstado());
  if (isLeader.value) await api.luaComecar();
}
