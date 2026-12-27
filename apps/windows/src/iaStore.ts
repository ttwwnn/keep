// The AI layer's live state — the footer's lines, each tab's AI — and what
// the footer and the tabs' menus do.
//
// The core decides and does everything that touches an account (docs/ia.md):
// this keeps what it last said and asks it again on the contract's clock —
// usage every minute (the five minutes between readings of an account are
// the core's), the login files every two seconds, the tabs every five while
// the window is in front, the order of priority every half minute, the
// worktrees' index every two minutes (and, after it, the sweep of the worktrees
// of tabs that closed without the question). None of them overlaps itself.

import { computed, signal } from "@preact/signals";
import * as api from "./api";
import type { CoreAnswer, TabInfo } from "./api";
import {
  automationNamed,
  FOLLOW_ORDER,
  adopt,
  fresh,
  holding,
  isValidKey,
  lineId,
  menuRows,
  moved,
  orderKeyOf,
  programKind,
  provenKey,
  readAutomation,
  readJev,
  readModels,
  readStoredLines,
  readSwitch,
  refusalText as refusal,
  removalQuestion,
  runsAI,
  switchAnswered,
  switchRead,
  switchShowsOff,
  switchTurned,
  warningSaid,
  warningShown,
  type Automation,
  type AutomationSwitch,
  type Engine,
  type FooterWarning,
  type JevLine,
  type MenuRow,
  type ModelSwitch,
  type ProgramKind,
  type SwitchHold,
  type TabAI,
  type UsageLine,
} from "./ia";
import { startChores } from "./iaChores";
import { setUpAccountHook } from "./iaHooks";
import type { RootTab } from "./layout";
import {
  activeTab,
  activeWorkspace,
  ask,
  daemonError,
  gui,
  holdTabName,
  iaInfo,
  info,
  loaded,
  log,
  notice,
  preserveTabName,
  refresh,
  say,
  select,
  statusLineSetup,
  workspaces,
} from "./store";
import { viewKey } from "./terminals";
import { isLeader } from "./windowPeers";

// ------------------------------------------------------------------ state

const LINES_KEY = "keep.ia.linhas";
const JEV_KEY = "keep.ia.jev";
const FOLDED_KEY = "keep.ia.rodapeRecolhido";
const SKILLS_KEY = "keep.ia.skillsExpandidas";
/** The episode of the warning put away with its × (`aviso_ate`), never its words. */
const DISMISSED_KEY = "keep.ia.avisoDispensado";

export const iaAvailable = computed(() => iaInfo.value?.available === true);
/** The footer's lines, in the order of priority. */
export const usageLines = signal<UsageLine[]>([]);
/** What the Jev can still spend on OpenRouter; null when this machine has no key of the Jev's. */
export const jev = signal<JevLine | null>(readStoredJev());
/** The Jev's, the Ponytail's and the PR-Agent's switches; null until the core has said. */
export const automation = signal<Automation | null>(null);
/** Claude's models, each on or off (`keep ia modelos`); null until the core has said, or without Claude Code here. */
export const claudeModels = signal<ModelSwitch[] | null>(null);
/** A round somebody asked for is running. */
export const measuring = signal(false);
/** What the footer has to say for a moment: a change the core refused. */
export const usageNotice = signal<string | null>(null);
/** What the last round of `keep ia sincronizar` said of tabs moved without being asked, and which episode. */
const warningNow = signal<FooterWarning>({ text: null, episode: null });
/** The episode of that warning put away with its ×: kept across restarts, as the footer's lines are. */
const dismissedWarning = signal<string | null>(null);
/**
 * Tabs the core took off their account without being asked — a weekly cap, the order changed — with why and how to
 * undo it; said for as long as the core says it (`keep ia sincronizar`, an hour), unless put away with its ×.
 */
export const accountWarning = computed(() => warningShown(warningNow.value, dismissedWarning.value));

/** The warning's ×: away until the core says another episode. Only the words go; the tabs stay where they are. */
export function dismissAccountWarning(): void {
  const episode = warningNow.value.episode;
  if (accountWarning.value === null || episode === null) return;
  dismissedWarning.value = episode;
  if (!persists()) return;
  try {
    localStorage.setItem(DISMISSED_KEY, episode);
  } catch {
    /* put away until the app restarts */
  }
}
/** Another tool switches the global login (the author's kit): the core defers to it. */
export const externalManager = signal(false);
/** The footer folded to one line per account. A convenience of this machine's. */
export const footerFolded = signal(readFlag(FOLDED_KEY));
export const skillsExpanded = signal(readFlag(SKILLS_KEY));
/** A clock for "recomeça em…": every half minute is often enough. */
export const usageClock = signal(Date.now());
/** Each tab's AI as the core last reported it, by pane (`viewKey`). */
export const tabAIs = signal<ReadonlyMap<string, TabAI>>(new Map());
/** Choices the core has just said yes to, shown until it reports the tab again. */
const notes = signal<ReadonlyMap<string, { key: string; at: number }>>(new Map());

