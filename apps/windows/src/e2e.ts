// The scripted check a test runs on a real machine — the CI's Windows — when
// it starts the app with KEEP_E2E_REPORT set: the same functions the buttons
// and keys call, against a real daemon and a real shell, and a report of
// each step for the test to read.

import * as api from "./api";
import { SPLIT_RIGHT } from "./api";
import { parseStatusFile } from "./aiStatus";
import { busyMark, programOf, readActivity } from "./claude";
import { defaultsOf, parseSettings, statusLineCommand } from "./claudeSettings";
import { tabsSteps } from "./e2eTabs";
import { windowsSteps } from "./e2eWindows";
import { iaName, lineId, readAutomation, readJev } from "./ia";
import { readSleepers } from "./restauro";
import { tabKey } from "./state";
import { chooseAccount, e2eHooks, iaAvailable, automation, jev, measureNow, moveOrder, signIn, usageLines } from "./iaStore";
import {
  activeTab,
  answer,
  closeTab,
  daemonError,
  dialog,
  fontSize,
  gui,
  info,
  newTab,
  newWorkspace,
  picking,
  refresh,
  renameTab,
  select,
  split,
  statuses,
  statusLineSetup,
  tabBusy,
  tabLabel,
  tabsByWorkspace,
  terminals,
  trashing,
  trashesBegun,
  workspaces,
  zoom,
} from "./store";
import { appearanceSteps } from "./e2eAppearance";
import { clipSteps } from "./e2eClip";
import { paletteSteps } from "./e2ePalette";
import { passwordSteps } from "./e2ePasswords";
import { glassSteps } from "./e2eGlass";
import { quickSteps } from "./e2eQuick";
import { terminalSteps } from "./e2eTerminal";
import { viewKey } from "./terminals";
import { menu } from "./ui/common";

interface Step {
  name: string;
  ok: boolean;
  ms: number;
  detail: string;
}

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitFor<T>(what: () => T | undefined | null | false, timeoutMs: number, everyMs = 150): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const value = what();
    if (value) return value as T;
    if (Date.now() > deadline) throw new Error(`não aconteceu em ${timeoutMs} ms`);
    await sleep(everyMs);
  }
}

/** The same, for a question that has to be asked of something that answers later. */
async function waitForAsync<T>(what: () => Promise<T | undefined | null | false>, timeoutMs: number, everyMs = 500): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const value = await what().catch(() => null);
    if (value) return value as T;
    if (Date.now() > deadline) throw new Error(`não aconteceu em ${timeoutMs} ms`);
    await sleep(everyMs);
  }
}

/** Each workspace with its tabs, a finished one marked †. */
const listed = (list: api.WorkspaceInfo[]): string =>
  list.map((w) => `${w.name}=${w.tabs.map((t) => `${t.id}${t.finished ? "†" : ""}`).join(",")}`).join(" ");

/**
 * What the window holds of the daemon's list, what the daemon says now and whether it was
 * answering: a workspace made a moment ago stayed out of the window's list for twenty seconds
 * on CI, three times, and the step said only that it had waited.
 */
async function listings(): Promise<string> {
  // A daemon that does not answer holds each failing step no longer than this.
  const now = await Promise.race([
    api.list().then(listed, (error) => `sem resposta (${error})`),
    new Promise<string>((resolve) => setTimeout(() => resolve("sem resposta em 3 s"), 3000)),
  ]);
  return `{janela: ${listed(workspaces.value)}; daemon agora: ${now}; erro do daemon: ${daemonError.value ?? "nenhum"}}`;
}

const WORKSPACE = "e2e";

function firstTab() {
  return (tabsByWorkspace.value.get(WORKSPACE) ?? [])[0];
}

function screenOf(tab: number): string {
  return terminals.existing(WORKSPACE, tab)?.allText() ?? "";
}

