// The usage footer at the bottom of the sidebar: every signed-in account in
// the order of priority, its windows as bars, and when each starts over —
// the macOS app's footer (UI/UsageFooter.swift), with its rules and words.
//
// Set apart by a rule and quiet until something is near its limit: the bars
// are the ink of resting text, and only a window past 75% takes a colour —
// amber, then red from 90. The figure is always written beside the bar, so
// the colour is never the only thing saying it.

import {
  AUTOMATION_TITLES,
  automationRow,
  STALE_AFTER_S,
  accountHelp,
  available,
  barHelp,
  creditRows,
  nearStop,
  money,
  engineTitle,
  isUsedBy,
  jevHelp,
  jevNote,
  level,
  lineId,
  noteText,
  numberedName,
  orderKeyOf,
  percentText,
  untilText,
  type AutomationSwitch,
  type Cambio,
  type CreditRow,
  type Engine,
  type JevLine,
  type UsageLine,
  type UsageWindow,
} from "../ia";
import {
  automation,
  editWeeklyPace,
  footerFolded,
  iaAvailable,
  jev,
  measureNow,
  measuring,
  moveOrder,
  removeAccount,
  removing,
  accountOn,
  fableOn,
  setAccountOff,
  selectedAccount,
  toggleAutomation,
  toggleFooter,
  usageClock,
  weeklyPace,
  usageLines,
  usageNotice,
  accountWarning,
  dismissAccountWarning,
  dismissNotice,
} from "../iaStore";
import { busyMark } from "../claude";
import { dismissLua, luaLine } from "../luaStore";
import { openSignInMenu } from "./AccountMenu";
import * as icon from "./icons";

/**
 * A yellow warning and its × (pedido de 04/12/2026): the × at the right of its first line, as faint as the arrows,
 * sharp while the pointer is over the warning; pressed, the warning goes (`iaStore` says until when). Colour stays the
 * warning's: the × is ink, as every control of the footer.
 */
function Dismissable(props: { name: string; text: string; label?: string; onDismiss: () => void }) {
  return (
    <div class="usage-notice-row" data-warning={props.name}>
      <div class="usage-notice" role="status" aria-label={props.label}>
        {props.text}
      </div>
      <button
        class="usage-arrow usage-dismiss"
        title="Dispensar aviso"
        aria-label="Dispensar aviso"
        data-dismiss={props.name}
        onClick={props.onDismiss}
      >
        <icon.Close />
      </button>
    </div>
  );
}

/** Expanded bars: Fable's weekly window before the general "7d"; the folded row keeps the core's order. */
function fableBeforeTotal<T extends { label: string }>(w: T[]): T[] {
  const total = w.findIndex((x) => x.label === "7d");
  const fable = w.findIndex((x) => x.label === "Fable");
  if (total < 0 || fable < total) return w;
  const out = [...w];
  [out[total], out[fable]] = [out[fable], out[total]];
  return out;
}

/** ▲ and ▼: one place up or down. The first has nowhere up to go and the last nowhere down; each keeps the other's place. */
function Arrows(props: { line: UsageLine; index: number; count: number; switchHere?: boolean }) {
  const { line, index, count, switchHere = true } = props;
  const name = numberedName(index + 1, line.account);
  const arrow = (up: boolean, shown: boolean) => (
    <button
      class={`usage-arrow ${shown ? "" : "hidden"}`}
      title={up ? "Subir na ordem de prioridade" : "Descer na ordem de prioridade"}
      aria-label={`${up ? "Subir" : "Descer"} ${name}`}
      aria-hidden={!shown}
      tabIndex={shown ? 0 : -1}
      onClick={() => shown && moveOrder(line, up ? -1 : 1)}
    >
      {up ? <icon.Up /> : <icon.Down />}
    </button>
  );
  return (
    <span class="usage-arrows">
      {/* Unfolded, the switch stands beside the bar of all the account's models; here its place stays. */}
      <AccountSwitch line={line} index={index} shown={switchHere} />
      {arrow(true, index > 0)}
      {arrow(false, index < count - 1)}
    </span>
  );
}

/**
 * The account's bin: deleting it from the Keep is asked first, in a question that names it and says what goes and
 * where its tabs go (pedido de 04/12/2026). Unfolded only, beside the address (without one, beside the name); as faint
 * as the arrows, red under the pointer; while the core is deleting it, nothing to press.
 */
