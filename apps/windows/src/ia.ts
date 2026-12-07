// The AI layer as the page reads it: the accounts and their usage, each
// tab's AI, and what the footer and the tabs' menus decide from them. All of
// it comes from the core's answers (`keep ia …`, docs/ia.md); nothing here
// touches an account or a credential.
//
// The rules are the macOS app's (Model/AIUsage.swift, Model/AIChoice.swift),
// so the two windows say the same things about the same accounts.

import { programOf } from "./claude";
// The accounts, their windows and how they are said: the interface's own, shared with Android (packages/ui/usage.ts).
import {
  agoText,
  engineTitle,
  iaName,
  level,
  momentText,
  numberedName,
  percentText,
  untilText,
  AUTOMATION_TITLES,
  OPENROUTER_CREDITS_URL,
  SKILL_SWITCHES,
  STALE_AFTER_S,
  accountLeft,
  automationNamed,
  available,
  cambioHelp,
  decimal,
  dollars,
  jevHelp,
  jevNote,
  jevSpendingFraction,
  jevSpendingText,
  keyLeft,
  modelAllowed,
  modelFamily,
  money,
  nearStop,
  readAutomation,
  readJev,
  readModels,
  type Automation,
  type AutomationSwitch,
  type Cambio,
  type JevCredit,
  type JevLine,
  type ModelSwitch,
  type Account,
  type Engine,
  type Level,
  type UsageLine,
  type UsageReading,
  type UsageWindow,
} from "@keep/ui/usage";
export {
  agoText,
  engineTitle,
  iaName,
  level,
  momentText,
  numberedName,
  percentText,
  untilText,
  AUTOMATION_TITLES,
  OPENROUTER_CREDITS_URL,
  SKILL_SWITCHES,
  STALE_AFTER_S,
  accountLeft,
  automationNamed,
  available,
  cambioHelp,
  decimal,
  dollars,
  jevHelp,
  jevNote,
  jevSpendingFraction,
  jevSpendingText,
  keyLeft,
  modelAllowed,
  modelFamily,
  money,
  nearStop,
  readAutomation,
  readJev,
  readModels,
  type Automation,
  type AutomationSwitch,
  type Cambio,
  type JevCredit,
  type JevLine,
  type ModelSwitch,
  type Account,
  type Engine,
  type Level,
  type UsageLine,
  type UsageReading,
  type UsageWindow,
};

/** What the core answers, before it is read: `ok`, and `motivo` and `detalhe` when not. */
export interface CoreAnswer {
  versao: number;
  ok?: boolean;
  motivo?: string;
  detalhe?: string;
  /** The exit code, added by the app: 2 is a question this core does not know. */
  _saida: number;
  [field: string]: unknown;
}

/** One tab's AI, as `keep ia abas` reports it. */
export interface TabAI {
  workspace: string;
  aba: number;
  /** What runs there now: a tab following the order may be on Codex. */
  agente: Engine;
  /** The choice: `claude:ordem` (following the order, whichever service it is on now), or an account's key. */
  conta: string;
  /** The account it runs on now, when known: what the menu marks with a dash. */
  atual: string | null;
  vinculo: string;
  pid?: number;
  conversa?: string | null;
  /**
   * The account its Claude last answered on, proven by the limits the service
   * sent back with that answer (the status line). Right after a hot switch it
   * is still the old one: Claude takes up the new login on its first answer
   * after reading it again, up to 30 s on. Absent when nothing proves it.
   */
  provada?: string | null;
}

/**
 * Following the order of priority: the core puts the tab on the first
 * account in it that can take work — a GPT one too, when no Claude can —
 * and moves it on when that one cannot. Always this key, whatever it
 * resolves to now: naming the account would fix the tab on it.
 */
export const FOLLOW_ORDER = "claude:ordem";

export const orderPrefix = (engine: Engine) => (engine === "claude" ? "claude" : "gpt");
export const keyOf = (engine: Engine, alias: string) => `${orderPrefix(engine)}:${alias}`;

