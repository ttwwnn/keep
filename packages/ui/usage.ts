// The AI accounts and their usage as the interface reads them (`keep ia uso`, docs/ia.md), and how they are said: the
// footer of the computer's apps (apps/windows/src/ia.ts, ui/UsageFooter.tsx) and the phone's (apps/android/src/
// rodape.tsx). The rules are the macOS app's (Model/AIUsage.swift), so every window says the same things about the
// same accounts. And the computer's memory, as `keep restauro memoria` measures it.

import type { CoreAnswer } from "./core";

export type Engine = "claude" | "codex" | "gemini";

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
  /** The account's own minutes per 1% of the week. Absent or null inherits the global setting. */
  minutesPerPercent?: number | null;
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
  /**
   * At its limit, as the core judges it: the five-hour or the weekly window at its end (99%: the service refuses there
   * before it says 100) before it starts over, or the service saying so (pedido de 10/12/2026). Absent from an older core.
   */
  noLimite?: boolean;
}

export const engineTitle = (engine: Engine) => ({ claude: "Claude", codex: "GPT", gemini: "Gemini" })[engine];

/**
 * An account is called by its place in the footer's list, "Consumo de IA",
 * from 1: "IA·2". Never by the order's own names for the accounts (asked for
 * 13/10/2026: "não use mais a nomenclatura principal e reserva, deve ser só
 * a posição das contas na lista"). The macOS app's `AIChoices.name(number:)`.
 */
export const iaName = (number: number) => `IA·${number}`;

/** "IA·2 · Claude": what the tabs call the account, then its service — the footer's tooltips. */
export const numberedName = (number: number, account: Account) => `${iaName(number)} · ${engineTitle(account.engine)}`;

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

/**
 * How old a reading is: "agora" (under 10 s), "há 40 s", "há 3 min", "há 2h" — the Mac's `UsageText.ago`. Written
 * beside the footer's readings, so a late one shows it (pedido de 10/12/2026).
 */
