// The sidebar: every workspace, in the person's order, with its tabs under it.
//
// It runs the full height of the window, Finder-style. A workspace's dot says
// whether something runs in it — filled while busy, hollow at rest, so the
// shape carries the state as well as the hue (DESIGN.md). Folded, a workspace
// still says how many of its tabs wait on you.

import { effect, signal } from "@preact/signals";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { SPLIT_DOWN, SPLIT_RIGHT } from "../api";
import { endedADrag } from "../drag";
import type { RootTab } from "../layout";
import { mayArmRename, slowRename } from "../naming";
import { SIDEBAR_MIN, sidebarFloor, sidebarMax, tabKey } from "../state";
import {
  activeTab,
  activeWorkspace,
  closeTab,
  closeWorkspace,
  createWorkspace,
  generalTabs,
  editing,
  editingTabOn,
  finishTabName,
  finishWorkspaceName,
  gui,
  isMac,
  moveWorkspace,
  newTab,
  notice,
  putAway,
  select,
  setSidebarWidth,
  shownWorkspaces,
  split,
  startRename,
  tabActivity,
  tabBusy,
  tabLabel,
  tabSaid,
  tabMode,
  tabsByWorkspace,
  toggleFolded,
  toggleSidebar,
  workspaceLabel,
  workspaces,
  zoom,
  zoomReset,
} from "../store";
import { busyMark, holdsHeader, plainTitle, programOf } from "../claude";
import { tabAccountLabel } from "../ia";
import { isDormant, isSleeping, sleepTab, sleepWorkspace } from "../iaChores";
import { iaAvailable, tabAccount, usageLines } from "../iaStore";
import { homeRelative } from "../text";
import { info } from "../store";
import { workspaceState, workspaceTooltip } from "../tooltips";
import { zoomPercent } from "../zoom";
import { Battery } from "./Battery";
import { EmailKey } from "./Email";
import { PairingKey } from "./PairingKey";
import { PasswordKey } from "./Passwords";
import { AccountChevron } from "./AccountMenu";
import { ConfineButton, confineContextItems } from "./ConfineButton";
import { InlineEditor, openMenu } from "./common";
import { Glyph } from "./Glyph";
import * as icon from "./icons";
import { PaneMark } from "./paneIcons";
import { sidebarMove, startSidebarTabDrag, startWorkspaceDrag } from "./tabDrag";
import { LIME_GREEN } from "../theme";
import { tabLook, useBreath } from "./tabLook";
import { WindowMark } from "./windowMark";
import { shownElsewhere } from "../windowModel";
import { peers, severalWindows, windowLabel } from "../windowPeers";
import { MemoryMeter } from "./MemoryMeter";
import { UsageFooter } from "./UsageFooter";