export async function runE2E(): Promise<void> {
  const steps: Step[] = [];
  const windows = info.value?.platform === "windows";
  const step = async (name: string, run: () => Promise<string>) => {
    const started = performance.now();
    try {
      const detail = await run();
      steps.push({ name, ok: true, ms: Math.round(performance.now() - started), detail });
    } catch (error) {
      const ms = Math.round(performance.now() - started);
      steps.push({ name, ok: false, ms, detail: `${String(error)} ${await listings()}` });
    }
  };

  await step("o daemon responde", async () => {
    await refresh();
    await waitFor(() => workspaces.value !== undefined, 5000);
    return `${workspaces.value.length} workspace(s) antes do teste`;
  });

  await step("criar o workspace pelo diálogo do botão", async () => {
    const created = newWorkspace();
    await waitFor(() => dialog.value, 3000);
    answer("create", { name: WORKSPACE, cwd: "" });
    await created;
    const tab = await waitFor(() => firstTab(), 10000);
    return `aba ${tab.root.id} criada`;
  });

  await step("o prompt do shell aparece", async () => {
    const tab = firstTab();
    if (!tab) throw new Error("sem aba");
    const text = await waitFor(() => {
      const s = screenOf(tab.root.id);
      const ready = windows ? s.includes("PS ") && s.includes(">") : /[$%❯#]/.test(s);
      return ready ? s : null;
    }, 30000);
    return text.split("\n").filter((l) => l.trim()).slice(-1)[0] ?? "";
  });

  await step("digitar um comando e ver o resultado", async () => {
    const tab = firstTab();
    const view = tab && terminals.existing(WORKSPACE, tab.root.id);
    if (!view) throw new Error("sem terminal");
    const command = windows ? "Write-Output ('keep-e2e-' + (6*7))" : "echo keep-e2e-$((6*7))";
    // The way a key reaches the shell: xterm.js's input, as if typed.
    view.term.input(command, true);
    view.term.input("\r", true);
    await waitFor(() => screenOf(tab.root.id).includes("keep-e2e-42"), 20000);
    return "keep-e2e-42 na tela";
  });

  await step("abrir a segunda aba", async () => {
    const id = await newTab(WORKSPACE);
    await waitFor(() => (workspaces.value.find((w) => w.name === WORKSPACE)?.tabs.length ?? 0) >= 2, 10000);
    return `aba ${id}; o daemon tem ${workspaces.value.find((w) => w.name === WORKSPACE)?.tabs.length} abas`;
  });

  await step("renomear a primeira aba", async () => {
    const tab = firstTab();
    if (!tab) throw new Error("sem aba");
    select(WORKSPACE, tab.root.id);
    renameTab(WORKSPACE, tab.root.id, "Primeira");
    const titles = await waitFor(() => {
      const shown = [...document.querySelectorAll(".strip .tab-title")].map((e) => e.textContent ?? "");
      return shown.some((t) => t.includes("Primeira")) ? shown : null;
    }, 3000);
    return titles.join(" | ");
  });

  await step("aumentar o zoom um degrau", async () => {
    const before = fontSize.value;
    zoom(1);
    const tab = firstTab();
    const view = tab && terminals.existing(WORKSPACE, tab.root.id);
    await waitFor(() => view && view.fontSize > before, 3000);
    return `${before}px → ${view?.fontSize}px (${Math.round(gui.value.zoom * 100)}%)`;
  });

  await step("dividir à direita", async () => {
    const tab = firstTab();
    if (!tab) throw new Error("sem aba");
    select(WORKSPACE, tab.root.id);
    await split(SPLIT_RIGHT);
    await waitFor(() => (firstTab()?.panes.length ?? 0) === 2, 10000);
    const panes = await waitFor(() => {
      const shown = document.querySelectorAll(".tab-view.shown .pane");
      return shown.length === 2 ? shown.length : null;
    }, 5000);
    return `${panes} painéis na aba em frente (${activeTab.value?.panes.map((p) => p.id).join(", ")})`;
  });

  await paletteSteps(step, { waitFor, workspace: WORKSPACE });

  await step("ler o estado do Claude Code de uma tela", async () => {
    const rule = "─".repeat(40);
    const screen = ["⏺ Pronto.", "", "✻ Baked for 3s", "", rule, "❯ ", rule, "  ⏵⏵ bypass permissions on"].join("\n");
    const read = readActivity(screen);
    if (read !== "done") throw new Error(`leu ${String(read)}`);
    return "done";
  });

  await terminalSteps(step, { waitFor, workspace: WORKSPACE, windows });

  await clipSteps(step, { waitFor, workspace: WORKSPACE, windows });

  await appearanceSteps(step, WORKSPACE);

  if (info.value?.e2eIa) {
    // The passwords before the rest of the AI layer, with no card or menu of its left open.
    await passwordSteps(step, waitFor);
    await aiSteps(step, info.value.e2eIa === "real");
  }

  if (windows) {
    await step("a marca da aba em trabalho: Claude Code laranja, Codex com a sua", async () => {
      const seen: string[] = [];
      for (const program of ["claude", "codex"]) {
        const id = await newTab(WORKSPACE);
        if (id === null) throw new Error("não abriu a aba");
        const find = () => (tabsByWorkspace.value.get(WORKSPACE) ?? []).find((t) => t.root.id === id);
        await waitFor(() => {
          const s = screenOf(id);
          return find() && s.includes("PS ") && s.includes(">");
        }, 30000);
        terminals.existing(WORKSPACE, id)?.term.input(`cmd /c "$env:KEEP_E2E_FALSOS\\${program}.cmd"\r`, true);
        const tab = await waitFor(() => {
          const t = find();
          return t && programOf(t.root.command, t.root.title) === program && tabBusy(WORKSPACE, t) ? t : null;
        }, 30000);
        select(WORKSPACE, tab.root.id);
        const mark = busyMark(program);
        seen.push(`${program}: ${mark.glyph} ${mark.color}`);
      }
      await api.e2eShot("marcas");
      return seen.join("; ");
    });

    await barSteps(step);
    if (iaAvailable.value) await sidebarSteps(step);
  }

  await tabsSteps(step, windows, WORKSPACE);
  await windowsSteps(step, windows);

  // Last: the panel takes the keyboard when it comes in, and nothing after it should have to ask for it back.
  await quickSteps(step, { waitForAsync });
  // After the panel, which is the window it asks about; it only reads, and asks nothing of the keyboard.
  await glassSteps(step, WORKSPACE);

  const tab = firstTab();
  const report = {
    ok: steps.every((s) => s.ok),
    steps,
    screen: tab ? screenOf(tab.root.id) : "",
    version: info.value?.version,
    platform: info.value?.platform,
    windowsBuild: info.value?.windowsBuild,
    renderer: document.querySelector(".tab-view.shown canvas") ? "webgl" : "dom",
    barra,
  };
  await api.e2eReport(JSON.stringify(report, null, 2));
}

// ---------------------------------------------------------------- the bar

/** What the bar's steps leave for run.ps1 to check from outside: the shell, the settings file. */
const barra: { shellPid?: number; settings?: string | null; script?: string | null; statusLine?: string } = {};

/** The bar under a pane as drawn: which program, and its chips' text. */
function barOf(pane: number): { program: string; model: string; effort: string; agents: string } | null {
  const bar = document.querySelector<HTMLElement>(`.ai-status-bar[data-bar-pane="${pane}"]`);
  if (!bar) return null;
  const chip = (name: string) => bar.querySelector(`[data-chip="${name}"]`)?.textContent?.trim() ?? "";
  return { program: bar.dataset.program ?? "", model: chip("model"), effort: chip("effort"), agents: chip("agents") };
}

/** The keys of the last change the stand-in in a pane was walked through, as it says on its first line. */
function lastWalk(pane: number): string | null {
  const screen = terminals.existing(WORKSPACE, pane)?.screenText() ?? "";
  return /e2e: (.*)$/m.exec(screen)?.[1]?.trim() ?? null;
}

/**
 * Open a tab, start a stand-in program in it (e2e/barra-falsa.mjs, by the
 * claude.cmd and codex.cmd run.ps1 wrote in KEEP_E2E_BARRA, so the daemon
 * names it as it does the real ones) and bring it to the front.
 */
async function openStandIn(program: "claude" | "codex"): Promise<number> {
  const id = await newTab(WORKSPACE);
  if (id === null) throw new Error("não abriu a aba");
  const find = () => (tabsByWorkspace.value.get(WORKSPACE) ?? []).find((t) => t.root.id === id);
  await waitFor(() => {
    const s = screenOf(id);
    return find() && s.includes("PS ") && s.includes(">");
  }, 30000);
  terminals.existing(WORKSPACE, id)?.term.input(`cmd /c "$env:KEEP_E2E_BARRA\\${program}.cmd"\r`, true);
  await waitFor(() => {
    const t = find();
    return t && programOf(t.root.command, t.root.title) === program ? t : null;
  }, 30000);
  select(WORKSPACE, id);
  return id;
}

/**
 * Pick in a chip's menu as a click does: the chip, then the item. Only once
 * the bar can type (the turn over, the prompt empty) and no picker is being
 * walked. The menu's items are returned as shown.
 */
async function pickInBar(pane: number, chip: "model" | "effort", item: string): Promise<string[]> {
  const key = viewKey(WORKSPACE, pane);
  await waitFor(() => statuses.value.get(key)?.canType && !picking.value.has(key), 20000);
  menu.value = null;
  const button = await waitFor(
    () => document.querySelector<HTMLElement>(`.ai-status-bar[data-bar-pane="${pane}"] [data-chip="${chip}"]`),
    5000,
  );
  button.click();
  const rows = await waitFor(() => {
    const shown = [...document.querySelectorAll<HTMLElement>(".context-menu .menu-item")];
    return menu.value && shown.length > 0 ? shown : null;
  }, 3000);
  const labels = rows.map((r) => r.querySelector(".menu-label")?.textContent ?? "");
  const target = rows.find((r) => r.querySelector(".menu-label")?.textContent === item);
  if (!target) throw new Error(`sem "${item}" no menu: ${labels.join(" | ")}`);
  if ((target as HTMLButtonElement).disabled) throw new Error(`"${item}" desligado no menu: ${labels.join(" | ")}`);
  target.click();
  return labels;
}

/** Wait for the change a pick started: the bar saying `wanted`, and the stand-in the keys it was walked through. */
async function afterPick(pane: number, chip: "model" | "effort", wanted: string, keys: string): Promise<string> {
  const read = () => barOf(pane)?.[chip] ?? "";
  try {
    await waitFor(() => read() === wanted, 30000);
  } catch {
    throw new Error(`a barra diz "${read()}", não "${wanted}"; as teclas: ${lastWalk(pane)}`);
  }
  const walked = await waitFor(() => lastWalk(pane), 5000).catch(() => null);
  if (walked !== keys) throw new Error(`as teclas foram ${walked}, não ${keys}`);
  return `${wanted} — ${keys}`;
}

/**
 * The bar under Claude Code and Codex on a real Windows, against stand-ins
 * that draw their screens and pickers (e2e/barra-falsa.mjs): the status line
 * the app set up in Claude Code's settings, run as Claude Code runs it, saving
 * the stand-in's model and effort under the tab's shell; the bar showing them,
 * and Codex's off its screen and its cache; and each pick walking the
 * program's own picker by keys — Claude Code's for this conversation only,
 * the 1M Opus by its id with the default put back.
 */
async function barSteps(step: StepRunner): Promise<void> {
  let claude = 0;
  let codex = 0;

  await step("barra: a statusLine automática no settings.json do Claude Code", async () => {
    const setup = await statusLineSetup;
    const settings = await api.claudeSettings();
    barra.settings = settings.text;
    barra.script = settings.script;
    if (settings.script === null) throw new Error("o app não achou o keep-statusline.ps1 instalado");
    const line = parseSettings(settings.text)?.statusLine as { type?: string; command?: string } | undefined;
    if (line?.type !== "command" || line.command !== statusLineCommand(settings.script)) {
      throw new Error(`statusLine: ${JSON.stringify(line)} (${setup})`);
    }
    if (!(await api.pathExists(settings.script))) throw new Error(`o script não está em ${settings.script}`);
    barra.statusLine = line.command;
    return `${setup}`;
  });

  await step("barra: o keep-statusline.ps1 grava o JSON do Claude falso no arquivo do shell da aba", async () => {
    claude = await openStandIn("claude");
    const shell = await waitFor(
      () => (tabsByWorkspace.value.get(WORKSPACE) ?? []).find((t) => t.root.id === claude)?.root.shellPid || null,
      10000,
    );
    barra.shellPid = shell;
    const text = await waitForAsync(async () => {
      const files = await api.claudeStatuses([shell]);
      const found = files[String(shell)];
      return found?.includes("keep-e2e-claude") ? found : null;
    }, 90000);
    const said = parseStatusFile(text);
    return `${shell}.json: ${said?.modelId} ${said?.effort}`;
  });

  await step("barra: o modelo, o esforço e os agentes do Claude falso", async () => {
    const wanted = { program: "claude", model: "Opus 5.5 (1M) ▾", effort: "esforço xhigh ▾", agents: "3 agentes" };
    const bar = await waitFor(() => {
      const b = barOf(claude);
      return b && JSON.stringify(b) === JSON.stringify(wanted) ? b : null;
    }, 30000).catch(() => {
      throw new Error(`a barra: ${JSON.stringify(barOf(claude))}`);
    });
    await api.e2eShot("barra-claude");
    return `${bar.model} · ${bar.effort} · ${bar.agents}`;
  });

  await step("barra: o Jev tem uma linha dobrada e só o rodapé aberto tem os controles de crédito", async () => {
    const previous = jev.value;
    const switches = automation.value;
    const fold = document.querySelector<HTMLButtonElement>(".usage-footer > .usage-head .usage-fold");
    if (!fold) throw new Error("rodapé ausente");
    automation.value = { ...(switches ?? readAutomation({ ok: true })!), jev: true };
    jev.value = readJev({
      credit: { total: 10, used: 1, keyLimit: 2, keyUsed: 0.5 },
      spent30d: 0.245,
      measuredAt: Date.now() / 1000,
      cambio: { data: "2026-11-26", ptax: 5, spread: 0.02, iof: 0.035, fator: 5.2785 },
    });
    const folded = fold.getAttribute("aria-expanded") === "false";
    const show = async (open: boolean) => {
      if (fold.getAttribute("aria-expanded") !== String(open)) fold.click();
      await waitFor(() => fold.getAttribute("aria-expanded") === String(open), 3000);
    };
    const account = '[data-account="jev"]';
    const expected = "Gasto em 30 dias: R$ 1,29";
    const middle = (e: Element) => {
      const r = e.getBoundingClientRect();
      return r.y + r.height / 2;
    };
    try {
      await show(true);
      const open = await waitFor(() => {
        const row = document.querySelector(account);
        return row?.querySelector("#usage-jev-spending") ? row : null;
      }, 3000);
      const heading = open.querySelector(".usage-title-row .usage-name");
      const provider = open.querySelector(".usage-email-row .usage-email");
      const trash = provider?.nextElementSibling;
      const spend = open.querySelector("#usage-jev-spending");
      const balance = open.querySelector("#usage-jev-balance");
      const credit = open.querySelector("#usage-jev-credit");
      const label = spend?.querySelector<HTMLElement>(".usage-jev-period-label");
      const bar = spend?.querySelector<HTMLElement>(".usage-track");
      const toggle = open.querySelector("#usage-switch-jev");
      if (heading?.textContent !== "Jev" || provider?.textContent !== "OpenRouter" ||
          trash?.getAttribute("aria-label") !== "Apagar a chave do OpenRouter" ||
          trash.getAttribute("data-remove") !== "openrouter" ||
          provider.parentElement !== heading.closest(".usage-title-row")?.nextElementSibling ||
          Math.abs(middle(trash) - middle(provider)) > 1) {
        throw new Error("OpenRouter e sua lixeira devem ficar na linha imediatamente abaixo de Jev");
      }
      if (!spend || spend.getAttribute("aria-label") !== expected || label?.textContent !== "Gasto em 30 dias" ||
          label.scrollWidth > label.clientWidth || !bar || bar.offsetWidth <= 0 || !toggle ||
          !(middle(heading) < middle(provider) && middle(provider) < middle(spend)) ||
          Math.abs(middle(toggle) - middle(spend)) > 1 || spend.getBoundingClientRect().right > toggle.getBoundingClientRect().left) {
        throw new Error("gasto completo, barra e chavinha devem ficar na linha após OpenRouter");
      }
      const amount = spend.querySelector(".usage-dollars");
      const saldo = balance?.previousElementSibling;
      if (balance?.textContent !== "R$ 47,51" || middle(spend) >= middle(balance) || !amount ||
          saldo?.textContent !== "Saldo" || credit?.textContent !== "Pôr Crédito" ||
          credit.previousElementSibling !== balance.parentElement ||
          saldo.getBoundingClientRect().right >= balance.getBoundingClientRect().left ||
          balance.getBoundingClientRect().right >= credit.getBoundingClientRect().left) {
        throw new Error("a última linha deve dizer Saldo, depois o valor e Pôr Crédito");
      }
      const section = open as HTMLElement;
      const font = section.style.fontSize;
      const originalWidth = amount.getBoundingClientRect().width;
      try {
        for (const size of [font, "1.35em"]) {
          section.style.fontSize = size;
          const spendingBox = amount.getBoundingClientRect();
          const balanceBox = balance.getBoundingClientRect();
          if ((size !== font && spendingBox.width <= originalWidth) || balanceBox.width <= spendingBox.width ||
              Math.abs(spendingBox.right - balanceBox.right) > 1 ||
              Math.abs(credit.getBoundingClientRect().left - balanceBox.right - 5) > 1) {
            throw new Error("as bordas direitas dos valores devem coincidir, inclusive com fonte maior");
          }
        }
      } finally {
        section.style.fontSize = font;
      }
      await show(false);
      const compact = document.querySelector(account);
      const name = compact?.querySelector(".usage-name");
      const figure = compact?.querySelector("#usage-jev-compact-spending");
      const compactSwitch = compact?.querySelector("#usage-switch-jev");
      if (!compact?.classList.contains("usage-compact") || name?.textContent !== "Jev · OpenRouter" ||
          !figure || figure.textContent !== "R$ 1,29" || figure.getAttribute("aria-label") !== expected ||
          !compactSwitch || Math.abs(middle(name) - middle(figure)) > 1 ||
          Math.abs(middle(figure) - middle(compactSwitch)) > 1 ||
          name.getBoundingClientRect().right > figure.getBoundingClientRect().left ||
          figure.getBoundingClientRect().right > compactSwitch.getBoundingClientRect().left ||
          compact.querySelector('.usage-email-row, [data-remove], .usage-track, #usage-jev-spending, .usage-jev-balance, #usage-jev-credit')) {
        throw new Error("dobrado, o Jev só deve mostrar o nome, a figura de 30 dias e a chavinha na mesma linha");
      }
      if (document.querySelector(".ai-status-bar [data-chip^=jev-]")) {
        throw new Error("controles do Jev sobraram sob a conversa");
      }
    } finally {
      await show(!folded);
      jev.value = previous;
      automation.value = switches;
    }
    return "título e provedor separados, só a figura de 30 dias no modo dobrado";
  });

  await step("barra: o esforço do Claude pelo /effort dele, só nesta conversa", async () => {
    const before = defaultsOf((await api.claudeSettings()).text);
    const items = await pickInBar(claude, "effort", "max");
    if (items.join("|") !== "low|medium|high|xhigh|max") throw new Error(`o menu: ${items.join(" | ")}`);
    const done = await afterPick(claude, "effort", "esforço max ▾", "/effort<CR><ESC>[Cs");
    const after = defaultsOf((await api.claudeSettings()).text);
    if (after !== before) throw new Error(`o padrão mudou: ${before} → ${after}`);
    return done;
  });

  await step("barra: o modelo do Claude pelo /model dele, a troca confirmada", async () => {
    const before = defaultsOf((await api.claudeSettings()).text);
    const items = await pickInBar(claude, "model", "Sonnet 5.5");
    const done = await afterPick(claude, "model", "Sonnet 5.5 ▾", "/model<CR><ESC>[B<ESC>[Bs<CR>");
    const after = defaultsOf((await api.claudeSettings()).text);
    if (after !== before) throw new Error(`o padrão mudou: ${before} → ${after}`);
    return `${items.join(" | ")} — ${done}`;
  });

  await step("barra: o Opus 5.5 (1M) por /model <id>, e o padrão salvo devolvido", async () => {
    const before = defaultsOf((await api.claudeSettings()).text);
    await pickInBar(claude, "model", "Opus 5.5 (1M)");
    // What the stand-in saves as the default, as Claude Code does, seen before it is put back.
    const saved = await waitForAsync(async () => {
      const now = defaultsOf((await api.claudeSettings()).text);
      return now.includes("claude-opus-5-5[1m]") ? now : null;
    }, 10000, 100);
    const done = await afterPick(claude, "model", "Opus 5.5 (1M) ▾", "/model claude-opus-5-5[1m]<CR>");
    await waitForAsync(async () => defaultsOf((await api.claudeSettings()).text) === before, 15000, 250).catch(() => {
      throw new Error(`o padrão não voltou a ${before}`);
    });
    const settings = await api.claudeSettings();
    if (parseSettings(settings.text)?.statusLine === undefined) throw new Error("a devolução levou a statusLine");
    return `${done}; salvo ${saved}, devolvido ${before}`;
  });

  await step("barra: o modelo e o esforço do Codex falso, com o nome do cache", async () => {
    codex = await openStandIn("codex");
    const wanted = { program: "codex", model: "GPT-6-Astra ▾", effort: "esforço max ▾", agents: "" };
    const bar = await waitFor(() => {
      const b = barOf(codex);
      return b && JSON.stringify(b) === JSON.stringify(wanted) ? b : null;
    }, 30000).catch(() => {
      throw new Error(`a barra: ${JSON.stringify(barOf(codex))}`);
    });
    await api.e2eShot("barra-codex");
    return `${bar.model} · ${bar.effort}`;
  });

  await step("barra: o esforço do Codex pelo seletor dele", async () => {
    const items = await pickInBar(codex, "effort", "high");
    if (items.join("|") !== "low|medium|high|xhigh|max|ultra") throw new Error(`o menu: ${items.join(" | ")}`);
    return afterPick(codex, "effort", "esforço high ▾", "/model<CR>23");
  });

  await step("barra: o modelo do Codex pelo seletor, com o esforço mantido", async () => {
    const items = await pickInBar(codex, "model", "GPT-6-Sol");
    if (items.join("|") !== "GPT-6.1-Sol|GPT-6-Astra|GPT-6-Sol") throw new Error(`o menu: ${items.join(" | ")}`);
    const done = await afterPick(codex, "model", "GPT-6-Sol ▾", "/model<CR>33");
    if (barOf(codex)?.effort !== "esforço high ▾") throw new Error(`o esforço: ${barOf(codex)?.effort}`);
    return done;
  });

  await step("barra: o Ultra do Codex por More reasoning", async () => {
    await pickInBar(codex, "effort", "ultra");
    const done = await afterPick(codex, "effort", "esforço ultra ▾", "/model<CR>352");
    await api.e2eShot("barra-codex-ultra");
    return done;
  });
}

type StepRunner = (name: string, run: () => Promise<string>) => Promise<void>;

/** The menu's rows as shown: the mark, then the label. */
function shownMenu(): string[] {
  return [...document.querySelectorAll(".context-menu .menu-item")].map((e) =>
    [...e.querySelectorAll(".menu-mark, .menu-label")].map((x) => x.textContent ?? "").join(" ").trim(),
  );
}

/** Open the menu of a tab's AI by its chevron in the strip, as a click does. */
async function openTabMenu(tab: number): Promise<string[]> {
  menu.value = null;
  // Found by its data, not by a selector: a workspace may be named anything.
  const chevron = await waitFor(
    () =>
      [...document.querySelectorAll<HTMLElement>(".strip .ai-chevron")].find(
        (e) => e.dataset.iaWs === WORKSPACE && e.dataset.iaTab === String(tab),
      ),
    5000,
  );
  chevron.click();
  return waitFor(() => (menu.value && shownMenu().length > 0 ? shownMenu() : null), 3000);
}

/**
 * The AI layer: the footer on the made-up home that run.ps1 wrote, against
 * made-up services; the tabs' menu, a switch that asks first, a login and a
 * close that sends a worktree to the Recycle Bin — against a stand-in core
 * (e2e/ia-falso.mjs) until the core answers those itself (`real`).
 */
async function aiSteps(step: StepRunner, real: boolean): Promise<void> {
  await step("IA: o rodapé lista as contas da casa falsa", async () => {
    if (!iaAvailable.value) throw new Error("o app não achou o keep.exe");
    const lines = await waitFor(
      () => (usageLines.value.length >= 3 && usageLines.value.every((l) => l.reading || l.problem) ? usageLines.value : null),
      60000,
    );
    const names = await waitFor(() => {
      const shown = [...document.querySelectorAll('.usage-lines [data-account]:not([data-account="jev"]) .usage-name')].map((e) => e.textContent ?? "");
      return shown.length >= 3 ? shown : null;
    }, 5000);
    // Each account by its place and its service, never by the order's own names.
    const named = names.filter((n) => !/^\d+ · (Claude|GPT)$/.test(n.trim()));
    if (named.length > 0) throw new Error(`nomes no rodapé fora de "n · serviço": ${named.join(" | ")}`);
    const figures = lines.map(
      (l, i) => `${iaName(i + 1)}: ${l.reading?.windows.map((w) => `${w.label} ${Math.round(w.percent)}%`).join(", ") ?? l.problem}`,
    );
    return `${names.join(" | ")} — ${figures.join("; ")}`;
  });
  await step("IA: desconectar o Jev exige confirmação e apaga só a chave local de teste", async () => {
    if (!(await api.iaInfo()).testHome) throw new Error("a exclusão só pode rodar na casa de teste");
    const trash = await waitFor(
      () => document.querySelector<HTMLButtonElement>('[data-remove="openrouter"][aria-label="Apagar a chave do OpenRouter"]'),
      30000,
    );
    trash.click();
    const cancelled = await waitFor(() => dialog.value, 10000);
    if (cancelled.title !== "Apagar a chave do OpenRouter?" || !cancelled.message?.includes("não serão alterados")) {
      throw new Error("o aviso não limita a exclusão à chave local");
    }
    answer("cancel");
    await waitFor(() => !trash.disabled && trash, 5000);
    if (jev.value === null) throw new Error("Cancelar apagou a leitura do Jev");
    trash.click();
    await waitFor(() => dialog.value?.title === "Apagar a chave do OpenRouter?", 10000);
    answer("remove");
    await waitFor(() => jev.value === null && !document.querySelector('[data-remove="openrouter"], #usage-jev-credit'), 10000);
    return "Cancelar preservou a conexão, confirmar a desligou";
  });
  await step("IA: o Jev fica no Consumo de IA, mesmo sem chave, e não nas Skills", async () => {
    const selector = '.usage-lines [data-account="jev"] #usage-switch-jev[role="switch"][aria-label="Jev OpenRouter"]';
    const waitSwitch = (on: boolean) =>
      waitFor(() => document.querySelector<HTMLButtonElement>(`${selector}[aria-checked="${on}"]`), 10000);
    const fold = document.querySelector<HTMLButtonElement>(".usage-footer > .usage-head .usage-fold");
    const skills = document.querySelector<HTMLButtonElement>(".usage-skills .usage-fold");
    if (!fold || !skills) throw new Error("faltam os cabeçalhos do rodapé");
    if (fold.getAttribute("aria-expanded") === "false") fold.click();
    if (skills.getAttribute("aria-expanded") === "false") skills.click();
    try {
      const on = await waitSwitch(true);
      const row = on.closest('[data-account="jev"]');
      if (!row?.textContent?.includes("sem chave") || row.querySelector(".usage-bar, button:not(#usage-switch-jev)")) {
        throw new Error("a conta sem chave não deve mostrar barras nem controles da fila");
      }
      if (document.querySelector('.usage-skills [data-switch="jev"], .usage-skills #usage-switch-jev')) {
        throw new Error("o Jev ainda está nas Skills");
      }
      const persisted = (wanted: boolean) => waitForAsync(async () => {
        const state = readAutomation(await api.iaAsk(["ia", "automacao", "--json"]));
        return state?.jev === wanted ? true : null;
      }, 10000);
      on.click();
      await persisted(false);
      fold.click();
      await waitFor(() => document.querySelector('.usage-lines.folded [data-account="jev"]'), 3000);
      (await waitSwitch(false)).click();
      await persisted(true);
      await waitSwitch(true);
      const changed = await api.iaAsk(["ia", "automacao", "jev", "desligar", "--json"]);
      if (changed.ok !== true) throw new Error("o núcleo não desligou o Jev");
      await waitSwitch(false);
    } finally {
      await api.iaAsk(["ia", "automacao", "jev", "ligar", "--json"]);
      if (fold.getAttribute("aria-expanded") === "false") fold.click();
      if (skills.getAttribute("aria-expanded") === "true") skills.click();
    }
    return "chavinha nos dois modos, estado confirmado pelo núcleo e mudança externa vista no rodapé";
  });
  await step("IA: a skill nativa do Keep não tem chavinha e volta nas duas IAs", async () => {
    const response = await api.iaAsk(["ia", "automacao", "--json"]) as {
      ok?: boolean; keep?: { claude?: boolean; codex?: boolean };
    };
    if (!response.ok || !response.keep?.claude || !response.keep?.codex) {
      throw new Error("a marca antiga impediu a instalação da skill nativa");
    }
    return "instalada nas duas IAs";
  });
  await step("IA: as Skills ficam alinhadas em duas colunas", async () => {
    const button = document.querySelector<HTMLButtonElement>(".usage-skills .usage-fold");
    const list = document.querySelector<HTMLElement>(".usage-switches");
    if (!button || !list) throw new Error("seção Skills ausente");
    if (button.getAttribute("aria-expanded") === "false") button.click();
    try {
      const switches = await waitFor(() => list.children.length >= 2 && list.children, 10000);
      if (list.querySelector("[data-switch=keep], [role=switch][aria-label=Keep]")) {
        throw new Error("a skill nativa do Keep ainda tem chavinha");
      }
      const [first, second] = Array.from(switches, (el) => el.getBoundingClientRect());
      const columns = getComputedStyle(list).gridTemplateColumns.split(" ");
      if (columns.length !== 2 || Math.abs(parseFloat(columns[0]) - parseFloat(columns[1])) > 1 || first.left >= second.left || Math.abs(first.top - second.top) > 1) {
        throw new Error("as Skills não estão em duas colunas iguais");
      }
    } finally {
      button.click();
    }
    return "duas colunas de mesma largura";
  });
  await step("IA: foto do rodapé", async () => {
    await api.e2eShot("rodape");
    return "telas/rodape.png";
  });

  await step("IA: medir agora", async () => {
    const before = Math.max(...usageLines.value.map((l) => l.measuredAt ?? 0));
    measureNow();
    const after = await waitFor(() => {
      const latest = Math.max(...usageLines.value.map((l) => l.measuredAt ?? 0));
      return latest > before ? latest : null;
    }, 30000);
    return `medido de novo (${Math.round(after - before)} s depois)`;
  });

  await step("IA: subir o GPT na ordem pelas setas", async () => {
    const gpt = usageLines.value.find((l) => l.account.engine === "codex");
    if (!gpt) throw new Error("sem conta do GPT");
    const at = usageLines.value.indexOf(gpt);
    moveOrder(gpt, -1);
    const shown = await waitFor(() => (usageLines.value.findIndex((l) => lineId(l) === lineId(gpt)) === at - 1 ? true : null), 2000);
    // What the core wrote, asked of it directly.
    const order = await waitForAsync(async () => {
      const answer = await api.iaAsk(["ia", "ordem", "--json"]);
      const list = (answer.ordem as string[]) ?? [];
      return list.indexOf("gpt:principal") === at - 1 ? list : null;
    }, 15000);
    return `${shown ? "na tela e " : ""}no núcleo: ${order.join(" ")}`;
  });

  const tabs = tabsByWorkspace.value.get(WORKSPACE) ?? [];
  const first = tabs[0];
  const second = tabs[1];
  if (!first || !second) {
    await step("IA: abas do workspace", async () => {
      throw new Error(`o roteiro precisa de duas abas em ${WORKSPACE}`);
    });
    return;
  }
  select(WORKSPACE, first.root.id);
  const firstName = tabLabel(WORKSPACE, first, 0);
  // The worktree run.ps1 made goes with the second tab when it closes.
  if (!real) await api.e2eFake({ worktreeAlvo: { workspace: WORKSPACE, aba: second.root.id } });
  await e2eHooks.readTabs();

  await step("IA: o menu da aba lista a ordem e as contas", async () => {
    const rows = await openTabMenu(first.root.id);
    if (!rows[0]?.includes("Seguir a ordem de prioridade")) throw new Error(`sem seguir a ordem: ${rows.join(" | ")}`);
    // The account with no login of its own, by its place and its address.
    if (!rows.some((r) => /IA·\d+ · carla@exemplo\.com — sem login próprio/.test(r))) {
      throw new Error(`sem a conta sem login: ${rows.join(" | ")}`);
    }
    if (rows.some((r) => /semlogin|trabalho|principal|Claude · |GPT · /.test(r))) {
      throw new Error(`um apelido no menu: ${rows.join(" | ")}`);
    }
    await api.e2eShot("menu");
    return rows.join(" | ");
  });

  await step("IA: uma conta sem login próprio abre o login dela", async () => {
    const item = [...document.querySelectorAll<HTMLElement>(".context-menu .menu-item")].find((e) =>
      (e.textContent ?? "").includes("carla@exemplo.com"),
    );
    if (!item) throw new Error("sem a linha da conta no menu");
    item.click();
    const said = await waitFor(() => dialog.value, 45000);
    const title = said.title;
    const message = said.message ?? "";
    await api.e2eShot("precisa-login");
    answer("ok");
    if (!/^Falta aprovar IA·\d+ no navegador$/.test(title)) throw new Error(`${title}: ${message}`);
    const shown = activeTab.value?.root.id;
    if (shown === first.root.id) throw new Error("a aba do login não veio para a frente");
    return `${title} — aba do login ${shown}: ${message.slice(0, 160)}`;
  });

  await step("IA: uma conta que não existe é recusada com as palavras do núcleo", async () => {
    select(WORKSPACE, first.root.id);
    void chooseAccount(WORKSPACE, first.root.id, "claude:ninguem", "Claude · ninguem", firstName);
    const said = await waitFor(() => dialog.value, 45000);
    const text = `${said.title}: ${said.message ?? ""}`;
    answer("ok");
    if (!said.title.startsWith("Não deu para trocar")) throw new Error(text);
    return text;
  });

  await step("IA: entrar em outra conta abre a aba do login", async () => {
    const before = new Set((tabsByWorkspace.value.get(WORKSPACE) ?? []).map((t) => t.root.id));
    await signIn("claude");
    if (dialog.value) {
      const said = `${dialog.value.title}: ${dialog.value.message ?? ""}`;
      answer(null);
      throw new Error(said);
    }
    const shown = activeTab.value?.root.id;
    if (shown === undefined || before.has(shown)) throw new Error(`a aba em frente (${shown}) não é nova`);
    await sleep(1500);
    await api.e2eShot("entrar");
    return `aba do login: ${shown}`;
  });

  await step("IA: fechar a aba manda a worktree para a Lixeira, passado o minuto de reabrir", async () => {
    const tab = (tabsByWorkspace.value.get(WORKSPACE) ?? []).find((t) => t.root.id === second.root.id);
    if (!tab) throw new Error("a segunda aba sumiu");
    const closing = closeTab(WORKSPACE, tab, tabLabel(WORKSPACE, tab, 1));
    const question = await waitFor(() => dialog.value, 15000);
    const message = question.message ?? "";
    if (!real && !message.includes("vai para a Lixeira")) throw new Error(`a pergunta não fala da worktree: ${message}`);
    await api.e2eShot("fechar");
    const begun = trashesBegun.value;
    answer("close");
    await closing;
    // Held for a minute (Ctrl+Shift+Alt+T brings it back): the worktree goes once the hold runs out.
    if (!real) await waitFor(() => trashesBegun.value > begun, 75000, 300);
    await waitFor(() => trashing.value === 0, 90000, 300);
    if (dialog.value?.title === "Worktrees") {
      const said = dialog.value.message ?? "";
      answer(null);
      throw new Error(said);
    }
    return message.split("\n").filter((l) => l.trim()).slice(0, 4).join(" / ");
  });
}

// ---------------------------------------------------------------- the sidebar's account

/** What the sidebar writes after a tab's title, as drawn. */
function sidebarSuffix(tab: number): string | null {
  const row = [...document.querySelectorAll<HTMLElement>(".sidebar .tab-row")].find((r) =>
    r.querySelector(`.ai-chevron[data-ia-ws="${WORKSPACE}"][data-ia-tab="${tab}"]`),
  );
  if (!row) return null;
  return row.querySelector(".tab-program")?.textContent?.trim() ?? "";
}

/** The sidebar's row of a tab of the check's workspace. */
const rowOf = (tab: number) =>
  [...document.querySelectorAll<HTMLElement>(".sidebar .tab-row")].find((r) => r.dataset.row === tabKey(WORKSPACE, tab));

/**
 * The zzz on a Claude tab's row puts its conversation out of memory at once: the title is struck through and the row
 * stops offering it, the core's list of the sleeping names the tab, and showing the tab brings it back. The stand-in
 * core (e2e/ia-falso.mjs) keeps the sleepers, since the stand-in's conversation has no transcript to close; its list
 * is the real core's command with those added.
 */
async function sleepSteps(step: StepRunner): Promise<void> {
  await step("barra lateral: o zzz hiberna a conversa da aba, o título fica riscado, e mostrar a aba a acorda", async () => {
    const tabs = tabsByWorkspace.value.get(WORKSPACE) ?? [];
    const claudeTab = [...tabs]
      .reverse()
      .find((t) => programOf(t.root.command, t.root.title) === "claude" && statuses.value.has(viewKey(WORKSPACE, t.root.id)));
    if (!claudeTab) throw new Error("sem a aba do Claude falso");
    const other = tabs.find((t) => t.root.id !== claudeTab.root.id);
    if (!other) throw new Error("sem outra aba para mostrar");
    const id = claudeTab.root.id;
    const struck = () => {
      const title = rowOf(id)?.querySelector<HTMLElement>(".tab-title");
      return !!title && getComputedStyle(title).textDecorationLine.includes("line-through");
    };
    // Not the tab in front: showing it again is what wakes it.
    select(WORKSPACE, other.root.id);
    const zzz = await waitFor(() => rowOf(id)?.querySelector<HTMLButtonElement>(".row-zzz"), 15000).catch(() => {
      throw new Error(`a aba do Claude não oferece o zzz (linha: ${rowOf(id)?.className}; trabalhando: ${tabBusy(WORKSPACE, claudeTab)})`);
    });
    if (struck()) throw new Error("o título já estava riscado antes do zzz");
    zzz.click();
    await waitFor(() => struck(), 15000).catch(() => {
      throw new Error("o título não ficou riscado depois do zzz");
    });
    if (rowOf(id)?.querySelector(".row-zzz")) throw new Error("a aba adormecida ainda oferece o zzz");
    // The list may be scrolled: the photograph is of the row struck through.
    rowOf(id)?.scrollIntoView({ block: "nearest" });
    await sleep(300);
    await api.e2eShot("aba-adormecida");
    const listed = readSleepers(await api.iaAsk(["restauro", "adormecidas"]));
    if (!listed?.some((s) => s.workspace === WORKSPACE && s.tab === id)) throw new Error(`a lista do núcleo: ${JSON.stringify(listed)}`);
    select(WORKSPACE, id);
    await waitFor(() => !struck(), 15000).catch(() => {
      throw new Error("o título seguiu riscado depois de mostrar a aba");
    });
    return "zzz → riscada e sem o zzz → na lista do núcleo → mostrada, de volta";
  });
}

/**
 * The sidebar names an AI tab's account by its place in the footer's list
 * only — "(IA·3)", never the AI or the order's own names — and the number
 * follows the list when its order changes: the Codex stand-in's tab, on the
 * GPT account, as that account goes one place down the list and back.
 */
async function sidebarSteps(step: StepRunner): Promise<void> {
  await step("barra lateral: a aba de IA diz só (IA·n), e o número segue a ordem do rodapé", async () => {
    const codexTab = [...(tabsByWorkspace.value.get(WORKSPACE) ?? [])]
      .reverse()
      .find((t) => programOf(t.root.command, t.root.title) === "codex" && statuses.value.has(viewKey(WORKSPACE, t.root.id)));
    if (!codexTab) throw new Error("sem a aba do Codex falso");
    const gpt = usageLines.value.findIndex((l) => l.account.engine === "codex");
    if (gpt < 0) throw new Error("sem a conta do GPT no rodapé");
    const wanted = (at: number) => `(IA·${at + 1})`;
    const seen: string[] = [];
    const expect = async (at: number) => {
      const shown = await waitFor(() => (sidebarSuffix(codexTab.root.id) === wanted(at) ? wanted(at) : null), 15000).catch(() => {
        throw new Error(`a barra lateral diz "${sidebarSuffix(codexTab.root.id)}", não "${wanted(at)}"`);
      });
      seen.push(shown);
    };
    await expect(gpt);
    const by = gpt < usageLines.value.length - 1 ? 1 : -1;
    moveOrder(usageLines.value[gpt], by);
    await expect(gpt + by);
    await api.e2eShot("barra-lateral-ia");
    moveOrder(usageLines.value[gpt + by], -by);
    await expect(gpt);
    // After a title: an AI's account by its number only, another program by its name — no account's own name.
    const suffixes = [...document.querySelectorAll(".sidebar .tab-program")].map((e) => e.textContent?.trim() ?? "");
    const odd = suffixes.filter((t) => !/^\(IA·\d+\)$/.test(t) && !/^— [^·]+$/.test(t));
    const named = suffixes.filter((t) => /principal|reserva|semlogin|trabalho/i.test(t));
    if (odd.length > 0 || named.length > 0) throw new Error(`na barra lateral: ${[...odd, ...named].join(" | ")}`);
    return `${seen.join(" → ")}; todas: ${suffixes.join(" | ")}`;
  });
  await sleepSteps(step);
}