function RemoveButton(props: { line: UsageLine; name: string }) {
  const { line, name } = props;
  const busy = removing.value.has(orderKeyOf(line.account));
  return (
    <button
      class="usage-arrow usage-remove"
      title="Excluir esta conta do Keep"
      aria-label={`Excluir ${name}`}
      data-remove={orderKeyOf(line.account)}
      disabled={busy}
      onClick={() => void removeAccount(line)}
    >
      <icon.Trash />
    </button>
  );
}

/** The account's switch, as the Jev's: off, no conversation uses it, and its use is still measured. */
function AccountSwitch(props: { line: UsageLine; index: number; shown: boolean }) {
  const { line, index, shown } = props;
  const on = accountOn(line);
  return (
    <button
      class={`usage-switch usage-account-switch ${on ? "on" : ""} ${shown ? "" : "hidden"}`}
      role="switch"
      aria-checked={on}
      aria-label={`Conta ${numberedName(index + 1, line.account)}`}
      aria-hidden={!shown}
      tabIndex={shown ? 0 : -1}
      title={
        // A Claude account's is for the models other than Fable, which has its own beside its bar.
        on
          ? `Ligada: as conversas${outsideFable(line)} a usam. Desligar mantém a conta e a medição, e nenhuma conversa${outsideFable(line)} a usa`
          : `Desligada: nenhuma conversa${outsideFable(line)} a usa; o consumo segue medido. Ligar a devolve à fila`
      }
      onClick={() => shown && void setAccountOff(line, on)}
    >
      <span class="usage-switch-track">
        <span class="usage-switch-knob" />
      </span>
    </button>
  );
}

/**
 * The bar the account's switch stands beside, unfolded: the weekly one of all its models ("7d"), else the first that
 * is not Fable's; null without one (the switch stays by the name).
 */
export function switchBar(windows: readonly UsageWindow[]): string | null {
  const bars = windows.map((w) => w.label).filter((l) => l !== "Fable");
  return bars.includes("7d") ? "7d" : (bars[0] ?? null);
}

const outsideFable = (line: UsageLine): string => (line.account.engine === "claude" ? " fora do Fable" : "");

/**
 * The switches' column beside a bar (pedido de 02/12/2026): the account's switch beside the bar of all its models, a
 * Claude account's Fable switch beside its Fable bar, and the column empty beside the others, so the bars stay one
 * length.
 */
function SwitchColumn(props: { line: UsageLine; index: number; label: string; accountBar: string }) {
  const { line, index, label, accountBar } = props;
  return (
    <span class="usage-arrows">
      {label === "Fable" && line.account.engine === "claude" ? (
        <FableSwitch line={line} index={index} />
      ) : (
        <AccountSwitch line={line} index={index} shown={label === accountBar} />
      )}
      <span class="usage-arrow hidden" aria-hidden="true" />
      <span class="usage-arrow hidden" aria-hidden="true" />
    </span>
  );
}

/** A Claude account's Fable switch: off, no conversation in Fable uses the account, and its use is still measured. */
function FableSwitch(props: { line: UsageLine; index: number }) {
  const { line, index } = props;
  const on = fableOn(line);
  return (
    <button
      class={`usage-switch usage-account-switch ${on ? "on" : ""}`}
      role="switch"
      aria-checked={on}
      aria-label={`Fable da conta ${numberedName(index + 1, line.account)}`}
      data-switch={`fable-${orderKeyOf(line.account)}`}
      title={
        on
          ? "Fable ligado nesta conta: as conversas no Fable a usam. Desligar mantém a medição, e nenhuma conversa no Fable a usa"
          : "Fable desligado nesta conta: nenhuma conversa no Fable a usa; o consumo segue medido. Ligar o devolve à fila"
      }
      onClick={() => void setAccountOff(line, on, true)}
    >
      <span class="usage-switch-track">
        <span class="usage-switch-knob" />
      </span>
    </button>
  );
}