function TabRow(props: { workspace: string; tab: RootTab; tabs: RootTab[]; index: number; selected: boolean }) {
  const { workspace, tab, tabs, index, selected } = props;
  const look = tabLook(workspace, tab, index, selected, true);
  const badge = useBreath(look.breathing);
  const renaming = editingTabOn("sidebar", workspace, tab.root.id);
  const rename = () => startRename(workspace, tab.root.id, "sidebar");
  const close = () => void closeTab(workspace, tab, look.label);
  // Carried by hand: the tab dims where it will land and the others slide to
  // leave the gap; another workspace's tab under the carried one lights.
  const carry = sidebarMove.value?.kind === "tab" ? sidebarMove.value : null;
  const mine = carry?.workspace === workspace;
  const carried = mine && carry.from === index;
  const offered = carry !== null && carry.into === workspace && carry.before === tab.root.id;
  const shown = mine ? carry.slid[index] : 0;
  const where = homeRelative(tab.root.cwd, info.value?.home ?? "");
  // What the tab said about itself (`keep estado`), after its title, and in its tooltip.
  const said = tabSaid(tab);
  // An AI says only the number of the account it runs on, its place in the
  // footer's list — "(IA·3)" —, and follows that list's order; any other
  // program says its name — "— pwsh" —, unless the title already is it.
  const account = tabAccount(workspace, tab.root);
  const program = tabAccountLabel(account.program, tab.root.command, account.key, account.running, usageLines.value, account.proven);
  const repeats = program === `— ${look.label}` || program === `— ${look.label.replace(/\.exe$/i, "")}`;
  const suffix = program && !repeats ? <span class="tab-program">{program}</span> : null;
  // A Claude Code whose conversation is still in memory, and not at work or waiting on you: the core would refuse.
  // The zzz pressed stays, turning, until the core answers.
  const sleeping = isSleeping(workspace, tab);
  const offersSleep =
    iaAvailable.value && account.program.kind === "claude" && !look.asleep && (sleeping || (!look.atWork && !look.wantsYou));
  // Another window has this tab in front.
  const elsewhere = shownElsewhere(peers.value, windowLabel.value, workspace, tab.root.id);
  return (
    <div
      ref={badge as never}
      class={`tab-row ${selected ? "selected" : ""} ${look.wantsYou ? "wants" : ""} ${carried ? "carried" : ""} ${offered ? "offered" : ""} ${offersSleep ? "has-zzz" : ""} ${look.unseen ? "unseen" : ""}`}
      style={look.wantsYou || look.unseen || shown ? { background: look.wantsYou ? look.fill : look.unseen ? LIME_GREEN : undefined, transform: shown ? `translateY(${shown}px)` : undefined } : undefined}
      title={[said, where].filter(Boolean).join("\n") || undefined}
      data-row={tabKey(workspace, tab.root.id)}
      onPointerDown={(e) => startSidebarTabDrag(e, workspace, tabs, index)}
      onClick={(e) => {
        // The click that ends a drag is not a click on the row.
        if (endedADrag()) return;
        select(workspace, tab.root.id);
        // Finder's slow click: the name of the tab already in front, clicked once, opens for typing.
        slowRename.disarm();
        const onName = (e.target as HTMLElement).closest(".tab-title") !== null;
        if (mayArmRename({ wasChosen: selected, onName, dragged: false, count: e.detail })) {
          slowRename.arm(rename, () => activeWorkspace.value === workspace && activeTab.value?.root.id === tab.root.id);
        }
      }}
      onDblClick={() => (slowRename.disarm(), rename())}
      onMouseDown={(e) => {
        if (e.button === 1) {
          e.preventDefault();
          close();
        }
      }}
      onContextMenu={(e) =>
        openMenu(e, [
          { label: "Renomear", hint: "F2", action: rename },
          { label: "Dividir à direita", action: () => (select(workspace, tab.root.id), void split(SPLIT_RIGHT)) },
          { label: "Dividir abaixo", action: () => (select(workspace, tab.root.id), void split(SPLIT_DOWN)) },
          "separator",
          { label: "Fechar a aba…", danger: true, action: close },
        ])
      }
    >
      {renaming ? (
        <InlineEditor
          value={gui.value.tabNames[tabKey(workspace, tab.root.id)] ?? look.label}
          onDone={(value, keyboard) => finishTabName(workspace, tab.root.id, value, keyboard)}
        />
      ) : (
        <span class="tab-label">
          {look.wantsYou ? (
            <span class="hand">
              <icon.Hand />
            </span>
          ) : (
            look.mark && (
              <span class="busy-mark" style={{ color: look.mark.color }}>
                {look.mark.glyph}
              </span>
            )
          )}
          <span
            class={`tab-title ${look.asleep ? "asleep" : ""}`}
            style={look.color ? { color: look.color } : undefined}
            onPointerLeave={() => slowRename.disarm()}
          >
            {look.label}
          </span>
          {tab.panes.length > 1 && <PaneMark />}
          {said && <span class="tab-said">{said}</span>}
          {suffix}
          <AccountChevron workspace={workspace} tab={tab} label={look.label} />
          {elsewhere && <WindowMark />}
        </span>
      )}
      {!renaming && offersSleep && (
        <button
          class={`row-zzz ${sleeping ? "sleeping" : ""}`}
          title={sleeping ? "Hibernando a conversa…" : "Hibernar agora a conversa desta aba: volta ao abrir a aba"}
          aria-label="Hibernar a conversa da aba"
          disabled={sleeping}
          onMouseDown={(e) => e.stopPropagation()}
          // Not the row's rename: a double click on a button is two presses of the button.
          onDblClick={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            void sleepTab(workspace, tab.root.id);
          }}
        >
          <icon.Zzz size={9} />
        </button>
      )}
      {!renaming && (
        <button
          class="row-x"
          title="Fechar a aba"
          aria-label="Fechar a aba"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            close();
          }}
        >
          <icon.Close size={8} />
        </button>
      )}
    </div>
  );
}