/** Every key that names an account, one per name it has. */
export function accountKeys(account: Account): string[] {
  const names = account.aliases.length > 0 ? account.aliases : [account.alias];
  return names.map((name) => keyOf(account.engine, name));
}

/** The line's identity: the same account keeps its place across reads. */
export const lineId = (line: UsageLine) => `${line.account.engine}:${line.account.key}`;

/** The key that moves in the order for this account. */
export const orderKeyOf = (account: Account) => account.orderKey || keyOf(account.engine, account.alias);

/** A key the core takes; refused here before anything runs. */
export const isValidKey = (key: string) => /^(claude|gpt):[^\s/:]+$/.test(key);

/**
 * Whether an account can take work now: nothing wrong with its login, and
 * not at its limit — only 100% of the five-hour or the weekly window takes
 * an account out of the order, or the weekly ceiling the order gives it.
 * Not measured yet: the benefit of the doubt.
 */
export function isAvailable(line: UsageLine): boolean {
  if (line.account.warning || line.account.off) return false;
  const reading = line.reading;
  if (!reading) return true;
  if (reading.limitReached || isReserved(line)) return false;
  return !reading.windows.some((w) => (w.label === "5h" || w.label === "7d") && w.percent >= 100);
}

/**
 * The weekly window is at or past the ceiling the order gives the account,
 * and has not started over: what is left of the week is kept for whoever
 * else uses it (the core's `Linha::reservada_em`).
 */
export function isReserved(line: UsageLine, nowMs: number = Date.now()): boolean {
  if (line.account.off) return true;
  const cap = line.account.weeklyCap;
  if (cap == null || !line.reading) return false;
  return line.reading.windows.some(
    (w) => w.label === "7d" && w.percent >= cap && (w.resetsAt === null || w.resetsAt * 1000 > nowMs),
  );
}

/** "reservada: passou do teto de 80% da semana", or null when it is not. */
export function reservedNote(line: UsageLine, nowMs: number = Date.now()): string | null {
  if (line.account.off) {
    // Only the general switch off: the account still takes the conversations on Fable, by the switch beside its bar.
    const fable = !line.account.fableOff && line.reading?.windows.some((w) => w.label === "Fable") === true;
    return fable
      ? "só o Fable: os outros modelos não a usam; o consumo segue medido"
      : "desligada: nenhuma conversa a usa; o consumo segue medido";
  }
  const cap = line.account.weeklyCap;
  return cap != null && isReserved(line, nowMs) ? `reservada: passou do teto de ${percentText(cap)} da semana` : null;
}

/**
 * Whether a tab whose choice is `selected` is on this account. Following the
 * order, it is on the account it runs on now (`running`, as the core said —
 * of either service) or, not knowing that, on the Claude account the global
 * login belongs to.
 */
export function isUsedBy(account: Account, selected: string | null | undefined, running?: string | null): boolean {
  if (!selected) return false;
  if (selected === FOLLOW_ORDER) {
    if (running) return accountKeys(account).includes(running);
    return account.engine === "claude" && account.isActive;
  }
  return accountKeys(account).includes(selected);
}

// ------------------------------------------------------------------ what a tab runs

export type ProgramKind =
  | { kind: "shell" }
  | { kind: "claude" }
  | { kind: "codex" }
  /** Somebody else's program: the menu says so and offers nothing. */
  | { kind: "other"; name: string }
  /** Nothing said: not held against the tab, the core looks for itself. */
  | { kind: "unknown" };