function Bar(props: { window: UsageWindow; name: string; nowMs: number }) {
  const { window, name, nowMs } = props;
  const lvl = level(window.percent);
  const until = untilText(window.resetsAt, nowMs);
  const width = Math.min(100, Math.max(0, window.percent));
  return (
    <div
      class="usage-bar"
      title={barHelp(window, nowMs)}
      role="meter"
      aria-valuenow={Math.round(window.percent)}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-label={`${name} ${window.label} ${percentText(window.percent)}${until ? ` reinicia em ${until}` : ""}`}
    >
      <span class="usage-bar-label">{window.label}</span>
      <span class="usage-track">
        <span class={`usage-fill ${lvl}`} style={{ width: `max(2px, ${width}%)` }} />
      </span>
      <span class={`usage-percent ${lvl}`}>{percentText(window.percent)}</span>
      <span class="usage-until">{until ?? ""}</span>
    </div>
  );
}

/**
 * "2 · Claude": the place in the order, which the arrows change and the tabs
 * call the account by ("IA·2"), then the service. Never the order's own
 * names for the accounts ("principal", "reserva"): an account is its place
 * in this list (13/10/2026).
 */
/**
 * Claude's `✳` or Codex's `◆`, in the colours the sidebar marks their tabs with: which service the row is, folded
 * too, where the row says only the login's name (pedido de 27/11/2026) — the macOS footer's `engineMark`.
 */
function EngineMark(props: { engine: Engine }) {
  const mark = busyMark(props.engine);
  const name = engineTitle(props.engine);
  return (
    <span class="usage-engine" style={{ color: mark.color }} title={name} role="img" aria-label={name}>
      {mark.glyph}
    </span>
  );
}

function Heading(props: { text: string; index: number; used: boolean }) {
  return (
    <span class={`usage-name ${props.used ? "used" : ""}`}>
      <span class="usage-place">{props.index + 1} · </span>
      {props.text}
    </span>
  );
}

function PaceButton(props: { line?: UsageLine; index?: number }) {
  const global = weeklyPace.value;
  if (global === null) return null;
  const { line, index = 0 } = props;
  const own = line?.account.weeklyPace;
  const value = own ?? global;
  const title = line ? `Ritmo da ${numberedName(index + 1, line.account)}` : "Ritmo do Claude";
  const key = line && orderKeyOf(line.account);
  return (
    <button
      class="usage-pace"
      title={`Ajustar ${title.toLowerCase()}`}
      onClick={() => void editWeeklyPace(value, key, title)}
    >
      {line ? "Ritmo" : title} · {value.toLocaleString("pt-BR")}%/h{line && own == null ? " (global)" : ""}
    </button>
  );
}

function Block(props: { line: UsageLine; index: number; count: number; nowMs: number }) {
  const { line, index, count, nowMs } = props;
  const selected = selectedAccount.value;
  const used = isUsedBy(line.account, selected.key, selected.running);
  const stale = line.problem !== null || line.measuredAt === null || nowMs / 1000 - line.measuredAt > STALE_AFTER_S;
  const help = accountHelp(line, index + 1, nowMs, used);
  const note = noteText(line, nowMs);
  const name = engineTitle(line.account.engine);
  const numbered = numberedName(index + 1, line.account);
  const accountBar = switchBar(line.reading?.windows ?? []);
  return (
    <div class="usage-block" data-account={orderKeyOf(line.account)}>
      <div class="usage-title-row">
        <span class="usage-title" title={help}>
          <EngineMark engine={line.account.engine} />
          <Heading text={name} index={index} used={used} />
          {used && <span class="usage-live" title="Conta usada nesta aba" aria-label="Conta usada nesta aba" />}
          {!line.account.email && <RemoveButton line={line} name={numbered} />}
        </span>
        <Arrows line={line} index={index} count={count} switchHere={accountBar === null} />
      </div>
      {/* Which login this is, written out: the place says which one the order means, the address which one the service does. */}
      {line.account.email && (
        <div class="usage-email-row">
          <span class="usage-email" title={help}>
            {line.account.email}
          </span>
          <RemoveButton line={line} name={numbered} />
        </div>
      )}
      {line.reading && line.reading.windows.length > 0 && (
        <div class={`usage-bars ${stale ? "stale" : ""}`}>
          {fableBeforeTotal(line.reading.windows).map((w, i) => (
            <div class="usage-bar-row" key={`${w.label}${i}`}>
              <Bar window={w} name={numbered} nowMs={nowMs} />
              {accountBar !== null && <SwitchColumn line={line} index={index} label={w.label} accountBar={accountBar} />}
            </div>
          ))}
        </div>
      )}
      {line.account.engine === "claude" && <PaceButton line={line} index={index} />}
      {note && <div class={`usage-note ${line.reading?.limitReached ? "critical" : ""}`}>{note}</div>}
    </div>
  );
}