function WorkspaceGroup(props: { name: string }) {
  const { name } = props;
  const tabs = tabsByWorkspace.value.get(name) ?? [];
  // The workspace's general tab (`keep geral`) is the header itself, on the same line (24/11/2026): not listed under it.
  const general = tabs.find((t) => generalTabs.value.has(tabKey(name, t.root.id)));
  const listed = tabs.filter((t) => t !== general);
  const folded = gui.value.folded.includes(name);
  const current = activeWorkspace.value === name;
  const host = workspaces.value.find((w) => w.name === name)?.host;
  const workspaceSleeping = tabs.some((t) => isSleeping(name, t));
  const generalAccount = general && tabAccount(name, general.root);
  const generalProgram =
    general && generalAccount
      ? tabAccountLabel(generalAccount.program, general.root.command, generalAccount.key, generalAccount.running, usageLines.value, generalAccount.proven)
      : "";
  // The header's lime waits for every tab under it (pedido de 25/11/2026): until then, a turn simply over.
  const held = listed.some((t) => holdsHeader(tabActivity(name, t), tabBusy(name, t), isDormant(name, t)));
  // Folded, the header is marked as the tab on screen would be while one of its tabs is it (pedido de 27/11/2026).
  const shownHere = current && folded;
  const generalLook = general && tabLook(name, general, 0, current && (general === activeTab.value || folded), true, held);
  // One dot for each tab under the header at work, in that tab's colour (its title's, or the mark's before it where
  // the title has none of its own), folded or not: the header is never grey while something in here works.
  const dots = listed
    .filter((t) => tabBusy(name, t))
    .map((t) => {
      const activity = tabActivity(name, t);
      const own = !!tabMode(name, t) || (activity !== undefined && activity !== "working");
      const color = (own && tabLook(name, t, 0, false, true).color) || busyMark(programOf(t.root.command, t.root.title)).color;
      return { id: t.root.id, color };
    });
  const waiting = tabs.filter((t) => tabActivity(name, t) === "waitingForYou").length;
  const renaming = editing.value?.kind === "workspace" && editing.value.workspace === name;
  const rename = () => (editing.value = { kind: "workspace", workspace: name });
  const selectedTab = activeTab.value;
  const ordered = shownWorkspaces.value.map((w) => w.name);
  const position = ordered.indexOf(name);
  // Carried by hand: this group goes where the gap is and its header dims,
  // the others slide aside; a tab of another workspace over the header lights it.
  const carry = sidebarMove.value;
  const group = carry?.kind === "workspace" ? carry : null;
  const carried = group?.name === name;
  const shown = group ? group.slid[position] ?? 0 : 0;
  const offered = carry?.kind === "tab" && carry.into === name && carry.before === null;
  const live = workspaces.value.find((w) => w.name === name)?.tabs.filter((t) => !t.finished) ?? [];
  const tooltip = workspaceTooltip({
    name,
    label: workspaceLabel(name),
    tabs: tabs.length,
    state: workspaceState(live),
    // What runs, by the title it is shown under; a pane beside the root is named by its own.
    running: tabs.flatMap((tab, i) =>
      tab.panes.filter((p) => p.busy).map((p) => (p.id === tab.root.id ? tabLabel(name, tab, i) : plainTitle(p.title, p.command || `painel ${p.id}`))),
    ),
  });
  return (
    <section
      class={`workspace ${current ? "current" : ""}`}
      data-workspace={name}
      style={shown ? { transform: `translateY(${shown}px)` } : undefined}
    >
      <div
        class={`workspace-row ${carried ? "carried" : ""} ${offered ? "offered" : ""} ${general ? "is-general" : ""} ${
          general && current && general === selectedTab ? "general-chosen" : shownHere ? "shown-here" : ""
        } ${generalLook?.wantsYou ? "wants" : ""} ${generalLook?.unseen ? "unseen" : ""}`}
        style={generalLook?.wantsYou ? { background: generalLook.fill } : generalLook?.unseen ? { background: LIME_GREEN } : undefined}
        title={tooltip}
        onPointerDown={(e) => !renaming && startWorkspaceDrag(e, name)}
        onClick={(e) => {
          // The click that ends a drag is not a click on the header.
          if (endedADrag()) return;
          // Standing for the general tab, the header enters it.
          if (general) select(name, general.root.id);
          else select(name);
          // Finder's slow click: the name of the workspace in front, clicked once, opens for typing.
          slowRename.disarm();
          const onName = (e.target as HTMLElement).closest(".workspace-name") !== null;
          if (mayArmRename({ wasChosen: current, onName, dragged: false, count: e.detail })) {
            slowRename.arm(rename, () => activeWorkspace.value === name);
          }
        }}
        onDblClick={() => (slowRename.disarm(), rename())}
        onContextMenu={(e) =>
          openMenu(e, [
            { label: "Nova aba aqui", action: () => void newTab(name) },
            { label: "Renomear", action: rename },
            { label: folded ? "Mostrar as abas" : "Recolher as abas", action: () => toggleFolded(name) },
            ...confineContextItems(name),
            "separator",
            { label: "Mover para cima", disabled: position === 0, action: () => moveWorkspace(name, ordered[position - 1]) },
            {
              label: "Mover para baixo",
              disabled: position === ordered.length - 1,
              action: () => moveWorkspace(name, ordered[position + 2] ?? null),
            },
            "separator",
            {
              label: "Remover da barra lateral",
              help: "O workspace continua rodando; Ir para (Ctrl+Shift+P) o traz de volta.",
              action: () => putAway(name),
            },
            { label: "Fechar o workspace…", danger: true, action: () => void closeWorkspace(name) },
          ])
        }
      >
        {renaming ? (
          <InlineEditor
            value={workspaceLabel(name)}
            onDone={(value, keyboard) => finishWorkspaceName(name, value, keyboard)}
          />
        ) : (
          <>
            {/* Standing for the general tab, the name wears that tab's hand and ink, as a tab row does. */}
            {generalLook?.wantsYou && (
              <span class="hand">
                <icon.Hand />
              </span>
            )}
            {/* A workspace of another computer wears the server's mark, and says which (docs/remoto.md). */}
            {host && (
              <span class="host-badge" title={`em ${host}`} aria-label={`em ${host}`}>
                <Glyph name="server" size={12} />
              </span>
            )}
            <span
              class="workspace-name"
              style={generalLook?.color ? { color: generalLook.color } : undefined}
              onPointerLeave={() => slowRename.disarm()}
            >
              {workspaceLabel(name)}
            </span>
            {/* The general tab's account, "(IA·1)", and its chevron, as on a tab row: its AI is chosen from here too. */}
            {general && generalProgram && <span class="tab-program">{generalProgram}</span>}
            {general && <AccountChevron workspace={name} tab={general} label={workspaceLabel(name)} origin="cabecalho" />}
          </>
        )}
        {dots.length > 0 && (
          <span class="header-dots" aria-label="trabalhando">
            {dots.map((d) => (
              <span key={d.id} class="header-dot" style={{ background: d.color }} />
            ))}
          </span>
        )}
        {folded && waiting > 0 && (
          <span class="waiting-count" title={`${waiting} aba(s) esperando você`}>
            <icon.Hand />
            {waiting}
          </span>
        )}
        <span class="header-spacer" />
        {/* The general tab's own zzz and ×, which are the workspace's: it and every tab under it, after a yes. */}
        <button
          class={`hdr-btn zzz ${workspaceSleeping ? "sleeping" : ""}`}
          title="Hibernar o workspace: a aba geral e as abas dele saem da memória"
          aria-label="Hibernar o workspace"
          disabled={workspaceSleeping}
          onClick={(e) => {
            e.stopPropagation();
            void sleepWorkspace(name, workspaceLabel(name), tabs.length);
          }}
        >
          <icon.Zzz />
        </button>
        <button
          class="hdr-btn close"
          title="Fechar o workspace: a aba geral e todas as abas dele"
          aria-label="Fechar o workspace"
          onClick={(e) => {
            e.stopPropagation();
            void closeWorkspace(name);
          }}
        >
          <icon.Close />
        </button>
        <ConfineButton name={name} />
        <button
          class="hdr-btn plus"
          title={`Nova aba em ${workspaceLabel(name)}`}
          aria-label="Nova aba neste workspace"
          onClick={(e) => {
            e.stopPropagation();
            void newTab(name);
          }}
        >
          <icon.Plus />
        </button>
        {listed.length > 0 ? (
          <button
            class={`hdr-btn fold ${folded ? "" : "open"}`}
            title={folded ? "Mostrar as abas" : "Recolher as abas"}
            aria-label={folded ? "Mostrar as abas" : "Recolher as abas"}
            onClick={(e) => {
              e.stopPropagation();
              toggleFolded(name);
            }}
          >
            <icon.ChevronRight />
          </button>
        ) : (
          <span class="hdr-gap" />
        )}
      </div>
      <div class={`tabs ${folded ? "folded" : ""}`} aria-hidden={folded}>
        <div class="tabs-inner">
          {listed.map((tab, i) => (
            <TabRow
              key={tabKey(name, tab.root.id)}
              workspace={name}
              tab={tab}
              tabs={listed}
              index={i}
              selected={current && tab === selectedTab}
            />
          ))}
        </div>
      </div>
    </section>
  );
}