const SHELLS = new Set(["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "nu", "pwsh", "powershell", "cmd"]);

const isVersionNumber = (name: string) => {
  const parts = name.split(".");
  return parts.length >= 2 && parts.every((p) => /^\d+$/.test(p));
};

/** What a tab runs, from the name of the process holding its terminal (and its title). */
export function programKind(command: string, title = ""): ProgramKind {
  let name = programOf(command, title).replace(/\.exe$/i, "");
  if (name.startsWith("-")) name = name.slice(1);
  if (!name) return { kind: "unknown" };
  if (SHELLS.has(name)) return { kind: "shell" };
  if (name === "claude" || isVersionNumber(name)) return { kind: "claude" };
  if (name === "codex") return { kind: "codex" };
  return { kind: "other", name };
}

/** Whether the AI written down for a tab is still the tab's: once back at its shell, it is history. */
export const runsAI = (program: ProgramKind) =>
  program.kind === "claude" || program.kind === "codex" || program.kind === "unknown";

// ------------------------------------------------------------------ the tab's menu

export interface MenuRow {
  kind: "note" | "follow" | "separator" | "account";
  title: string;
  /** What choosing it asks the core for; null for what is not a choice. */
  key: string | null;
  mark: "on" | "mixed" | null;
  enabled: boolean;
  help: string | null;
  /** What the choice is called afterwards, in a question about it. */
  label: string;
}

export const FOLLOW_TITLE = "Seguir a ordem de prioridade";

/**
 * The menu, top to bottom: a tab running some other program is told so
 * first, and nothing in it can be chosen. Then following the order, and one
 * line per account in the order's order — those that cannot take work now
 * say so, and can still be chosen: that is the person's call. Except one
 * switched off in the footer (`desligada`): it says so and is not offered, and
 * the core refuses it from anywhere (pedido de 05/12/2026).
 */
export function menuRows(
  lines: UsageLine[],
  current: string | null,
  program: ProgramKind,
  running?: string | null,
): MenuRow[] {
  const rows: MenuRow[] = [];
  const enabled = program.kind !== "other";
  if (program.kind === "other") {
    rows.push({ kind: "note", title: `Esta aba está rodando ${program.name}`, key: null, mark: null, enabled: false, help: null, label: "" });
  }
  // Where following the order goes now, as the core decides it (`quente::conta_da_ordem`, the macOS `followed`): the
  // first Claude account that can take work, else the first Claude one not switched off. Never the GPT by itself.
  const claude = (line: UsageLine) => line.account.engine === "claude";
  const first = lines.findIndex((line) => claude(line) && isAvailable(line));
  const on = lines.findIndex((line) => claude(line) && !line.desligada);
  const now = first >= 0 ? first + 1 : on >= 0 ? on + 1 : null;
  rows.push({
    kind: "follow",
    title: FOLLOW_TITLE,
    key: FOLLOW_ORDER,
    mark: current === FOLLOW_ORDER ? "on" : null,
    enabled,
    help: now === null ? null : `Agora: ${iaName(now)}`,
    label: "a ordem de prioridade",
  });
  if (lines.length === 0) return rows;
  rows.push({ kind: "separator", title: "", key: null, mark: null, enabled: false, help: null, label: "" });
  lines.forEach((line, index) => {
    const account = line.account;
    let mark: MenuRow["mark"] = null;
    if (current && accountKeys(account).includes(current)) mark = "on";
    else if (current === FOLLOW_ORDER && isUsedBy(account, current, running)) mark = "mixed";
    rows.push({
      kind: "account",
      title: accountTitle(line, index + 1),
      key: keyOf(account.engine, account.alias),
      mark,
      enabled: enabled && !line.desligada,
      help: null,
      label: iaName(index + 1),
    });
  });
  return rows;
}

/**
 * "IA·2 · ana@… — no limite": the account's place in the list, the address
 * the service knows it by, and — when it cannot take work now — why.
 */
export function accountTitle(line: UsageLine, number: number): string {
  let title = iaName(number);
  if (line.account.email) title += ` · ${line.account.email}`;
  if (!isAvailable(line)) title += ` — ${line.account.warning ?? reservedNote(line) ?? "no limite"}`;
  return title;
}

/** The place in the list, from 1, of the account a key names (`claude:x`, `gpt:y`), or null when the list has no such account. */
export function numberOf(key: string | null | undefined, lines: readonly UsageLine[]): number | null {
  if (!key) return null;
  const at = lines.findIndex((l) => accountKeys(l.account).includes(key) || l.account.orderKey === key);
  return at < 0 ? null : at + 1;
}

/**
 * What the sidebar writes after a tab's title. For a tab running an AI, only
 * the number of the account it runs on — "(IA·3)", never the AI's name
 * (asked for 13/10/2026) —: the one the core says it runs on, else the one
 * it was put on, and for a tab following the order the Claude login the
 * tabs share; nothing when no account can be told. For any other program,
 * its name: "— bash". The macOS app's `AIChoices.tabLabel`.
 *
 * A Claude switched to another account that has not answered on it yet says
 * both, "(IA·1→2)": the switch is made, and it is not the one answering yet —
 * the account it last answered on is `proven`. Without that, the tab said the
 * new account while the old one went on answering, and the switch looked made
 * and not working (13/10/2026: "mostra como se estivesse trocado mas não está
 * de fato").
 */
export function tabAccountLabel(
  program: ProgramKind,
  command: string,
  account: string | null | undefined,
  running: string | null | undefined,
  lines: readonly UsageLine[],
  proven?: string | null,
): string {
  if (program.kind !== "claude" && program.kind !== "codex") return command ? `— ${command}` : "";
  let key = running || account || null;
  if (key === FOLLOW_ORDER) {
    const shared = lines.find((l) => l.account.engine === "claude" && l.account.isActive);
    key = shared ? accountKeys(shared.account)[0] : null;
  }
  const number = numberOf(key, lines);
  if (number === null) return "";
  const before = numberOf(proven, lines);
  return before !== null && before !== number ? `(${iaName(before)}→${number})` : `(${iaName(number)})`;
}

/**
 * The name a tab keeps through an AI switch (the macOS app's
 * `NameStore.preserveTab`): what it was called — the new AI may announce
 * another title —, unless somebody named it meanwhile (that name wins) or all
 * there was to keep is the fallback ("aba 3"). Null: nothing to keep.
 */
export function nameToKeep(title: string, given: string | undefined): string | null {
  const clean = title.trim();
  if (!clean || /^aba \d+$/.test(clean) || given) return null;
  return clean;
}

/**
 * The account a tab's Claude answered on last, as the core reported it: a real
 * key, never the order (which is a choice, not an account).
 */
export function provenKey(value: unknown): string | null {
  return typeof value === "string" && value !== FOLLOW_ORDER && isValidKey(value) ? value : null;
}

// ------------------------------------------------------------------ the core's answers

/** What a refusal says, or that this core does not know the question yet (exit 2). */
export function refusalText(answer: CoreAnswer, what: string): string {
  if (answer._saida === 2) return `Esta versão do Keep ainda não sabe ${what}.`;
  return answer.detalhe || answer.motivo || `O keep saiu com ${answer._saida}.`;
}

/** The question to ask before deleting an account, as the core words it (`keep ia contas excluir --seco`). */
export interface RemovalQuestion {
  key: string;
  title: string;
  detail: string;
  action: string;
  /** The last account of its service: the yes to the question is the yes to that (`--ultima`). */
  last: boolean;
}

/** The core's plan for deleting `key`, read into the question; null when the answer does not carry one. */
export function removalQuestion(answer: CoreAnswer, key: string): RemovalQuestion | null {
  const q = answer.pergunta as Record<string, unknown> | undefined;
  if (answer.ok !== true || !q || typeof q !== "object") return null;
  const { titulo, detalhe, acao } = q;
  if (typeof titulo !== "string" || typeof detalhe !== "string" || typeof acao !== "string") return null;
  const conta = typeof answer.conta === "string" && isValidKey(answer.conta) ? answer.conta : key;
  return { key: conta, title: titulo, detail: detalhe, action: acao, last: answer.ultima === true };
}

export type SwitchOutcome =
  /** Done: what the core did, in its words. */
  | { kind: "done"; text: string }
  /** The tab is at work: ask before interrupting it, and ask the core again if yes. */
  | { kind: "busy"; detail: string }
  /** The account has no login of its own for a tab yet: the core opened one in a tab, which comes forward. */
  | { kind: "login"; detail: string; workspace: string | null; tab: number | null }
  | { kind: "failed"; detail: string };

/** What the answer to `trocar` means for the window. */
export function readSwitch(answer: CoreAnswer | null, error: string, interrupting: boolean): SwitchOutcome {
  if (!answer) return { kind: "failed", detail: error || "O keep não respondeu." };
  if (answer.ok === true) {
    return { kind: "done", text: typeof answer.feito === "string" ? answer.feito : "" };
  }
  const detail = refusalText(answer, "trocar a IA das abas");
  if (answer.motivo === "ocupada" && !interrupting) return { kind: "busy", detail };
  if (answer.motivo === "precisa-login") {
    return {
      kind: "login",
      detail,
      workspace: typeof answer.ws_login === "string" && answer.ws_login ? answer.ws_login : null,
      tab: typeof answer.aba_login === "number" ? answer.aba_login : null,
    };
  }
  return { kind: "failed", detail };
}

// ------------------------------------------------------------------ saying it


/** The line under an account: at its limit, its warning, what went wrong, how old. */
export function noteText(line: UsageLine, nowMs: number): string | null {
  const parts: string[] = [];
  const reserved = reservedNote(line, nowMs);
  if (line.reading?.limitReached) parts.push("no limite");
  else if (reserved) parts.push(reserved);
  if (line.account.warning) parts.push(line.account.warning);
  if (line.problem) parts.push(line.problem);
  else if (!line.reading) parts.push("medindo…");
  if (line.measuredAt !== null && nowMs / 1000 - line.measuredAt > STALE_AFTER_S) {
    parts.push(`medido ${agoText(line.measuredAt * 1000, nowMs)}`);
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}

/** The tooltip on an account's name: what the tabs call it ("IA·2 · Claude"), its address and plan, and how old its figures are. */
export function accountHelp(line: UsageLine, number: number, nowMs: number, used: boolean): string {
  const out: string[] = [numberedName(number, line.account)];
  if (line.account.email) out.push(line.account.email);
  if (line.account.plan) out.push(`Plano ${line.account.plan}`);
  if (used) out.push("Conta usada nesta aba");
  if (line.measuredAt !== null) out.push(`Medido ${agoText(line.measuredAt * 1000, nowMs)}`);
  return out.join("\n");
}

/** The tooltip on a bar. */
export function barHelp(window: UsageWindow, nowMs: number): string {
  let text = `${window.title}: ${percentText(window.percent)} usados`;
  if (window.resetsAt !== null) text += `\nReinicia ${momentText(window.resetsAt * 1000, nowMs)}`;
  return text;
}

// ------------------------------------------------------------------ the order

/** The lines with one moved a place up (-1) or down (1); the same lines when it cannot move. */
export function moved(lines: UsageLine[], id: string, step: number): UsageLine[] {
  const at = lines.findIndex((l) => lineId(l) === id);
  const to = at + step;
  if (at < 0 || step === 0 || to < 0 || to >= lines.length) return lines;
  const next = [...lines];
  next.splice(to, 0, next.splice(at, 1)[0]);
  return next;
}

/** Lines read from the core, in an order being held while the arrows are ahead of it. */
export function holding(lines: UsageLine[], held: string[] | null): UsageLine[] {
  if (!held) return lines;
  const rank = new Map<string, number>();
  held.forEach((id, i) => {
    if (!rank.has(id)) rank.set(id, i);
  });
  const placed = lines.filter((l) => rank.has(lineId(l))).sort((a, b) => rank.get(lineId(a))! - rank.get(lineId(b))!);
  return [...placed, ...lines.filter((l) => !rank.has(lineId(l)))];
}

/** Lines as the core read them, each keeping what was last measured of it when this read has nothing. */
export function adopt(previous: UsageLine[], next: UsageLine[]): UsageLine[] {
  const before = new Map(previous.map((l) => [lineId(l), l]));
  return next.map((line) => {
    const old = before.get(lineId(line));
    if (!old || line.reading || line.measuredAt !== null || line.problem) return line;
    return { ...line, reading: old.reading, measuredAt: old.measuredAt, problem: old.problem };
  });
}

/** The accounts worth measuring now: new ones, and ones that have just been given a token. */
export function fresh(previous: UsageLine[], next: UsageLine[]): UsageLine[] {
  const before = new Map(previous.map((l) => [lineId(l), l]));
  return next.filter((line) => {
    const old = before.get(lineId(line));
    return !old || (!old.account.hasToken && line.account.hasToken);
  });
}

/** Lines kept from a run before, whatever was stored: what does not read is dropped. */
export function readStoredLines(raw: string | null): UsageLine[] {
  if (!raw) return [];
  try {
    const value = JSON.parse(raw);
    if (!Array.isArray(value)) return [];
    return value.filter(
      (l): l is UsageLine =>
        typeof l === "object" &&
        l !== null &&
        typeof l.account === "object" &&
        l.account !== null &&
        (l.account.engine === "claude" || l.account.engine === "codex") &&
        typeof l.account.key === "string" &&
        typeof l.account.alias === "string" &&
        Array.isArray(l.account.aliases),
    );
  } catch {
    return [];
  }
}

// ------------------------------------------------------------------ a warning put away

/**
 * The footer's warning of tabs moved off their account without being asked (`keep ia sincronizar`), as the core said
 * it in its last round, and which episode it is — the macOS footer's `FooterWarning` (pedido de 04/12/2026: the yellow
 * warnings of the footer get an × to put them away). The core says it every round for an hour; put away, it stays
 * away for as long as the core says the same episode — its `aviso_ate`, which every move made anew changes — and the
 * next one shows. Putting it away hides the words, never the cause: the tabs stay where the core put them.
 */
export interface FooterWarning {
  text: string | null;
  /** `aviso_ate`; from a core older than the app, without it, the words. */
  episode: string | null;
}

/** A round of `sincronizar`: its `aviso` and `aviso_ate`, as it answered them. */
export function warningSaid(text: unknown, until: unknown): FooterWarning {
  const words = typeof text === "string" ? text.trim() : "";
  if (!words) return { text: null, episode: null };
  return { text: words, episode: typeof until === "number" && Number.isFinite(until) ? String(until) : words };
}

/** The words to show: none, or none while they are the ones put away (`dismissed`, an episode). */
export function warningShown(said: FooterWarning, dismissed: string | null): string | null {
  return said.episode !== null && said.episode === dismissed ? null : said.text;
}

/**
 * A footer switch turned, an account's or its Fable's (05/12/2026: the Fable switch seen saying "desligado" for
 * seconds after it was turned on): it shows what was pressed last until the core has answered every turn of it and a
 * reading asked after the last answer has come in. An earlier answer never puts back a later press, nor a reading of
 * before the answer what the core has just written. A refusal lets go at once: the lines say how things are.
 * `undefined` is a switch nobody is turning.
 */
export interface SwitchHold {
  /** What was pressed last. */
  off: boolean;
  /** Turns asked of the core and not answered yet. */
  out: number;
  /** When the last turn was answered, its own way (ms): a reading asked from then on shows the core's word. */
  answeredAt: number | null;
}

/** Pressed: shown at once, one more turn out. */
export function switchTurned(hold: SwitchHold | undefined, off: boolean): SwitchHold {
  return { off, out: (hold?.out ?? 0) + 1, answeredAt: null };
}

/** A turn answered (`ok`) or refused, at `at` (ms). */
export function switchAnswered(hold: SwitchHold | undefined, ok: boolean, at: number): SwitchHold | undefined {
  if (!hold) return undefined;
  const out = Math.max(0, hold.out - 1);
  if (out > 0) return { ...hold, out };
  return ok ? { off: hold.off, out, answeredAt: at } : undefined;
}

/** A reading of the lines, asked at `askedAt` (ms), has come in: once it is of after the last answer, it lets go. */
export function switchRead(hold: SwitchHold | undefined, askedAt: number): SwitchHold | undefined {
  if (!hold || hold.out > 0 || hold.answeredAt === null || askedAt < hold.answeredAt) return hold;
  return undefined;
}

/** Whether the switch shows off: what was pressed, while held, or what the lines say. */
export const switchShowsOff = (hold: SwitchHold | undefined, linesSay: boolean): boolean => hold?.off ?? linesSay;