function readFlag(key: string): boolean {
  try {
    return localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}

function readStoredJev(): JevLine | null {
  try {
    const raw = localStorage.getItem(JEV_KEY);
    return raw ? readJev(JSON.parse(raw)) : null;
  } catch {
    return null;
  }
}

let jevGeneration = 0;

/** Ask the core about the Jev; a failure leaves the footer as it was, and nothing else waits on it. */
async function askJev(args: string[]): Promise<void> {
  try {
    const generation = jevGeneration;
    const answer = await api.iaAsk(["ia", "jev", ...args, "--json"]);
    if (generation === jevGeneration) applyJev(answer);
  } catch {
    /* asked again at the next round */
  }
}

/** Switches turned and not yet answered: a look at the files does not put back what they show meanwhile. */
let turning = 0;

/** The switches as the core finds them, the models' with them; a failure leaves them as they were. */
async function askAutomation(): Promise<void> {
  try {
    const answer = await api.iaAsk(["ia", "automacao", "--json"]);
    const next = readAutomation(answer);
    if (next && turning === 0 && JSON.stringify(next) !== JSON.stringify(automation.value)) automation.value = next;
    const models = answer.ok === true ? readModels(answer.modelos) : undefined;
    if (models !== undefined && JSON.stringify(models) !== JSON.stringify(claudeModels.value)) {
      claudeModels.value = models;
    }
  } catch {
    /* asked again at the next change of the files */
  }
}

/** One switch, turned: shown at once, written by the core behind it. What it refuses is taken back and said. */
export function toggleAutomation(which: AutomationSwitch): void {
  const now = automation.value;
  const on = now?.[which];
  if (!now || on === null || on === undefined) return;
  automation.value = { ...now, [which]: !on };
  turning += 1;
  noticeTicket += 1;
  usageNotice.value = null;
  const name = automationNamed(which);
  void (async () => {
    try {
      const answer = await api.iaAsk(["ia", "automacao", which, on ? "desligar" : "ligar", "--json"]);
      if (answer.ok !== true) throw new Error(refusal(answer, `${on ? "desligar" : "ligar"} ${name}`));
      const state = readAutomation(answer);
      if (state && turning === 1) automation.value = state;
    } catch (error) {
      sayInFooter(`Não deu para ${on ? "desligar" : "ligar"} ${name}: ${error instanceof Error ? error.message : String(error)}`);
      automation.value = now;
      signature = null;
    } finally {
      turning -= 1;
    }
  })();
}

/** The OpenRouter reading is absent without a key. The Jev's switch is tracked separately. */
function applyJev(answer: CoreAnswer): void {
  if (answer.ok !== true || !("jev" in answer)) return;
  const next = readJev(answer.jev);
  if (JSON.stringify(next) === JSON.stringify(jev.value)) return;
  jev.value = next;
  if (!persists()) return;
  try {
    if (next) localStorage.setItem(JEV_KEY, JSON.stringify(next));
    else localStorage.removeItem(JEV_KEY);
  } catch {
    /* a convenience */
  }
}

function persists(): boolean {
  return iaInfo.value !== null && !iaInfo.value.testHome;
}

function remember(): void {
  if (!persists()) return;
  try {
    localStorage.setItem(LINES_KEY, JSON.stringify(usageLines.value));
  } catch {
    /* the footer still works; it opens empty next time */
  }
}

export function toggleFooter(): void {
  footerFolded.value = !footerFolded.value;
  writeFlag(FOLDED_KEY, footerFolded.value);
}

export function toggleSkills(): void {
  skillsExpanded.value = !skillsExpanded.value;
  writeFlag(SKILLS_KEY, skillsExpanded.value);
}

function writeFlag(key: string, value: boolean): void {
  try {
    localStorage.setItem(key, value ? "1" : "0");
  } catch {
    /* a convenience */
  }
}

const daemonUp = () => loaded.value && daemonError.value === null;
const inFront = () => document.visibilityState === "visible" && document.hasFocus();

/** Something said in a box with one button. */
function tell(title: string, message: string): Promise<unknown> {
  return ask({ title, message, buttons: [{ label: "OK", value: "ok", primary: true }] });
}

// ------------------------------------------------------------------ the accounts and their usage

let inFlight = false;
let clickPending = false;
let lastClick = 0;
export const minutesPerPercent = signal<number | null>(null);
let minutesPerPercentAsOf = 0;
/** Accounts found while a round was running, owed a reading of their own. */
const owed = new Set<string>();

/** A round's lines, onto what the footer shows: the accounts worth measuring now are handed back. */
function applyLines(answer: CoreAnswer, askedAt: number): UsageLine[] {
  if (answer.ok !== true || !Array.isArray(answer.linhas)) return [];
  if (askedAt >= minutesPerPercentAsOf) {
    minutesPerPercentAsOf = askedAt;
    minutesPerPercent.value = typeof answer.tempo1pct === "number" ? answer.tempo1pct : null;
  }
  externalManager.value = answer.gerenteExterno === true;
  const previous = usageLines.value;
  const next = holding(adopt(previous, answer.linhas as UsageLine[]), heldOrder);
  const found = fresh(previous, next);
  if (JSON.stringify(next) !== JSON.stringify(previous)) {
    usageLines.value = next;
    remember();
  }
  // A switch whose turns were all answered before this was asked shows, from now on, what the core read.
  for (const pending of [offPending, fableOffPending]) pending.value = released(pending.value, askedAt);
  return found;
}

/** The switches held, once a reading asked at `askedAt` has come in: the ones it settles let go. */
function released(holds: ReadonlyMap<string, SwitchHold>, askedAt: number): ReadonlyMap<string, SwitchHold> {
  const next = new Map<string, SwitchHold>();
  for (const [id, hold] of holds) {
    const kept = switchRead(hold, askedAt);
    if (kept) next.set(id, kept);
  }
  return next.size === holds.size ? holds : next;
}

/** One round of readings: every account due, or `only` this one, now. */
async function measure(clicked: boolean, only?: string): Promise<void> {
  if (!iaAvailable.value) return;
  if (inFlight) {
    if (only) owed.add(only);
    return;
  }
  inFlight = true;
  if (clicked) measuring.value = true;
  try {
    const args = ["ia", "uso"];
    if (clicked) args.push("--agora");
    if (only) args.push(`--conta=${only}`);
    args.push("--json");
    const askedAt = Date.now();
    applyLines(await api.iaAsk(args), askedAt);
    // The Jev's credit in the rounds of everybody's usage, not in one for a
    // login just made: the core keeps its own cadence, as for the accounts.
    if (!only) await askJev(clicked ? ["--agora"] : []);
  } catch {
    // The footer keeps what it had; the next tick asks again.
  } finally {
    inFlight = false;
    measuring.value = false;
    const next = owed.values().next();
    if (!next.done) {
      owed.delete(next.value);
      void measure(false, next.value);
    } else if (clickPending) {
      clickPending = false;
      measureNow();
    }
  }
}

/** The footer's refresh: every account, now — within reason. */
export function measureNow(): void {
  if (Date.now() - lastClick < 15_000) return;
  if (inFlight) {
    // Not dropped: run as soon as the round in flight lands.
    clickPending = true;
    measuring.value = true;
    return;
  }
  lastClick = Date.now();
  void measure(true);
}

let signature: string | null = null;
let looking = false;
let lookOwed = false;

/**
 * A glance at the files the logins live in. Changed — a login added or
 * renewed, the order rewritten — the accounts are read again, without the
 * network, and whatever is new among them measured now.
 */
async function look(force: boolean, measureFound = true): Promise<void> {
  if (!iaAvailable.value) return;
  if (looking) {
    // A reading asked for while another is out (a switch just answered, the order let go) is owed, not dropped: the
    // one out may have been asked before the core wrote.
    if (force) lookOwed = true;
    return;
  }
  looking = true;
  try {
    const now = await api.iaSignature();
    if (!force && now === signature) return;
    signature = now;
    const askedAt = Date.now();
    const found = applyLines(await api.iaAsk(["ia", "uso", "--cache", "--json"]), askedAt);
    if (measureFound) for (const line of found) void measure(false, orderKeyOf(line.account));
    // The Jev as the core has it: a connection just made, or a key gone.
    await askJev(["--cache"]);
    // The switches, from the files the Jev and the AIs read them in.
    await askAutomation();
  } catch {
    /* asked again in two seconds */
  } finally {
    looking = false;
    if (lookOwed) {
      lookOwed = false;
      void look(true, false);
    }
  }
}

// ------------------------------------------------------------------ the order

let movesPending = 0;
/** The order shown ahead of the core while the arrows are, line by line, and until when. */
let heldOrder: string[] | null = null;
let heldUntil = 0;
/** One move at a time, in the order clicked: each is a step from where the last left it. */
let moves: Promise<void> = Promise.resolve();
let noticeTicket = 0;

/** The × of what the footer says for a moment: it goes now, and nothing brings it back but something new to say. */
export function dismissNotice(): void {
  noticeTicket += 1;
  usageNotice.value = null;
}

function sayInFooter(text: string): void {
  const ticket = ++noticeTicket;
  usageNotice.value = text;
  setTimeout(() => {
    if (noticeTicket === ticket) usageNotice.value = null;
  }, 12_000);
}

/** One place up (-1) or down (1) the order: shown at once, asked of the core behind it. */
export function moveOrder(line: UsageLine, step: number): void {
  const next = moved(usageLines.value, lineId(line), step);
  if (next === usageLines.value) return;
  const key = orderKeyOf(line.account);
  if (!isValidKey(key)) return;
  usageLines.value = next;
  heldOrder = next.map(lineId);
  heldUntil = Date.now() + 10_000;
  movesPending += 1;
  noticeTicket += 1;
  usageNotice.value = null;
  moves = moves.then(async () => {
    try {
      // `--por=setas`: the core writes down every change of the order and where it came from.
      const answer = await api.iaAsk(["ia", "ordem", "mover", key, step < 0 ? "cima" : "baixo", "--por=setas", "--json"]);
      if (answer.ok !== true) throw new Error(refusal(answer, "mudar a ordem"));
    } catch (error) {
      // Taken back by reading the order as the core has it.
      heldOrder = null;
      sayInFooter(`Não deu para mudar a ordem: ${error instanceof Error ? error.message : String(error)}`);
      void look(true, false);
    } finally {
      movesPending -= 1;
      if (movesPending === 0) releaseLater();
    }
  });
}

export async function editMinutesPerPercent(current: number, key: string | undefined, title: string): Promise<void> {
  if (key && (!key.startsWith("claude:") || !isValidKey(key) || key === FOLLOW_ORDER)) return;
  const result = await ask({
    title,
    message: "Tempo para gastar 1% da semana. Digite minutos (120) ou horas e minutos (1h30). Zero desliga a reserva.",
    fields: [{ name: "minutes", label: "Tempo de 1% (minutos)", value: String(current) }],
    buttons: [
      { label: "Cancelar", value: "cancel" },
      { label: key ? "Herdar global" : "Usar padrão", value: "default" },
      { label: "Guardar", value: "save", primary: true },
    ],
  });
  if (!result || result.button === "cancel") return;
  const value = result.button === "default" ? "padrao" : result.values.minutes;
  moves = moves.then(async () => {
    try {
      const answer = await api.iaAsk(["ia", "ordem", "tempo-1pct", value, ...(key ? [key] : []), "--json"]);
      if (answer.ok !== true) throw new Error(refusal(answer, "ajustar o tempo de 1%"));
    } catch (error) {
      sayInFooter(`Não deu para ajustar o tempo de 1%: ${error instanceof Error ? error.message : String(error)}`);
    }
    void look(true, false);
  });
}

/** The account switches turned and not answered yet, by line: shown at once, the core's word after. */
export const offPending = signal<ReadonlyMap<string, SwitchHold>>(new Map());

/** The same, for each account's Fable switch. */
export const fableOffPending = signal<ReadonlyMap<string, SwitchHold>>(new Map());

/** Whether the account's switch shows on. */
export const accountOn = (line: UsageLine): boolean =>
  !switchShowsOff(offPending.value.get(lineId(line)), line.account.off === true);

/** Whether the account's Fable switch shows on. */
export const fableOn = (line: UsageLine): boolean =>
  !switchShowsOff(fableOffPending.value.get(lineId(line)), line.account.fableOff === true);

/** One turn of a switch at a time, in the order pressed (the Mac's queue): the core ends with the last one pressed. */
let turns: Promise<void> = Promise.resolve();

function hold(pending: typeof offPending, id: string, next: SwitchHold | undefined): void {
  const all = new Map(pending.value);
  if (next) all.set(id, next);
  else all.delete(id);
  pending.value = all;
}

/**
 * An account's switch, or (`fable`) its Fable's: off keeps it and its measuring, and no conversation outside Fable (or
 * in Fable) uses it (the core moves the tabs off it). Shown at once, and held until the core's word is read
 * (`SwitchHold`); what the core refuses is said.
 */
export function setAccountOff(line: UsageLine, off: boolean, fable = false): Promise<void> {
  const key = orderKeyOf(line.account);
  if (!isValidKey(key)) return Promise.resolve();
  const id = lineId(line);
  const pending = fable ? fableOffPending : offPending;
  hold(pending, id, switchTurned(pending.value.get(id), off));
  const what = fable ? "o Fable da conta" : "a conta";
  turns = turns.then(async () => {
    let ok = false;
    try {
      const answer = await api.iaAsk(["ia", "ordem", off ? "desligar" : "ligar", key, ...(fable ? ["--fable"] : []), "--json"]);
      if (answer.ok !== true) throw new Error(refusal(answer, `${off ? "desligar" : "ligar"} ${what}`));
      ok = true;
    } catch (error) {
      sayInFooter(`Não deu para ${off ? "desligar" : "ligar"} ${what}: ${error instanceof Error ? error.message : String(error)}`);
    } finally {
      hold(pending, id, switchAnswered(pending.value.get(id), ok, Date.now()));
      void look(true, false);
    }
  });
  return turns;
}

/** Accounts being deleted, by their key in the order: their bin has nothing to press until the core answers. */
export const removing = signal<ReadonlySet<string>>(new Set());

/**
 * Delete an account from the Keep — the footer's bin (pedido de 04/12/2026: "era pra ter um botão para excluir com um
 * popup de confirmação"). The core says first what it would do, in the words of the question (`keep ia contas excluir
 * --seco`, the same as on the Mac): which account, what leaves this computer, where its tabs go, and whether it is the
 * last of its service. Only a yes deletes it; "Cancelar" is the button Enter answers. How it went is said in the footer.
 */
export async function removeAccount(key: string): Promise<void> {
  const openRouter = key === "openrouter";
  if ((!openRouter && (!isValidKey(key) || key === FOLLOW_ORDER)) || removing.value.has(key)) return;
  const command = openRouter ? ["ia", "jev", "desconectar"] : ["ia", "contas", "excluir", key];
  const action = openRouter ? "apagar a chave" : "excluir a conta";
  // Hold the slot from the plan through the answer, so two clicks cannot race the confirmation.
  removing.value = new Set([...removing.value, key]);
  let confirmed = false;
  try {
    const plan = await api.iaAsk([...command, "--seco", "--json"]);
    if (plan.ok !== true) throw new Error(refusal(plan, action));
    const question = removalQuestion(plan, key);
    if (!question) throw new Error("O keep ia não disse o que a exclusão faria.");
    const result = await ask({
      title: question.title,
      message: question.detail,
      buttons: [
        { label: "Cancelar", value: "cancel", primary: true },
        { label: question.action, value: "remove", danger: true },
      ],
    });
    if (result?.button !== "remove") return;
    confirmed = true;
    sayInFooter(openRouter ? "Apagando a chave do OpenRouter…" : "Excluindo a conta…");
    const args = openRouter
      ? [...command, "--confirmar", "--json"]
      : ["ia", "contas", "excluir", question.key, ...(question.last ? ["--ultima"] : []), "--json"];
    const answer = await api.iaAsk(args);
    if (answer.ok !== true) throw new Error(refusal(answer, action));
    if (openRouter) {
      jevGeneration++;
      applyJev(answer);
    }
    sayInFooter(typeof answer.feito === "string" && answer.feito ? answer.feito : "A conta saiu do Keep.");
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    if (confirmed) sayInFooter(`Não deu para ${action}: ${detail}`);
    else await tell(`Não dá para ${action}`, detail);
  } finally {
    const next = new Set(removing.value);
    next.delete(key);
    removing.value = next;
    if (confirmed) void look(true, false);
  }
}

/** Stop holding the order once the last move is answered and the hold has run out: the core's word is the last. */
function releaseLater(): void {
  const until = heldUntil;
  setTimeout(() => {
    if (heldUntil !== until || movesPending > 0 || heldOrder === null) return;
    heldOrder = null;
    void look(true, false);
  }, Math.max(0, until - Date.now()) + 50);
}

// ------------------------------------------------------------------ signing in

let signingIn = false;

/**
 * A login to another account, the Jev's connection to OpenRouter or the Gemini
 * (in the folder of the tab `beside`), in a new tab of the workspace in front;
 * that tab comes forward.
 */
export async function signIn(
  engine: Engine | "openrouter" | "gemini",
  beside?: { workspace: string; tab: number },
): Promise<void> {
  if (signingIn) return;
  signingIn = true;
  const failed = engine === "gemini" ? "Não deu para abrir o Gemini" : "Não deu para abrir o login";
  const workspace =
    beside?.workspace ?? activeWorkspace.value ?? workspaces.value[0]?.name ?? (info.value?.home.split(/[\\/]/).pop() || "keep");
  try {
    const service = engine === "codex" ? "gpt" : engine;
    const tab = beside ? [`--aba=${beside.tab}`] : [];
    const answer = await api.iaAsk(["ia", "entrar", service, `--ws=${workspace}`, ...tab, "--json"]);
    if (answer.ok === true && typeof answer.ws === "string" && typeof answer.aba === "number") {
      await refresh();
      select(answer.ws, answer.aba);
      return;
    }
    await tell(failed, refusal(answer, engine === "gemini" ? "abrir o Gemini" : "abrir o login"));
  } catch (error) {
    await tell(failed, String(error));
  } finally {
    signingIn = false;
  }
}

// ------------------------------------------------------------------ each tab's AI

let readingTabs = false;

/** Ask the core which AI and account each tab runs on. */
export async function readTabs(): Promise<void> {
  if (!iaAvailable.value || !daemonUp() || readingTabs) return;
  readingTabs = true;
  const asked = Date.now();
  try {
    const answer = await api.iaAsk(["ia", "abas", "--json"]);
    if (answer.ok !== true || !Array.isArray(answer.ia)) return;
    // Tab numbers are one daemon's: an answer about another is about other tabs.
    const keepd = answer.keepd as { pid?: number } | undefined;
    const ours = Number.parseInt(gui.value.daemon.split("-")[0] ?? "", 10);
    if (keepd?.pid && Number.isFinite(ours) && ours > 0 && keepd.pid !== ours) return;
    const next = new Map<string, TabAI>();
    for (const entry of answer.ia as TabAI[]) {
      if (typeof entry?.workspace !== "string" || typeof entry.aba !== "number") continue;
      if (typeof entry.conta !== "string" || !isValidKey(entry.conta)) continue;
      next.set(viewKey(entry.workspace, entry.aba), { ...entry, provada: provenKey(entry.provada) });
    }
    const before = tabAIs.value;
    const same = next.size === before.size && [...next].every(([k, v]) => JSON.stringify(before.get(k)) === JSON.stringify(v));
    if (!same) tabAIs.value = next;
    // A choice noted before this question was asked gives way to what the core says now.
    const kept = new Map([...notes.value].filter(([, note]) => note.at > asked));
    if (kept.size !== notes.value.size) notes.value = kept;
  } catch {
    /* asked again in five seconds */
  } finally {
    readingTabs = false;
  }
}

export interface TabAccount {
  /** The choice: `claude:ordem`, or an account's key; null when no AI runs. */
  key: string | null;
  /** The account it runs on now, when the core said. */
  running: string | null;
  program: ProgramKind;
  /** Where the choice came from: what was just asked, the core, or the default for the program. */
  source: "note" | "core" | "default" | null;
  /** The account its Claude last answered on, when the core could prove it: kept through a note, since a switch just made is exactly when it tells something. */
  proven: string | null;
}

/** The AI and account a pane runs on, as far as the window knows. */
export function tabAccount(workspace: string, pane: TabInfo): TabAccount {
  const id = viewKey(workspace, pane.id);
  const entry = tabAIs.value.get(id);
  // The core looked at the process holding the tab (List3): a Claude Code run
  // by `node`, or a tab that follows the order and runs on Codex now, is what
  // the core says it is. Without its word, the daemon's name for the process.
  const program: ProgramKind = entry ? { kind: entry.agente } : programKind(pane.command, pane.title);
  if (!runsAI(program)) return { key: null, running: null, program, source: null, proven: null };
  const proven = entry?.provada ?? null;
  const note = notes.value.get(id);
  if (note) return { key: note.key, running: null, program, source: "note", proven };
  if (entry) return { key: entry.conta, running: entry.atual, program, source: "core", proven };
  const key = program.kind === "claude" ? FOLLOW_ORDER : program.kind === "codex" ? "gpt:principal" : null;
  return { key, running: null, program, source: key ? "default" : null, proven: null };
}

/**
 * The account the tab in front is on, for the footer's dot: only one the core
 * reported (or just said yes to) for the program actually on screen — an old
 * Claude record must not light a new Codex.
 */
export const selectedAccount = computed<{ key: string | null; running: string | null }>(() => {
  const ws = activeWorkspace.value;
  const tab = activeTab.value;
  const none = { key: null, running: null };
  if (!ws || !tab) return none;
  const account = tabAccount(ws, tab.root);
  if (account.source !== "note" && account.source !== "core") return none;
  if (account.program.kind !== "claude" && account.program.kind !== "codex") return none;
  const prefix = account.program.kind === "codex" ? "gpt:" : "claude:";
  // Following the order, the account in use is the one it runs on now, of
  // whichever service; not knowing that, only Claude's global login.
  if (account.key === FOLLOW_ORDER) {
    if (account.running) return account.running.startsWith(prefix) ? { key: account.key, running: account.running } : none;
    return prefix === "claude:" ? { key: account.key, running: null } : none;
  }
  return account.key?.startsWith(prefix) ? { key: account.key, running: account.running } : none;
});

const switching = new Set<string>();

/**
 * Where a tab's AI was chosen, for the core's record of who put a tab on an account (`--por`): the tab's own chevron,
 * or the one on the workspace's header, which is the general tab's.
 */
export type ChoiceOrigin = "menu" | "cabecalho";

/**
 * Put a tab's AI on another account. A tab at work is not interrupted without
 * a yes: the core says it is busy, the question goes up, and a yes asks
 * again, allowed to interrupt. An account without a login of its own for
 * tabs gets one in a tab the core opens, which comes forward; anything else
 * refused is said, in the core's words.
 */
export async function chooseAccount(
  workspace: string,
  tab: number,
  key: string,
  label: string,
  tabName: string,
  origin: ChoiceOrigin = "menu",
  interrupting = false,
): Promise<void> {
  if (!isValidKey(key)) return;
  const id = viewKey(workspace, tab);
  if (switching.has(id)) return;
  switching.add(id);
  // The program that comes up may announce another title: the tab goes on
  // being called what it was, and keeps the name afterwards.
  holdTabName(workspace, tab, tabName);
  const working = `Passando a aba “${tabName}” para ${label}…`;
  say(working, 45);
  let answer: CoreAnswer | null = null;
  let error = "";
  try {
    const args = ["ia", "trocar", `--ws=${workspace}`, `--aba=${tab}`, `--para=${key}`, `--por=${origin}`];
    if (interrupting) args.push("--interromper");
    args.push("--json");
    answer = await api.iaAsk(args);
  } catch (e) {
    error = String(e);
  } finally {
    switching.delete(id);
    if (notice.value === working) notice.value = null;
  }
  const outcome = readSwitch(answer, error, interrupting);
  // A switch made, or waiting on a login: the name stays with the tab. A
  // refusal changes nothing, and the tab goes back to what its program says.
  if (outcome.kind === "done" || outcome.kind === "login") preserveTabName(workspace, tab, tabName);
  holdTabName(workspace, tab, null);
  switch (outcome.kind) {
    case "done":
      notes.value = new Map(notes.value).set(id, { key, at: Date.now() });
      // In the window's words, not the core's: the core names the account
      // by the order's own names, and here an account is its place in the list.
      log(`ia: ${workspace}/${tab} → ${key}: ${outcome.text}`);
      say(key === FOLLOW_ORDER ? `Aba “${tabName}” segue a ordem de prioridade` : `Aba “${tabName}” passou para ${label}`);
      void refresh();
      setTimeout(() => void readTabs(), 1500);
      return;
    case "busy": {
      const result = await ask({
        title: `A aba “${tabName}” está ocupada`,
        message: `${outcome.detail}\n\nPassar agora para ${label} interrompe o que ela está fazendo.`,
        buttons: [
          { label: "Cancelar", value: "cancel" },
          { label: "Interromper e trocar agora", value: "go", danger: true, primary: true },
        ],
      });
      if (result?.button === "go") await chooseAccount(workspace, tab, key, label, tabName, origin, true);
      return;
    }
    case "login":
      // Not a failure: the account has no login of its own for a tab yet,
      // the core opened one in a tab, and switches this one when it is
      // through. That tab is where the person goes next.
      if (outcome.tab !== null) {
        await refresh();
        select(outcome.workspace ?? workspace, outcome.tab);
      }
      await tell(`Falta aprovar ${label} no navegador`, outcome.detail);
      return;
    case "failed":
      await tell("Não deu para trocar a IA da aba", outcome.detail);
  }
}

/** The tab's menu as it stands now, and what choosing a row of it does. */
export function accountMenu(
  workspace: string,
  tab: RootTab,
  tabName: string,
  origin: ChoiceOrigin = "menu",
): { rows: MenuRow[]; choose: (row: MenuRow) => void } {
  // Fresh for the next time it opens; this one is built from what is known now.
  void readTabs();
  const account = tabAccount(workspace, tab.root);
  const rows = menuRows(usageLines.value, account.key, account.program, account.running);
  const choose = (row: MenuRow) => {
    // What the tab is on already is no change: nothing is asked.
    if (!row.key || row.key === account.key) return;
    void chooseAccount(workspace, tab.root.id, row.key, row.label, tabName, origin);
  };
  return { rows, choose };
}

// ------------------------------------------------------------------ the core's own rounds

let syncing = false;

/** Tabs that follow the order move to the first account that can take work (the core decides). */
async function synchronize(): Promise<void> {
  if (!iaAvailable.value || !daemonUp() || syncing || !isLeader.value) return;
  syncing = true;
  try {
    const answer = await api.iaAsk(["ia", "sincronizar", "--json"]);
    if (answer.ok === true) {
      const said = warningSaid(answer.aviso, answer.aviso_ate);
      const now = warningNow.value;
      if (said.text !== now.text || said.episode !== now.episode) warningNow.value = said;
    }
    if (answer.ok === true && Array.isArray(answer.alteradas) && answer.alteradas.length > 0) {
      void refresh();
      void readTabs();
    }
  } catch {
    /* the next round */
  } finally {
    syncing = false;
  }
}

let indexing = false;

/**
 * Who made which worktree, written down while the conversations are alive to say; then the
 * worktrees of tabs that closed without the question go where it would have sent them (the
 * core decides, with twenty minutes of grace and anything in doubt kept).
 */
async function indexWorktrees(): Promise<void> {
  if (!iaAvailable.value || !daemonUp() || indexing || !isLeader.value) return;
  indexing = true;
  try {
    const answer = await api.iaAsk(["worktrees", "indexar", "--json"]);
    if (answer._saida === 0) {
      for (const line of await api.iaSweep()) console.warn("varredura de worktrees:", line);
    }
  } catch {
    /* the next round */
  } finally {
    indexing = false;
  }
}

let renewing = false;

/** Every login of Claude the core looks after, renewed before it runs out — the one at rest too. */
async function renewLogins(): Promise<void> {
  if (!iaAvailable.value || renewing || !isLeader.value) return;
  renewing = true;
  try {
    const answer = await api.iaAsk(["ia", "renovar", "--json"]);
    // A login the service turned down shows on its line at once.
    if (answer.ok === true && Array.isArray(answer.falhas) && answer.falhas.length > 0) void look(false);
  } catch {
    /* the next round */
  } finally {
    renewing = false;
  }
}

// ------------------------------------------------------------------ start

let started = false;

/** Ask whether the core is here, show what was known last time, and start the clocks. */
export async function startIA(): Promise<void> {
  if (started) return;
  started = true;
  iaInfo.value = await api.iaInfo().catch(() => null);
  if (!iaAvailable.value) return;
  if (persists()) {
    try {
      usageLines.value = readStoredLines(localStorage.getItem(LINES_KEY));
    } catch {
      /* opens empty */
    }
    try {
      dismissedWarning.value = localStorage.getItem(DISMISSED_KEY) || null;
    } catch {
      /* the warning shows again; its × still works */
    }
  }
  // After the status line, which writes the same file: one at a time.
  void statusLineSetup.then(() => setUpAccountHook());
  // The accounts first, then a round over them.
  await look(true, false);
  void measure(false);
  void readTabs();
  setInterval(() => void measure(false), 60_000);
  setInterval(() => void look(false), 2_000);
  setInterval(() => {
    if (inFront()) void readTabs();
  }, 5_000);
  setInterval(() => void synchronize(), 30_000);
  setInterval(() => void indexWorktrees(), 120_000);
  void renewLogins();
  setInterval(() => void renewLogins(), 60_000);
  // The tabs back after a restart, the conversations a drop stopped, the names.
  startChores();
  setInterval(() => (usageClock.value = Date.now()), 30_000);
}

/** For the scripted check: the rounds it waits on. */
export const e2eHooks = { measure, look, readTabs, synchronize };