function ZoomControl() {
  const level = gui.value.zoom;
  return (
    <div class="zoom" role="group" aria-label="Zoom">
      <button title="Diminuir o zoom (Ctrl+-)" aria-label="Diminuir o zoom" onClick={() => zoom(-1)} disabled={level <= 0.5}>
        <icon.Minus />
      </button>
      <button
        class={`zoom-level ${level !== 1 ? "zoomed" : ""}`}
        title="Voltar a 100% (Ctrl+0)"
        onClick={zoomReset}
      >
        {zoomPercent(level)}
      </button>
      <button title="Aumentar o zoom (Ctrl+=)" aria-label="Aumentar o zoom" onClick={() => zoom(1)} disabled={level >= 3}>
        <icon.Plus />
      </button>
    </div>
  );
}

/** A new workspace is named where it is made: the field under the list, and return. */
function NewWorkspaceField() {
  const [value, setValue] = useState("");
  // The first of all, not the first of a window opened beside others that have theirs.
  const empty = shownWorkspaces.value.length === 0 && !severalWindows.value;
  return (
    <label class="new-workspace" title="Novo workspace (Ctrl+Shift+N)">
      <icon.Plus />
      <input
        value={value}
        placeholder={empty ? "Nome do primeiro workspace" : "Novo workspace"}
        spellcheck={false}
        onInput={(e) => setValue((e.currentTarget as HTMLInputElement).value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key !== "Enter") return;
          const name = value.trim();
          if (!name) return;
          setValue("");
          void createWorkspace(name, null);
        }}
      />
    </label>
  );
}