/**
 * Folded: the account by its address — what tells two logins of one service
 * apart — and the figures of its first two windows, each in its own colour.
 */
function Compact(props: { line: UsageLine; index: number; count: number }) {
  const { line, index, count } = props;
  const selected = selectedAccount.value;
  const used = isUsedBy(line.account, selected.key, selected.running);
  const windows = fableBeforeTotal(line.reading?.windows ?? []).slice(0, 2);
  const name = engineTitle(line.account.engine);
  const numbered = numberedName(index + 1, line.account);
  const figures = windows.map((w) => `${w.title}: ${percentText(w.percent)}`);
  const help = [numbered, ...(line.account.email ? [line.account.email] : []), ...figures].join("\n");
  return (
    <div class="usage-compact" data-account={orderKeyOf(line.account)}>
      <span class="usage-compact-name" title={help}>
        <EngineMark engine={line.account.engine} />
        <Heading text={line.account.email?.split("@")[0] ?? name} index={index} used={used} />
      </span>
      <span class="usage-compact-figures" aria-label={`${numbered} ${windows.map((w) => percentText(w.percent)).join(" · ")}`}>
        {windows.length === 0 ? (
          <span class="faint">—</span>
        ) : (
          windows.map((w, i) => (
            <span key={i}>
              {i > 0 && <span class="faint"> · </span>}
              <span class={`usage-percent-inline ${level(w.percent)}`}>{percentText(w.percent)}</span>
            </span>
          ))
        )}
      </span>
      <Arrows line={line} index={index} count={count} />
    </div>
  );
}

/**
 * One of the Jev's counters: `spent` colours the figure and, with `bar`, is the bar (the balance has none: the space
 * stays, so the figures line up); the figure the dollars beside it.
 */
function CreditBar(props: { row: CreditRow; cambio: Cambio | null }) {
  const { row, cambio } = props;
  const lvl = level(row.spent);
  return (
    <div
      class="usage-bar"
      title={row.help}
      role={row.bar ? "meter" : "group"}
      aria-valuenow={row.bar ? Math.round(row.spent) : undefined}
      aria-valuemin={row.bar ? 0 : undefined}
      aria-valuemax={row.bar ? 100 : undefined}
      aria-label={`Jev ${row.label}: ${row.says} ${money(row.figure, cambio)}`}
    >
      <span class="usage-bar-label">{row.label}</span>
      <span class={row.bar ? "usage-track" : "usage-track-none"}>
        {row.bar && (
          <span class={`usage-fill ${lvl}`} style={{ width: `max(2px, ${Math.min(100, Math.max(0, row.spent))}%)` }} />
        )}
      </span>
      <span class={`usage-dollars ${lvl}`}>{money(row.figure, cambio)}</span>
    </div>
  );
}

/**
 * "Jev · OpenRouter": "gasto", the Keep's alone (what the Keep's key spent, its
 * bar against the key's ceiling or the credit bought), and "saldo", what is
 * left of the account's credit, with no bar — the macOS footer's `jevBlock`.
 */
function JevBlock(props: { line: JevLine; nowMs: number }) {
  const { line, nowMs } = props;
  const stale = line.problem !== null || line.measuredAt === null || nowMs / 1000 - line.measuredAt > STALE_AFTER_S;
  const note = jevNote(line, nowMs);
  return (
    <div class="usage-block" data-account="jev">
      <div class="usage-title-row">
        <span class="usage-title" title={jevHelp(line, nowMs)}>
          <span class="usage-name">Jev · OpenRouter</span>
        </span>
        <JevSwitch />
      </div>
      {line.credit && (
        <div class={`usage-bars ${stale ? "stale" : ""}`}>
          {creditRows(line.credit, line.cambio).map((row) => (
            <CreditBar key={row.label} row={row} cambio={line.cambio} />
          ))}
        </div>
      )}
      {note && <div class="usage-note">{note}</div>}
    </div>
  );
}

