// The AI accounts and their usage as the interface reads them (`keep ia uso`, docs/ia.md), and how they are said: the
// footer of the computer's apps (apps/windows/src/ia.ts, ui/UsageFooter.tsx) and the phone's (apps/android/src/
// rodape.tsx). The rules are the macOS app's (Model/AIUsage.swift), so every window says the same things about the
// same accounts. And the computer's memory, as `keep restauro memoria` measures it.

import type { CoreAnswer } from "./core";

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
}

export const engineTitle = (engine: Engine) => (engine === "claude" ? "Claude" : "GPT");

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

/** The lines of `keep ia uso --json`, in the order's order; none from a refusal. */
export function usageLines(answer: CoreAnswer): UsageLine[] {
  if (answer.ok !== true || !Array.isArray(answer.linhas)) return [];
  return (answer.linhas as unknown[]).filter((l): l is UsageLine => {
    const a = (l as { account?: { engine?: unknown; key?: unknown; alias?: unknown } } | null)?.account;
    return !!a && (a.engine === "claude" || a.engine === "codex") && typeof a.key === "string" && typeof a.alias === "string";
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
}

/** `keep restauro memoria`'s answer read; none when it measured nothing. */
export function memoryOf(answer: Record<string, unknown>): Memory | null {
  const l = answer.leitura as { total?: unknown; disponivel?: unknown } | undefined;
  if (!l || typeof l.total !== "number" || typeof l.disponivel !== "number" || l.total <= 0) return null;
  const used = Math.max(0, l.total - l.disponivel);
  const n = (v: unknown) => (typeof v === "number" ? v : null);
  return {
    used,
    total: l.total,
    percent: (used / l.total) * 100,
    tight: typeof answer.aperto === "string" && answer.aperto ? answer.aperto : null,
    live: n(answer.vivas),
    ceiling: n(answer.teto),
  };
}

/** "6,5 GB", one decimal, as the RAM bar says it. */
export const gigabytes = (bytes: number) =>
  `${(bytes / 1024 ** 3).toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} GB`;