/**
 * The narrowest the sidebar may be: what its top row needs (the zoom, the battery when it shows, the button that
 * hides the sidebar), measured as the zoom and the battery change it.
 */
const floor = signal(SIDEBAR_MIN);

/**
 * Nor narrower than its rows that must stay whole need (pedido de 27/11/2026): a workspace's header and an AI
 * account's line in the footer — the macOS sidebar's `SidebarWidths`. A tab's name may still be cut.
 */
const rowsFloor = signal(0);
const WHOLE_ROWS = ".workspace-row, .usage-compact, .usage-title-row, .usage-bar";

/** The narrowest the sidebar may be now: the top row's, and the rows', up to the widest it may be. */
const least = () => Math.max(floor.value, Math.min(rowsFloor.value, sidebarMax()));

/**
 * The sidebar's width with every row of `WHOLE_ROWS` in `card` whole: its width now plus the most any row is short,
 * measured on a copy of the row with each part at its whole width (`.measure-whole`), in the font and zoom of the
 * moment. 0 with no row to measure.
 */
function wholeRowsWidth(card: HTMLElement): number {
  const sidebar = card.closest<HTMLElement>(".sidebar");
  let short = -Infinity;
  for (const row of card.querySelectorAll<HTMLElement>(WHOLE_ROWS)) {
    const had = row.getBoundingClientRect().width;
    if (had === 0 || !row.parentElement) continue;
    const copy = row.cloneNode(true) as HTMLElement;
    copy.classList.add("measure-whole");
    copy.setAttribute("aria-hidden", "true");
    row.parentElement.appendChild(copy);
    short = Math.max(short, copy.getBoundingClientRect().width - had);
    copy.remove();
  }
  return sidebar && short > -Infinity ? Math.ceil(sidebar.getBoundingClientRect().width + short) : 0;
}