export function agoText(atMs: number, nowMs: number): string {
  const seconds = Math.floor((nowMs - atMs) / 1000);
  if (seconds < 10) return "agora";
  if (seconds < 60) return `há ${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `há ${minutes} min`;
  return `há ${Math.floor(minutes / 60)}h`;
}

export type Level = "normal" | "attention" | "critical";

/** The usage panel's thresholds: attention from 75, critical from 90. */
export const level = (percent: number): Level => (percent >= 90 ? "critical" : percent >= 75 ? "attention" : "normal");

/** A reading older than this, or none, is shown faded. */
export const STALE_AFTER_S = 15 * 60;

/** An account's windows with Fable's weekly one before the general "7d", as the footers show them. */
export function fableBeforeTotal<T extends { label: string }>(w: T[]): T[] {
  const total = w.findIndex((x) => x.label === "7d");
  const fable = w.findIndex((x) => x.label === "Fable");
  if (total < 0 || fable < total) return w;
  const out = [...w];
  [out[total], out[fable]] = [out[fable], out[total]];
  return out;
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
/** "US$ 9,98": two places, a comma, and "< US$ 0,01" for what rounds to nothing. */
export function dollars(value: number): string {
  const v = Math.max(0, value);
  if (v > 0 && v < 0.01) return "< US$ 0,01";
  return `US$ ${v.toFixed(2).replace(".", ",")}`;
}
const usdText = dollars;

export function jevSpendingFraction(line: JevLine): number | null {
  const limit = line.credit && (line.credit.keyLimit ?? line.credit.total);
  return line.spent30d !== null && limit !== null && limit > 0 ? Math.min(1, Math.max(0, line.spent30d / limit)) : null;
}

export function jevSpendingText(line: JevLine): string | null {
  return line.spent30d === null ? null : `Gasto em 30 dias: ${money(line.spent30d, line.cambio)}`;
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
 * through `claude -p`; the Segurança and the Engenharia); and the core's own
 * closing of the tabs that finished with nothing pending. Null is not
 * installed on this machine, and the footer shows no switch for it. The macOS
 * app's `Automation`; each key is the core's name for it.
 */
export interface Automation {
  jev: boolean | null;
  ponytail: boolean | null;
  "pr-agent": boolean | null;
  impeccable: boolean | null;
  seguranca: boolean | null;
  engenharia: boolean | null;
  "fechar-abas": boolean | null;
}
export type AutomationSwitch = keyof Automation;

/** How the footer names each switch, in the footer's order. */
export const AUTOMATION_TITLES: Record<AutomationSwitch, string> = {
  jev: "Jev",
  ponytail: "Ponytail",
  "pr-agent": "PR Agent",
  impeccable: "Impeccable",
  seguranca: "Segurança",
  engenharia: "Engenharia",
  "fechar-abas": "Fechar abas",
};

/** The skills' switches on the footer. The Fechar abas is the Keep's own, not a skill (pedido de 13/12/2026): no
 *  switch on the screen; `keep ia automacao fechar-abas` and the person's exceptions stay as they are. */
export const SKILL_SWITCHES = (Object.keys(AUTOMATION_TITLES) as AutomationSwitch[])
  .filter((key) => key !== "jev" && key !== "fechar-abas");

/** How a sentence names each switch: "o Jev", "a Segurança". */
export function automationNamed(which: AutomationSwitch): string {
  if (which === "fechar-abas") return "o fechamento das abas terminadas";
  return (which === "seguranca" || which === "engenharia" ? "a " : "o ") + AUTOMATION_TITLES[which];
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

// ------------------------------------------------------------------ the order and a tab's account

/**
 * Following the order of priority: the core puts the tab on the first
 * account in it that can take work — a GPT one too, when no Claude can —
 * and moves it on when that one cannot. Always this key, whatever it
 * resolves to now: naming the account would fix the tab on it.
 */
export const FOLLOW_ORDER = "claude:ordem";

export const orderPrefix = (engine: Engine) => (engine === "codex" ? "gpt" : engine);

export const keyOf = (engine: Engine, alias: string) => `${orderPrefix(engine)}:${alias}`;

/** Every key that names an account, one per name it has. */
export function accountKeys(account: Account): string[] {
  const names = account.aliases.length > 0 ? account.aliases : [account.alias];
  return names.map((name) => keyOf(account.engine, name));
}

/** The place in the list, from 1, of the account a key names (`claude:x`, `gpt:y`), or null when the list has no such account. */
export function numberOf(key: string | null | undefined, lines: readonly UsageLine[]): number | null {
  if (!key) return null;
  const at = lines.findIndex((l) => accountKeys(l.account).includes(key) || l.account.orderKey === key);
  return at < 0 ? null : at + 1;
}

/** What a refusal says, or that this core does not know the question yet (exit 2). */
export function refusalText(answer: CoreAnswer, what: string): string {
  if (answer._saida === 2) return `Esta versão do Keep ainda não sabe ${what}.`;
  return answer.detalhe || answer.motivo || `O keep saiu com ${answer._saida}.`;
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

/** The lines of `keep ia uso --json`, in the order's order; none from a refusal. */
export function usageLines(answer: CoreAnswer): UsageLine[] {
  if (answer.ok !== true || !Array.isArray(answer.linhas)) return [];
  return (answer.linhas as unknown[]).filter((l): l is UsageLine => {
    const a = (l as { account?: { engine?: unknown; key?: unknown; alias?: unknown } } | null)?.account;
    return !!a && (a.engine === "claude" || a.engine === "codex" || a.engine === "gemini") && typeof a.key === "string" && typeof a.alias === "string";
  });
}

/** The computer's memory, as `keep restauro memoria` measures it: what is in use of how much, and why it is tight. */
export interface Memory {
  used: number;
  total: number;
  /** In use, from 0 to 100. */
  percent: number;
  /** Why the core holds new conversations back (the kernel's pressure, too little left), or none. */
  tight: string | null;
  /** The live AI conversations, and how many the RAM allows. */
  live: number | null;
  ceiling: number | null;
  /** The kernel's memory pressure (1 normal, 2 alert, 4 critical); null where there is none, as on Windows. */
  pressure: number | null;
}

/** The RAM bar's colour: the kernel's pressure, as Activity Monitor paints it. In use counts the compressed memory, and a
 *  Mac with room to spare passed 75% (pedido de 21/12/2026: "está com bastante memória livre e já está amarelo"). */
export const memoryLevel = (m: Memory): Level =>
  m.pressure ? (m.pressure >= 4 ? "critical" : m.pressure >= 2 ? "attention" : "normal") : level(m.percent);

/**
 * `keep restauro memoria`'s answer read; none when it measured nothing. The RAM in use is its `usado`, summed as the
 * Mac's own bar sums it; an older core without it gives the total less the available, which on a Mac hardly moves.
 */
export function memoryOf(answer: Record<string, unknown>): Memory | null {
  const l = answer.leitura as { total?: unknown; disponivel?: unknown; usado?: unknown; pressao?: unknown } | undefined;
  if (!l || typeof l.total !== "number" || typeof l.disponivel !== "number" || l.total <= 0) return null;
  const used = Math.min(l.total, Math.max(0, typeof l.usado === "number" ? l.usado : l.total - l.disponivel));
  const n = (v: unknown) => (typeof v === "number" ? v : null);
  return {
    used,
    total: l.total,
    percent: (used / l.total) * 100,
    tight: typeof answer.aperto === "string" && answer.aperto ? answer.aperto : null,
    live: n(answer.vivas),
    ceiling: n(answer.teto),
    pressure: n(l.pressao) || null,
  };
}

/** "6,5 GB", one decimal, as the RAM bar says it. */
export const gigabytes = (bytes: number) =>
  `${(bytes / 1024 ** 3).toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} GB`;
