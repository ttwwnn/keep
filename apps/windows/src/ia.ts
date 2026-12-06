// The AI layer as the page reads it: the accounts and their usage, each
// tab's AI, and what the footer and the tabs' menus decide from them. All of
// it comes from the core's answers (`keep ia …`, docs/ia.md); nothing here
// touches an account or a credential.
//
// The rules are the macOS app's (Model/AIUsage.swift, Model/AIChoice.swift),
// so the two windows say the same things about the same accounts.

import { programOf } from "./claude";

export type Engine = "claude" | "codex";

/** An account, without its secret: what the core prints (`Conta`). */
export interface Account {
  engine: Engine;
  /** Its identity at the service: two logins with one `key` are one account. */
  key: string;
  /** The name it is shown under. */
  alias: string;
  /** Every name that turned out to hold this same account. */
  aliases: string[];
  email: string | null;
  plan: string | null;
  /** Claude: the global login's owner. GPT: Codex's own login. */
  isActive: boolean;
  isPreferred: boolean;
  /** Something known to be wrong with the login, said on its line. */
  warning: string | null;
  /** The key that stands for it in the order. */
  orderKey: string;
  hasToken: boolean;
  /** A tab can run on it now. */
  roda?: boolean;
  /**
   * The weekly ceiling the order gives it (`claude:x teto7d=80`): from there
   * up Keep puts no tab on it, and the rest of the week is left to whoever
   * else uses the account. Absent or null: only 100% takes it out.
   */
  weeklyCap?: number | null;
  /** The account's own weekly reserve pace. Absent or null inherits the global setting. */
  weeklyPace?: number | null;
  /** Turned off by its switch in the footer (`keep ia ordem desligar`): kept, measured, used by no conversation outside Fable. */
  off?: boolean;
  /** Fable turned off in it by the switch beside its Fable bar (`keep ia ordem desligar <chave> --fable`): no conversation in Fable uses it. */
  fableOff?: boolean;
}

/** One allowance window: a bar in the footer. */
export interface UsageWindow {
  label: string;
  title: string;
  /** Spent, from 0 to 100. */
  percent: number;
  /** When it starts over, in unix seconds. */
  resetsAt: number | null;
}

export interface UsageReading {
  windows: UsageWindow[];
  /** At its limit by the general windows. */
  limitReached: boolean;
}

/** One account's line in the footer (`AccountUsage`). */
export interface UsageLine {
  account: Account;
  reading: UsageReading | null;
  /** Unix seconds. */
  measuredAt: number | null;
  problem: string | null;
  /**
   * Switched off entirely in the footer, as the core judges it (its `uso::Linha::usavel`): no conversation uses it,
   * and a tab's menu does not offer it (pedido de 05/12/2026: "mesmo com a IA3 desligada ela estava sendo usada").
   * Absent from a core older than the app.
   */
  desligada?: boolean;
}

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

export const engineTitle = (engine: Engine) => (engine === "claude" ? "Claude" : "GPT");
export const orderPrefix = (engine: Engine) => (engine === "claude" ? "claude" : "gpt");
export const keyOf = (engine: Engine, alias: string) => `${orderPrefix(engine)}:${alias}`;

/**
 * An account is called by its place in the footer's list, "Consumo de IA",
 * from 1: "IA·2". Never by the order's own names for the accounts (asked for
 * 13/10/2026: "não use mais a nomenclatura principal e reserva, deve ser só
 * a posição das contas na lista"). The macOS app's `AIChoices.name(number:)`.
 */
export const iaName = (number: number) => `IA·${number}`;

/** "IA·2 · Claude": what the tabs call the account, then its service — the footer's tooltips. */
export const numberedName = (number: number, account: Account) => `${iaName(number)} · ${engineTitle(account.engine)}`;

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

/** "17%", whole numbers. */
export const percentText = (value: number) => `${Math.round(Math.max(0, Math.min(999, value)))}%`;

