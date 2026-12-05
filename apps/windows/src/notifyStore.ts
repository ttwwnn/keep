// The system's notifications for what happens in a tab out of sight (notify.ts says what is news; the macOS app's
// Notifier does the same there). Sent by the oldest window only — every window reads the same tabs, and the person
// wants one toast — when the setting is on (Configurações, the menu of a tab's AI) and no Keep window in front shows
// that tab. The tab's name and what happened, never what the tab says. A click on one opens its tab, in the window
// that shows it, or in the one that sent it.

import { Window, getCurrentWindow } from "@tauri-apps/api/window";
import { isPermissionGranted, onAction, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import type { ClaudeActivity } from "./claude";
import { Gate, bodyOf, commands, idOf, said, turns, type CommandRun, type News, type Said } from "./notify";
import { activeTab, activeWorkspace, gui, select, tabLabel, tabsByWorkspace, update, workspaces } from "./store";
import { viewKey } from "./terminals";
import { isLeader, peers, windowLabel } from "./windowPeers";

const gate = new Gate();
/** The tab each notification this window sent was about, by its number. */
const sent = new Map<number, { workspace: string; tab: number }>();
let commandRuns = new Map<string, CommandRun>();
/** What each tab last said about itself; null before the first look, which is no news. */
let saidBefore: Map<string, Said> | null = null;
let asked = false;

/** Notifications on or off, for every window (the state they share). Turning them on asks the system, once. */
export function setNotifications(on: boolean): void {
  update((s) => void (s.notify = on));
  if (on) void permitted();
}

async function permitted(): Promise<boolean> {
  try {
    if (await isPermissionGranted()) return true;
    if (asked) return false;
    asked = true;
    return (await requestPermission()) === "granted";
  } catch {
    return false;
  }
}

/** The tab a pane's key belongs to: its workspace, the tab, and the tab's name as the row shows it. */
function tabOf(key: string): { workspace: string; tab: number; name: string } | null {
  for (const [workspace, tabs] of tabsByWorkspace.value) {
    const index = tabs.findIndex((t) => t.panes.some((p) => viewKey(workspace, p.id) === key));
    if (index >= 0) return { workspace, tab: tabs[index].root.id, name: tabLabel(workspace, tabs[index], index) };
  }
  return null;
}

/** Whether a Keep window in front shows this tab: this one, or another (asked of the system). */
async function looking(workspace: string, tab: number): Promise<boolean> {
  if (document.hasFocus() && activeWorkspace.value === workspace && activeTab.value?.root.id === tab) return true;
  for (const peer of peers.value) {
    const showing = peer.placement.showing;
    if (peer.label === windowLabel.value || showing?.workspace !== workspace || showing.tab !== tab) continue;
    const window = await Window.getByLabel(peer.label).catch(() => null);
    if (window && (await window.isFocused().catch(() => false))) return true;
  }
  return false;
}

async function post(news: readonly News[]): Promise<void> {
  if (news.length === 0 || !gui.value.notify || !isLeader.value) return;
  for (const item of news) {
    const tab = tabOf(item.key);
    if (!tab || (await looking(tab.workspace, tab.tab)) || !gate.admits(item, Date.now())) continue;
    if (!(await permitted())) return;
    const id = idOf(viewKey(tab.workspace, tab.tab));
    sent.set(id, { workspace: tab.workspace, tab: tab.tab });
    sendNotification({ id, title: tab.name, body: bodyOf(item.kind) });
  }
}

/** The turns read off the panes' screens (store.ts, every second). */
export function noteTurns(before: ReadonlyMap<string, ClaudeActivity>, after: ReadonlyMap<string, ClaudeActivity>): void {
  if (!isLeader.value) return;
  void post(turns(before, after));
}

const SAID: Record<number, ClaudeActivity | undefined> = { 2: "working", 3: "waitingForYou", 4: "done" };

/**
 * The daemon's list, as it came (store.ts): what the tabs said about themselves (`keep estado`), and the commands
 * that ran a while in front of a tab's shell and finished — not the tabs whose AI ran, whose turns are the news.
 */
export function noteListing(aiKeys: ReadonlySet<string>): void {
  const tabs: { key: string; busy: boolean; ai: boolean }[] = [];
  const saidNow = new Map<string, Said>();
  for (const w of workspaces.value) {
    for (const t of w.tabs) {
      const key = viewKey(w.name, t.id);
      if (t.finished) continue;
      tabs.push({ key, busy: t.busy, ai: aiKeys.has(key) });
      const activity = SAID[t.state];
      if (activity) saidNow.set(key, { activity, since: t.stateSince });
    }
  }
  const ran = commands(commandRuns, tabs, Date.now());
  commandRuns = ran.runs;
  const told = saidBefore ? said(saidBefore, saidNow) : [];
  saidBefore = saidNow;
  // What a tab said is the news of its command too: one notification, not two.
  const toldKeys = new Set(told.map((n) => n.key));
  if (isLeader.value) void post([...told, ...ran.news.filter((n) => !toldKeys.has(n.key))]);
}

/** A click on a notification this window sent opens its tab: in the window that shows it, or here. */
export function startNotifications(): void {
  if (gui.value.notify && isLeader.value) void permitted();
  void onAction(async (event) => {
    const target = event.notification ? sent.get(event.notification.id) : undefined;
    if (!target) return;
    const elsewhere = peers.value.find(
      (p) => p.label !== windowLabel.value && p.placement.showing?.workspace === target.workspace && p.placement.showing.tab === target.tab,
    );
    const window = elsewhere ? await Window.getByLabel(elsewhere.label).catch(() => null) : null;
    if (window) {
      await window.unminimize().catch(() => {});
      await window.setFocus().catch(() => {});
      return;
    }
    select(target.workspace, target.tab);
    const here = getCurrentWindow();
    await here.unminimize().catch(() => {});
    await here.setFocus().catch(() => {});
  }).catch(() => {});
}