/** Folded: the Jev on one line, with what it can still spend, coloured by how near it is to stopping. */
function JevCompact(props: { line: JevLine; nowMs: number }) {
  const { line, nowMs } = props;
  const c = line.credit;
  const figure = c ? money(available(c), line.cambio) : "—";
  const spent = c ? nearStop(c) : 0;
  return (
    <>
      <div class="usage-compact" data-account="jev">
        <span class="usage-compact-name" title={jevHelp(line, nowMs)}>
          <span class="usage-name">Jev · OpenRouter</span>
        </span>
        <span class="usage-compact-figures" aria-label={`Jev OpenRouter restam ${figure}`}>
          <span class={`usage-percent-inline ${level(spent)}`}>{figure}</span>
        </span>
        <JevSwitch />
      </div>
    </>
  );
}

const JEV_HELP = (on: boolean) =>
  on
    ? "Jev ligado: escolhe modelo, esforço e Ponytail a cada mensagem do Claude e do Codex, e responde as perguntas de decisão"
    : "Jev desligado: as mensagens e as perguntas seguem sem ele";

/**
 * The Jev's switch (pedido de 27/11/2026): right of its figure, where an account's switch is — the same size and
 * style, and its arrows' place left empty, so it stands in their column, folded or not.
 */
function JevSwitch() {
  const on = automation.value?.jev;
  if (on === null || on === undefined) return null;
  return (
    <span class="usage-arrows">
      <button
        class={`usage-switch usage-account-switch ${on ? "on" : ""}`}
        role="switch"
        aria-checked={on}
        aria-label="Jev"
        title={JEV_HELP(on)}
        data-switch="jev"
        onClick={() => toggleAutomation("jev")}
      >
        <span class="usage-switch-track">
          <span class="usage-switch-knob" />
        </span>
      </button>
      <span class="usage-arrow hidden" aria-hidden="true" />
      <span class="usage-arrow hidden" aria-hidden="true" />
    </span>
  );
}

/** One switch: the name, and a track whose knob sits right when it is on. */
function Switch(props: { id: string; title: string; on: boolean; help: string; onToggle: () => void }) {
  const { id, title, on, help, onToggle } = props;
  return (
    <button
      class={`usage-switch ${on ? "on" : ""}`}
      role="switch"
      aria-checked={on}
      aria-label={title}
      title={help}
      data-switch={id}
      onClick={onToggle}
    >
      <span class="usage-switch-name">{title}</span>
      <span class="usage-switch-track">
        <span class="usage-switch-knob" />
      </span>
    </button>
  );
}

/** What each switch does, on and off: the hover text. */
function automationHelp(which: AutomationSwitch, on: boolean): string {
  switch (which) {
    case "jev":
      return JEV_HELP(on);
    case "ponytail":
      return on
        ? "Ponytail ligado no Claude e no Codex: entra quando o Jev decide ou quando a própria IA o chama"
        : "Ponytail desligado: nem o Jev nem as IAs o usam";
    case "pr-agent":
      return on
        ? "PR Agent ligado no Claude e no Codex: revisa o PR antes do merge, pela assinatura do Claude"
        : "PR Agent desligado: as IAs não revisam com ele";
    case "keep":
      return on
        ? "Skill do Keep ligada no Claude e no Codex: as IAs leem, digitam, rodam e esperam nas abas pelo comando keep"
        : "Skill do Keep desligada: as IAs não dirigem as abas pelo comando keep";
    case "impeccable":
      return on
        ? "Impeccable ligado: critica, audita e acerta as telas que a IA faz, e confere cada arquivo de tela editado"
        : "Impeccable desligado: a IA faz as telas sem ele";
    case "seguranca":
      return on
        ? "Segurança ligada no Claude e no Codex: orienta em segurança; a auditoria completa só roda quando você pede"
        : "Segurança desligada: as IAs não têm a skill de auditoria";
    case "engenharia":
      return on
        ? "Engenharia ligada no Claude e no Codex: diagnóstico com teste vermelho antes da hipótese, e TDD sem teste que passa sempre"
        : "Engenharia desligada: as IAs não têm as skills de diagnóstico e TDD";
  }
}

