// config.lua as the core reads it (`keep lua conferir --json`, docs/lua.md) and as a window takes it: what the macOS
// app's Model/LuaConfig.swift does. Pure, for luaConfig.test.ts; the app's side is luaStore.ts and src-tauri lua.rs.

/** What the app tells the windows of config.lua (src-tauri lua.rs `Estado`). */
export interface LuaEstado {
  /** The last answer of `keep lua conferir --json`; null before the first. */
  leitura: unknown;
  /** How many readings there have been. */
  leituras: number;
  /** The last thing `keep lua rodar` said of the file, past what the reading says. */
  doRodar: string | null;
  /** The footer's line put away with its ×. */
  dispensada: string | null;
  /** What of the terminal's look is the file's. */
  aplicado: Look;
}

export interface LuaReading {
  file: string;
  /** Whether the file ran to its end: when it did not, nothing of it is taken. */
  ran: boolean;
  /** One theme, or a `dark:…,light:…` pair, as the state spells it. */
  theme: string | null;
  family: string | null;
  size: number | null;
  /** Each command's key ("" for none). */
  shortcuts: Record<string, string>;
  problems: string[];
}

/** The terminal's look as config.lua sets it: what the state's `theme` and `font` have of it, null for unset. */
export interface Look {
  theme: string | null;
  family: string | null;
  size: number | null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The answer of `keep lua conferir --json`; null for anything else. */
export function parseReading(answer: unknown): LuaReading | null {
  if (!isRecord(answer) || typeof answer.arquivo !== "string") return null;
  const config = isRecord(answer.config) ? answer.config : null;
  const tema = config?.tema;
  const theme =
    typeof tema === "string"
      ? tema
      : isRecord(tema) && typeof tema.escuro === "string" && typeof tema.claro === "string"
        ? `dark:${tema.escuro},light:${tema.claro}`
        : null;
  const fonte = config && isRecord(config.fonte) ? config.fonte : null;
  const atalhos = config && isRecord(config.atalhos) ? config.atalhos : {};
  return {
    file: answer.arquivo,
    ran: config !== null,
    theme,
    family: typeof fonte?.familia === "string" ? fonte.familia : null,
    size: typeof fonte?.tamanho === "number" ? fonte.tamanho : null,
    shortcuts: Object.fromEntries(Object.entries(atalhos).filter((e): e is [string, string] => typeof e[1] === "string")),
    problems: Array.isArray(answer.problemas) ? answer.problemas.filter((p): p is string => typeof p === "string") : [],
  };
}

/** The theme names a theme setting needs: the one, or both halves of a pair. */
export function themeNames(theme: string): string[] {
  const pair = /^dark:(.*),light:(.*)$/.exec(theme);
  return pair ? [pair[1], pair[2]] : [theme];
}

/**
 * A problem with the file it is in: a Lua error names it already (`config.lua:3: …`), an entry of `keep.config` does
 * not, and the runner's clock names it by its whole path, of which the name is enough.
 */
export function named(problem: string, file: string): string {
  const name = file.split(/[\\/]/).pop();
  if (problem.startsWith(`${file}:`)) return `${name}${problem.slice(file.length)}`;
  const first = /^[^: ]*/.exec(problem)![0];
  return first.endsWith(".lua") ? problem : `${name}: ${problem}`;
}

/** The footer's one line of what is wrong: the first thing, with its file, and how many more; null when nothing is. */
export function footerLine(problems: readonly string[], file: string): string | null {
  if (problems.length === 0) return null;
  const said = named(problems[0], file);
  return problems.length === 1 ? said : `${said} (e mais ${problems.length - 1})`;
}

/**
 * The look the window takes, and what of it is now the file's. A field the file names is the file's. One it named the
 * last time and names no more goes back to unset, unless the palette changed it since: then it stays the palette's.
 * One the file names wrong (`kept`: a theme or a font this computer does not have) stays as it is, and so does what
 * the file had given it.
 */
export function mergeLook(current: Look, applied: Look, file: Look, kept: readonly (keyof Look)[] = []): { next: Look; applied: Look } {
  const next = { ...current };
  const now = { ...applied };
  for (const field of ["theme", "family", "size"] as const) {
    if (kept.includes(field)) continue;
    if (file[field] !== null) {
      (next[field] as unknown) = file[field];
      (now[field] as unknown) = file[field];
    } else if (applied[field] !== null) {
      if (current[field] === applied[field]) next[field] = null;
      now[field] = null;
    }
  }
  return { next, applied: now };
}

/** The footer's line for the app's word on config.lua and what this window found missing; null when there is none to show. */
export function lineOf(estado: LuaEstado | null, missing: readonly string[]): string | null {
  const reading = parseReading(estado?.leitura);
  if (!estado || !reading) return null;
  const line = estado.doRodar ? named(estado.doRodar, reading.file) : footerLine([...reading.problems, ...missing], reading.file);
  return line === estado.dispensada ? null : line;
}