/** The sidebar's right edge, dragged to make it wider or narrower: the margin between its card and the terminal. */
function Resizer() {
  const start = useRef<{ x: number; width: number } | null>(null);
  return (
    <div
      class="sidebar-resizer"
      onPointerDown={(e) => {
        (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        start.current = { x: e.clientX, width: Math.max(gui.value.sidebar.width, least()) };
      }}
      onPointerMove={(e) => {
        if (!start.current) return;
        const width = start.current.width + e.clientX - start.current.x;
        setSidebarWidth(Math.round(Math.min(Math.max(sidebarMax(), least()), Math.max(least(), width))));
      }}
      onPointerUp={() => (start.current = null)}
      onDblClick={() => setSidebarWidth(250)}
    />
  );
}

export function Sidebar() {
  const width = Math.max(gui.value.sidebar.width, least());
  const items = useRef<HTMLDivElement>(null);
  const card = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = card.current;
    if (!el) return;
    // Measured a moment after what changes the rows (names, accounts, the zoom, the width), at most four times a second.
    let timer = 0;
    const measure = () => {
      timer = 0;
      const next = wholeRowsWidth(el);
      // The copies measured are not a change of the rows.
      changes.takeRecords();
      if (next !== rowsFloor.value) rowsFloor.value = next;
    };
    const later = () => {
      if (!timer) timer = window.setTimeout(measure, 250);
    };
    const changes = new MutationObserver(later);
    changes.observe(el, { subtree: true, childList: true, characterData: true });
    const sizes = new ResizeObserver(later);
    sizes.observe(el);
    // The zoom grows every text without changing the card or its rows' nodes.
    const zoomed = effect(() => {
      void gui.value.zoom;
      later();
    });
    measure();
    return () => {
      zoomed();
      changes.disconnect();
      sizes.disconnect();
      if (timer) window.clearTimeout(timer);
    };
  }, []);
  useLayoutEffect(() => {
    const row = items.current;
    const head = row?.parentElement;
    if (!row || !head) return;
    const measure = () => {
      const style = getComputedStyle(head);
      const next = sidebarFloor(row.getBoundingClientRect().width, parseFloat(style.paddingLeft) + parseFloat(style.paddingRight));
      if (next !== floor.value) floor.value = next;
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(row);
    return () => observer.disconnect();
  }, []);
  return (
    // The margin around the card drags the window, as the row at the top does.
    <aside class="sidebar" style={{ width: `${width}px` }} data-tauri-drag-region>
      <div class="sidebar-card" ref={card}>
        <div class={`sidebar-head ${isMac.value ? "inset" : ""}`} data-tauri-drag-region>
          <div class="sidebar-head-items" ref={items}>
            <Battery />
            <PasswordKey />
            <EmailKey />
            <PairingKey />
            <ZoomControl />
            <button class="round-button" title="Esconder a barra lateral" aria-label="Esconder a barra lateral" onClick={toggleSidebar}>
              <icon.Sidebar />
            </button>
          </div>
        </div>
        <div class={`sidebar-list ${sidebarMove.value ? "moving" : ""}`}>
          {shownWorkspaces.value.map((w) => (
            <WorkspaceGroup key={w.name} name={w.name} />
          ))}
          <NewWorkspaceField />
        </div>
        <MemoryMeter />
        <UsageFooter />
        {notice.value && (
          <div class="sidebar-foot">
            <div class="notice">{notice.value}</div>
          </div>
        )}
      </div>
      <Resizer />
    </aside>
  );
}