/**
 * One row of switches, each on or off — the macOS footer's `switches`. The
 * first, "Jev ⏻  Ponytail ⏻  PR Agent ⏻  Keep ⏻": who works for the AIs. The
 * Jev chooses each message's model, effort and whether it takes the Ponytail's
 * rules, and answers the AIs' questions; the Ponytail is the plugin in Claude
 * and Codex, there for the Jev and the AIs; the PR Agent is the skill that
 * reviews a PR before the merge; the Keep's skill teaches them to drive its
 * tabs with `keep` (05/12/2026). The second, "Impeccable ⏻  Segurança ⏻
 * Engenharia ⏻" (02/12/2026): the skills the AIs call on by themselves for a
 * screen, a security question or a bug and its tests. Each row always one
 * line: in a narrow sidebar the names shrink (06/11/2026).
 */
function Switches(props: { row: 1 | 2 }) {
  const state = automation.value;
  if (!state) return null;
  // The Jev's switch is beside its figure (`JevSwitch`) when it has one: without its key there is no Jev block.
  const shown = (Object.keys(AUTOMATION_TITLES) as AutomationSwitch[]).filter(
    (which) => automationRow(which) === props.row && state[which] !== null && (which !== "jev" || jev.value === null),
  );
  if (shown.length === 0) return null;
  return (
    <div class="usage-switches">
      {shown.map((which) => (
        <Switch
          key={which}
          {...automationSwitch(which)}
          title={AUTOMATION_TITLES[which]}
          on={state[which]!}
          help={automationHelp(which, state[which]!)}
        />
      ))}
    </div>
  );
}

/** What a switch of the row below the models needs to turn. */
function automationSwitch(which: AutomationSwitch): { id: string; onToggle: () => void } {
  return { id: which, onToggle: () => toggleAutomation(which) };
}

export function UsageFooter() {
  if (!iaAvailable.value) return null;
  const lines = usageLines.value;
  const folded = footerFolded.value;
  const nowMs = usageClock.value;
  return (
    <section class={`usage-footer ${folded ? "folded" : ""}`} aria-label="Consumo de IA">
      <div class="usage-head">
        <button
          class="usage-fold"
          title={folded ? "Mostrar as janelas de cada conta" : "Uma linha por conta"}
          aria-expanded={!folded}
          onClick={toggleFooter}
        >
          <icon.Chevron open={!folded} />
          <span>Consumo de IA</span>
        </button>
        <span class="usage-spacer" />
        <button
          class="usage-icon"
          title="Entrar em outra conta"
          aria-label="Entrar em outra conta"
          aria-haspopup="menu"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => openSignInMenu(e.currentTarget as HTMLElement)}
        >
          <icon.Plus />
        </button>
        <button
          class={`usage-icon ${measuring.value ? "busy" : ""}`}
          title="Medir agora"
          aria-label="Medir agora"
          onClick={measureNow}
        >
          <icon.Refresh />
        </button>
      </div>
      {usageNotice.value && <Dismissable name="notice" text={usageNotice.value} onDismiss={dismissNotice} />}
      {accountWarning.value && (
        <Dismissable
          name="account-warning"
          text={accountWarning.value}
          label={`Troca de conta sem pedido: ${accountWarning.value}`}
          onDismiss={dismissAccountWarning}
        />
      )}
      {luaLine.value && (
        <Dismissable
          name="config"
          text={luaLine.value}
          label={`Problema no config.lua: ${luaLine.value}`}
          onDismiss={dismissLua}
        />
      )}
      <div class={`usage-lines ${folded ? "folded" : ""}`}>
        {lines.some((line) => line.account.engine === "claude") && <PaceButton />}
        {lines.map((line, i) =>
          folded ? (
            <Compact key={lineId(line)} line={line} index={i} count={lines.length} />
          ) : (
            <Block key={lineId(line)} line={line} index={i} count={lines.length} nowMs={nowMs} />
          ),
        )}
        {jev.value &&
          (folded ? <JevCompact line={jev.value} nowMs={nowMs} /> : <JevBlock line={jev.value} nowMs={nowMs} />)}
        <Switches row={1} />
        <Switches row={2} />
      </div>
    </section>
  );
}