/** How long until a window starts over, in the fewest characters: "41min", "4h10", "1d13h". */
export function untilText(resetsAt: number | null, nowMs: number): string | null {
  if (resetsAt === null || resetsAt === undefined) return null;
  const minutes = Math.ceil((resetsAt * 1000 - nowMs) / 60000);
  if (minutes <= 0) return "agora";
  if (minutes < 60) return `${minutes}min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    const rest = minutes % 60;
    return rest === 0 ? `${hours}h` : `${hours}h${String(rest).padStart(2, "0")}`;
  }
  const days = Math.floor(hours / 24);
  const restHours = hours % 24;
  return restHours === 0 ? `${days}d` : `${days}d${restHours}h`;
}

const two = (n: number) => String(n).padStart(2, "0");
const sameDay = (a: Date, b: Date) =>
  a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();

/** "hoje às 01:50", "amanhã às 07:00", "em 28/09 às 07:00". */
export function momentText(atMs: number, nowMs: number): string {
  const at = new Date(atMs);
  const now = new Date(nowMs);
  const time = `${two(at.getHours())}:${two(at.getMinutes())}`;
  if (sameDay(at, now)) return `hoje às ${time}`;
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  if (sameDay(at, tomorrow)) return `amanhã às ${time}`;
  return `em ${two(at.getDate())}/${two(at.getMonth() + 1)} às ${time}`;
}

/** "agora", "há 3 min", "há 2h". */
export function agoText(atMs: number, nowMs: number): string {
  const minutes = Math.floor((nowMs - atMs) / 60000);
  if (minutes < 1) return "agora";
  if (minutes < 60) return `há ${minutes} min`;
  return `há ${Math.floor(minutes / 60)}h`;
}

export type Level = "normal" | "attention" | "critical";

/** The usage panel's thresholds: attention from 75, critical from 90. */
export const level = (percent: number): Level => (percent >= 90 ? "critical" : percent >= 75 ? "attention" : "normal");

/** A reading older than this, or none, is shown faded. */
export const STALE_AFTER_S = 15 * 60;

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

// ------------------------------------------------------------------ the Jev's credit

/**
 * What OpenRouter says of the credit the Jev spends, in dollars (`keep ia
 * jev`): what the account bought and spent, and the ceiling and spending of
 * the Keep's own key (the Jev's, which only the Keep of this machine uses) —
 * no ceiling means it spends from the whole credit. The macOS app's
 * `JevCredit`, with its rules.
 */
export interface JevCredit {
  total: number;
  used: number;
  keyLimit: number | null;
  keyUsed: number | null;
  usedToday: number | null;
  usedThisMonth: number | null;
}

/**
 * The Jev's line of the footer: the last credit that came back, and why the
 * latest attempt did not, when it did not. `credit` already counts `pending`:
 * what this machine's decisions spent that OpenRouter had not counted when it
 * was measured, from the book the Jev's skill keeps.
 */
export interface JevLine {
  credit: JevCredit | null;
  measuredAt: number | null;
  problem: string | null;
  pending: number | null;
  /** What the Jev spends on OpenRouter through Keep on this machine in 30 days, as the core measures it. */
  spent30d: number | null;
  /** The exchange to show the dollars above in reais; null before the first PTAX (they stay in dollars). */
  cambio: Cambio | null;
}

/**
 * The exchange the core sends with the Jev's credit (`keep ia jev`, pedido de 27/11/2026): the PTAX of `data` (the
 * Banco Central's selling rate at the close), the bank's spread and the IOF, and what a dollar costs in reais with
 * them, `fator` — the macOS app's `JevCambio`.
 */
export interface Cambio {
  data: string;
  ptax: number;
  spread: number;
  iof: number;
  fator: number;
}

/** `value` written the Brazilian way, with `places` decimals: "1.234,56". */
export function decimal(value: number, places: number): string {
  const [whole, fraction] = Math.max(0, value).toFixed(places).split(".");
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  return fraction ? `${grouped},${fraction}` : grouped;
}

/**
 * "R$ 1.234,56": an OpenRouter figure, which comes in dollars, in reais by the day's `cambio` — always two places, a
 * dot between thousands; in dollars while there is no PTAX yet. The macOS app's `UsageText.money`.
 */
export function money(usd: number, cambio: Cambio | null): string {
  if (!cambio) return dollars(usd);
  const v = Math.max(0, usd) * cambio.fator;
  if (v > 0 && v < 0.01) return "< R$ 0,01";
  return `R$ ${decimal(v, 2)}`;
}

/** "PTAX de venda de 26/11/2026: R$ 5,2351 · spread 2% · IOF 3,5% · R$ 5,5266 por dólar". */
export function cambioHelp(c: Cambio): string {
  const pct = (v: number) => `${decimal(v * 100, Math.abs(v * 100 - Math.round(v * 100)) < 1e-9 ? 0 : 1)}%`;
  const dia = c.data.split("-").reverse().join("/");
  return `PTAX de venda de ${dia}: R$ ${decimal(c.ptax, 4)} · spread ${pct(c.spread)} · IOF ${pct(c.iof)} · R$ ${decimal(c.fator, 4)} por dólar`;
}

/** Where the OpenRouter account buys credit. */
export const OPENROUTER_CREDITS_URL = "https://openrouter.ai/settings/credits";

export const accountLeft = (c: JevCredit) => Math.max(0, c.total - c.used);
export const keyLeft = (c: JevCredit) => (c.keyLimit === null ? null : Math.max(0, c.keyLimit - (c.keyUsed ?? 0)));
/** What the Jev can still spend: the smaller of the account's credit and its key's ceiling. */
export const available = (c: JevCredit) => {
  const key = keyLeft(c);
  return key === null ? accountLeft(c) : Math.min(key, accountLeft(c));
};
const share = (part: number, whole: number) => (whole > 0 ? Math.min(100, (part / whole) * 100) : 100);
/** How near the Jev is to stopping, from 0 to 100: the more spent of the account's credit and the key's ceiling. */
export const nearStop = (c: JevCredit) =>
  Math.max(share(c.used, c.total), c.keyLimit === null ? 0 : c.keyLimit > 0 ? share(c.keyUsed ?? 0, c.keyLimit) : 100);
/**
 * The Keep's spending as a bar, from 0 to 100 (pedido de 05/12/2026: "a barra de gasto do openrouter deve ser somente
 * o gasto com o keep"): what the Keep's key spent of its ceiling, or, without one, of the credit the account bought.
 * Null without the key's reading. The macOS app's `JevCredit.keepPercent`.
 */
export function keepPercent(c: JevCredit): number | null {
  if (c.keyUsed === null) return null;
  const whole = c.keyLimit ?? c.total;
  if (!(whole > 0)) return c.keyUsed > 0 ? 100 : 0;
  return Math.min(100, (Math.max(0, c.keyUsed) / whole) * 100);
}
/** "0,4%": a share with one place, and "menos de 0,1%" for what rounds to nothing. */
export function shareText(percent: number): string {
  if (percent > 0 && percent < 0.05) return "menos de 0,1%";
  return `${decimal(percent, 1)}%`;
}

/** "US$ 9,98": two places, a comma, and "< US$ 0,01" for what rounds to nothing. */
export function dollars(value: number): string {
  const v = Math.max(0, value);
  if (v > 0 && v < 0.01) return "< US$ 0,01";
  return `US$ ${v.toFixed(2).replace(".", ",")}`;
}
const usdText = dollars;

/** One of the Jev's counters: `spent` colours the figure and, with `bar`, is the bar; the figure the dollars beside it. */
export interface CreditRow {
  label: string;
  spent: number;
  bar: boolean;
  figure: number;
  /** How the figure reads aloud: "restam", "gastou". */
  says: string;
  help: string;
}

/**
 * "gasto", the Keep's: what the Keep's key spent, its bar against the key's
 * ceiling or, without one, against the credit the account bought; and "saldo",
 * what is left of the account's credit, every key's, with no bar: one needs it
 * to know whether the Jev will stop, and the account spends for more than the
 * Keep. The macOS app's `JevCredit.counters`.
 */
export function creditRows(c: JevCredit, cambio: Cambio | null = null): CreditRow[] {
  const dollars = (usd: number) => money(usd, cambio);
  const rows: CreditRow[] = [];
  const keep = keepPercent(c);
  if (c.keyUsed !== null && keep !== null) {
    rows.push({
      label: "gasto",
      spent: keep,
      bar: true,
      figure: Math.max(0, c.keyUsed),
      says: "gastou",
      help:
        c.keyLimit !== null
          ? `Gasto do Jev no Keep desta máquina: ${dollars(c.keyUsed)} do teto de ${dollars(c.keyLimit)} da chave do Keep; ` +
            `restam ${dollars(keyLeft(c) ?? 0)}`
          : `Gasto do Jev no Keep desta máquina: ${dollars(c.keyUsed)}, ${shareText(keep)} dos ${dollars(c.total)} de ` +
            "crédito comprado; a chave do Keep não tem teto",
    });
  }
  rows.push({
    label: "saldo",
    spent: share(c.used, c.total),
    bar: false,
    figure: accountLeft(c),
    says: "restam",
    help:
      "Saldo da conta no OpenRouter, de onde gastam o Keep e as outras chaves da conta: " +
      `restam ${dollars(accountLeft(c))} de ${dollars(c.total)} comprados`,
  });
  return rows;
}

/** The line under the Jev: what went wrong, or that it is measuring, and how old. */
export function jevNote(line: JevLine, nowMs: number): string | null {
  const parts: string[] = [];
  if (line.problem) parts.push(line.problem);
  else if (!line.credit) parts.push("medindo…");
  if (line.measuredAt !== null && nowMs / 1000 - line.measuredAt > STALE_AFTER_S) {
    parts.push(`medido ${agoText(line.measuredAt * 1000, nowMs)}`);
  }
  return parts.length ? parts.join(" · ") : null;
}

/** The Jev's tooltip: every spending in it is the Keep's alone (its key's and its book's); the account is a balance. */
export function jevHelp(line: JevLine, nowMs: number): string {
  const lines = ["Jev no OpenRouter: o gasto é só o do Keep desta máquina; o saldo é o da conta"];
  const c = line.credit;
  // In reais, the dollars beside (the OpenRouter's own figure); in dollars only, without a PTAX yet.
  const cambio = line.cambio;
  const dollars = (usd: number) => (cambio ? `${money(usd, cambio)} (${usdText(usd)})` : usdText(usd));
  if (c) {
    if (c.keyUsed !== null) {
      lines.push(
        `Gasto do Keep: ${dollars(c.keyUsed)}` +
          (c.keyLimit !== null ? ` de ${dollars(c.keyLimit)} do teto da chave` : " desde que a chave do Keep foi criada"),
      );
    }
    if (c.usedToday !== null) lines.push(`Gasto do Keep hoje: ${dollars(c.usedToday)}`);
    if (c.usedThisMonth !== null) lines.push(`Gasto do Keep no mês: ${dollars(c.usedThisMonth)}`);
  }
  if (line.spent30d !== null) lines.push(`Gasto do Keep em 30 dias: ${dollars(line.spent30d)}`);
  if (c) {
    lines.push(`Saldo da conta: ${dollars(accountLeft(c))} de ${dollars(c.total)} comprados`);
    if (c.keyLimit !== null) lines.push(`Pode gastar ainda: ${dollars(available(c))}`);
  }
  if (line.pending !== null && line.pending > 0) {
    lines.push(`Inclui ${dollars(line.pending)} de decisões desta máquina que o OpenRouter ainda não contou`);
  }
  lines.push(cambio ? cambioHelp(cambio) : "Sem a PTAX ainda: valores em dólares até a primeira cotação");
  if (line.measuredAt !== null) lines.push(`Medido ${agoText(line.measuredAt * 1000, nowMs)}`);
  return lines.join("\n");
}

/** The Jev as the core answered (`"jev": null` = no key here), or as stored: what does not read is no Jev. */
export function readJev(value: unknown): JevLine | null {
  if (typeof value !== "object" || value === null) return null;
  const v = value as Record<string, unknown>;
  const num = (x: unknown) => (typeof x === "number" && Number.isFinite(x) ? x : null);
  const c = v.credit as Record<string, unknown> | null | undefined;
  const credit =
    c && typeof c === "object" && num(c.total) !== null && num(c.used) !== null
      ? {
          total: num(c.total) as number,
          used: num(c.used) as number,
          keyLimit: num(c.keyLimit),
          keyUsed: num(c.keyUsed),
          usedToday: num(c.usedToday),
          usedThisMonth: num(c.usedThisMonth),
        }
      : null;
  const problem = typeof v.problem === "string" ? v.problem : null;
  if (!credit && !problem) return null;
  const k = v.cambio as Record<string, unknown> | null | undefined;
  const cambio =
    k && typeof k === "object" && typeof k.data === "string" && num(k.ptax) !== null && num(k.fator) !== null
      ? { data: k.data, ptax: num(k.ptax) as number, spread: num(k.spread) ?? 0, iof: num(k.iof) ?? 0, fator: num(k.fator) as number }
      : null;
  return { credit, measuredAt: num(v.measuredAt), problem, pending: num(v.pending), spent30d: num(v.spent30d), cambio };
}

// ------------------------------------------------------------------ the switches

/**
 * The footer's switches, as `keep ia automacao` answers: the Jev, which
 * decides each message's model, effort and whether it takes the Ponytail's
 * rules; the plugins in Claude and Codex (the Ponytail and the Impeccable);
 * and the skills the core writes into both (the PR-Agent, which reviews a PR
 * through `claude -p`; the Keep's, which teaches them to drive its tabs with
 * `keep`, on until turned off; the Segurança and the Engenharia). Null is not
 * installed on this machine, and the footer shows no switch for it. The macOS
 * app's `Automation`; each key is the core's name for it.
 */
export interface Automation {
  jev: boolean | null;
  ponytail: boolean | null;
  "pr-agent": boolean | null;
  keep: boolean | null;
  impeccable: boolean | null;
  seguranca: boolean | null;
  engenharia: boolean | null;
}
export type AutomationSwitch = keyof Automation;

/** How the footer names each switch, in the footer's order. */
export const AUTOMATION_TITLES: Record<AutomationSwitch, string> = {
  jev: "Jev",
  ponytail: "Ponytail",
  "pr-agent": "PR Agent",
  keep: "Keep",
  impeccable: "Impeccable",
  seguranca: "Segurança",
  engenharia: "Engenharia",
};

/** How a sentence names each switch: "o Jev", "a Segurança"; the Keep's is "a skill do Keep", not the app. */
export function automationNamed(which: AutomationSwitch): string {
  if (which === "keep") return "a skill do Keep";
  return (which === "seguranca" || which === "engenharia" ? "a " : "o ") + AUTOMATION_TITLES[which];
}

/**
 * The footer's row of each switch: the first holds who works for the AIs on
 * every message (the Jev, the Ponytail) and, beside them, the tools the AIs
 * take up when the work asks (the PR-Agent, the Keep's skill); the second, the
 * skills for design, security and engineering.
 */
export function automationRow(which: AutomationSwitch): 1 | 2 {
  return which === "impeccable" || which === "seguranca" || which === "engenharia" ? 2 : 1;
}

export function readAutomation(answer: unknown): Automation | null {
  if (typeof answer !== "object" || answer === null) return null;
  const a = answer as Record<string, unknown>;
  if (a.ok !== true) return null;
  const state = (key: string): boolean | null => {
    const item = a[key] as Record<string, unknown> | undefined;
    if (typeof item !== "object" || item === null || item.instalado !== true) return null;
    return item.ligado === true;
  };
  const keys = Object.keys(AUTOMATION_TITLES) as AutomationSwitch[];
  return Object.fromEntries(keys.map((k) => [k, state(k)])) as unknown as Automation;
}

/**
 * One of Claude's models, on or off in the footer (`keep ia modelos`, pedido de 02/12/2026): its family, as the core
 * and Claude Code's `availableModels` name it, and the name the footer shows. Off, neither the bar's menu, nor Claude
 * Code's `/model`, nor the Jev chooses it. The macOS app's `ModelSwitch`.
 */
export interface ModelSwitch {
  family: string;
  name: string;
  on: boolean;
}

/** The core's `modelos`, in its order; null when it has none (Claude Code never ran here). */
export function readModels(value: unknown): ModelSwitch[] | null {
  if (!Array.isArray(value)) return null;
  return value.flatMap((item: unknown) => {
    if (typeof item !== "object" || item === null) return [];
    const m = item as Record<string, unknown>;
    if (typeof m.familia !== "string" || typeof m.nome !== "string") return [];
    return [{ family: m.familia, name: m.nome, on: m.ligado !== false }];
  });
}

/** The family of a model's id or name (`claude-opus-5-5[1m]`, `Opus 5.5` → `opus`), as the core reads it. */
export function modelFamily(model: string): string | null {
  const lowered = model.toLowerCase();
  return ["fable", "opus", "sonnet", "haiku"].find((f) => lowered.includes(f)) ?? null;
}

/** Whether the switches let a conversation use `model`: yes without them, or for a model of no family they know. */
export function modelAllowed(model: string, switches: readonly ModelSwitch[] | null): boolean {
  const family = modelFamily(model);
  const item = family === null ? undefined : switches?.find((s) => s.family === family);
  return item === undefined || item.on;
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
