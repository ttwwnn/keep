// What is news for a system notification about a tab out of sight, as the macOS app decides it (`TabEvent` in
// Model/Snapshots.swift): a Claude or Codex turn that ended, one that waits on the person, what a tab said about
// itself (`keep estado`), a long command that finished. Only which tab and what kind of thing — never what the tab
// says. Who is told, and when, is the store's (notifyStore.ts).

import type { ClaudeActivity } from "./claude";

export type NewsKind = "turnEnded" | "waitingForYou" | "commandEnded" | "finished";

/** A pane's or a tab's key (`viewKey`) and what happened there. */
export interface News {
  key: string;
  kind: NewsKind;
}

/** A command is news when it ends after running this long: a shorter one ends while the person still looks. */
export const LONG_COMMAND_MS = 30_000;
/** The same news about the same tab within this is the screen read mid-redraw, not a second turn. */
export const QUIET_MS = 20_000;

const byKey = (a: News, b: News) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0);

/**
 * The turns' news between two readings: a turn that ended — at work, or waiting on the work it handed off, before;
 * over now — and a question that came up. A pane not read before says nothing: the app has just started, or the
 * pane has just appeared, and neither is news.
 */
export function turns(before: ReadonlyMap<string, ClaudeActivity>, after: ReadonlyMap<string, ClaudeActivity>): News[] {
  const news: News[] = [];
  for (const [key, now] of after) {
    const was = before.get(key);
    if (was === undefined || was === now) continue;
    if (now === "done" && (was === "working" || was === "waitingForWorkflow")) news.push({ key, kind: "turnEnded" });
    else if (now === "waitingForYou") news.push({ key, kind: "waitingForYou" });
  }
  return news.sort(byKey);
}

/** What a tab said about itself: the colour it takes, and when it said it. */
export interface Said {
  activity: ClaudeActivity;
  since: number;
}

/**
 * What the tabs said about themselves (`keep estado`) that is news since the last look: done, or waiting on the
 * person (blocked), said anew — said on purpose, so news even with nothing said before it. `since` tells a second
 * "done" from the first.
 */
export function said(before: ReadonlyMap<string, Said>, after: ReadonlyMap<string, Said>): News[] {
  const news: News[] = [];
  for (const [key, now] of after) {
    const was = before.get(key);
    if (was && was.activity === now.activity && was.since === now.since) continue;
    if (now.activity === "done") news.push({ key, kind: "finished" });
    else if (now.activity === "waitingForYou") news.push({ key, kind: "waitingForYou" });
  }
  return news.sort(byKey);
}

/** A command running in front of a tab's shell: since when, and whether the tab's AI was seen meanwhile. */
export interface CommandRun {
  since: number;
  ai: boolean;
}

/**
 * The commands that ran a while in front of a tab's shell and have finished, and the runs to keep for the next look.
 * A tab whose AI was seen while its command ran is left out: its turns are the news, and its leaving is no command
 * finishing. A tab gone takes its run with it, unsaid.
 */
export function commands(
  runs: ReadonlyMap<string, CommandRun>,
  tabs: readonly { key: string; busy: boolean; ai: boolean }[],
  now: number,
): { runs: Map<string, CommandRun>; news: News[] } {
  const next = new Map<string, CommandRun>();
  const news: News[] = [];
  for (const tab of tabs) {
    const was = runs.get(tab.key);
    if (tab.busy) next.set(tab.key, { since: was?.since ?? now, ai: (was?.ai ?? false) || tab.ai });
    else if (was && !was.ai && !tab.ai && now - was.since >= LONG_COMMAND_MS) news.push({ key: tab.key, kind: "commandEnded" });
  }
  return { runs: next, news: news.sort(byKey) };
}

/** The same news about the same tab once in a while. */
export class Gate {
  private last = new Map<string, { kind: NewsKind; at: number }>();

  admits(news: News, now: number): boolean {
    const last = this.last.get(news.key);
    if (last && last.kind === news.kind && now - last.at < QUIET_MS) return false;
    this.last.set(news.key, { kind: news.kind, at: now });
    return true;
  }
}

/** What the notification says under the tab's name. */
export function bodyOf(kind: NewsKind): string {
  switch (kind) {
    case "turnEnded":
      return "Terminou o turno.";
    case "waitingForYou":
      return "Espera você.";
    case "commandEnded":
      return "O comando terminou.";
    case "finished":
      return "Concluído.";
  }
}

/** A tab's notification number: the same for the same tab, so a newer one takes the older one's place. A 31-bit hash. */
export function idOf(key: string): number {
  let h = 2166136261;
  for (let i = 0; i < key.length; i++) {
    h ^= key.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 1) || 1;
}
