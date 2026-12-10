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
  OPENROUTER_CREDITS_URL,
  SKILL_SWITCHES,
  STALE_AFTER_S,
  accountHelp,
  barHelp,
  accountLeft,
  nearStop,
  money,
  engineTitle,
  isUsedBy,
  jevHelp,
  jevSpendingText,
  jevSpendingFraction,
  jevNote,
  level,
  lineId,
  noteText,
  numberedName,
  orderKeyOf,
  percentText,
  untilText,
  type AutomationSwitch,
  type Engine,
  type JevLine,
  type UsageLine,
  type UsageWindow,
} from "../ia";
import {
  automation,
  editMinutesPerPercent,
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
  skillsExpanded,
  toggleAutomation,
  toggleFooter,
  toggleSkills,
  usageClock,
  minutesPerPercent,
  usageLines,
  usageNotice,
  accountWarning,
  dismissAccountWarning,
  dismissNotice,
} from "../iaStore";
import { openUrl } from "../api";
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
function RemoveButton({ account, label, help }: { account: string; label: string; help: string }) {
  const busy = removing.value.has(account);
  return (
    <button
      class="usage-arrow usage-remove"
      title={help}
      aria-label={label}
      data-remove={account}
      disabled={busy}
      onClick={() => void removeAccount(account)}
    >
      <icon.Trash />
    </button>
  );
}

/** The account's switch, as the Jev's: off, no conversation uses it, and its use is still measured. */
function AccountSwitch(props: { line: UsageLine; index: number; shown: boolean }) {
  const { line, index, shown } = props;
  const on = accountOn(line);
  // A Claude account's is for the models other than Fable, which has its own beside its bar.
  const help = on
    ? `Ligada: as conversas${outsideFable(line)} a usam. Desligar mantém a conta e a medição, e nenhuma conversa${outsideFable(line)} a usa`
    : `Desligada: nenhuma conversa${outsideFable(line)} a usa; o consumo segue medido. Ligar a devolve à fila`;
  return (
    <AccountToggle
      label={`Conta ${numberedName(index + 1, line.account)}`}
      on={on}
      shown={shown}
      help={help}
      onToggle={() => void setAccountOff(line, on)}
    />
  );
}

function AccountToggle(props: { id?: string; label: string; on: boolean; shown?: boolean; help: string; onToggle: () => void }) {
  const { id, label, on, shown = true, help, onToggle } = props;
  return (
    <button
      id={id}
      class={`usage-switch usage-account-switch ${on ? "on" : ""} ${shown ? "" : "hidden"}`}
      role="switch"
      aria-checked={on}
      aria-label={label}
      aria-hidden={!shown}
      tabIndex={shown ? 0 : -1}
      title={help}
      onClick={() => shown && onToggle()}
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

export function PaceButton(props: { line?: UsageLine; index?: number }) {
  const global = minutesPerPercent.value;
  if (global === null) return null;
  const { line, index = 0 } = props;
  const own = line?.account.minutesPerPercent;
  const value = own ?? global;
  const title = line ? `Tempo de 1% da ${numberedName(index + 1, line.account)}` : "Tempo de 1% do Claude";
  const key = line && orderKeyOf(line.account);
  return (
    <button
      class="usage-pace"
      title={`Ajustar ${title.toLowerCase()}`}
      onClick={() => void editMinutesPerPercent(value, key, title)}
    >
      {line ? "Tempo de 1%" : title} · {value.toLocaleString("pt-BR")} min{line && own == null ? " (global)" : ""}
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
          {!line.account.email && <RemoveButton account={orderKeyOf(line.account)} label={`Excluir ${numbered}`} help="Excluir esta conta do Keep" />}
        </span>
        <Arrows line={line} index={index} count={count} switchHere={accountBar === null} />
      </div>
      {/* Which login this is, written out: the place says which one the order means, the address which one the service does. */}
      {line.account.email && (
        <div class="usage-email-row">
          <span class="usage-email" title={help}>
            {line.account.email}
          </span>
          <RemoveButton account={orderKeyOf(line.account)} label={`Excluir ${numbered}`} help="Excluir esta conta do Keep" />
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
      {note && <div class={`usage-note ${line.reading?.limitReached || line.noLimite ? "critical" : ""}`}>{note}</div>}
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

const JEV_NO_KEY = "Sem chave. No menu + do Consumo de IA, escolha Conectar o Jev ao OpenRouter…";

/** The Jev's switch stands in the accounts' column, leaving the arrows' places empty. */
function JevSwitch({ on }: { on: boolean | null }) {
  if (on === null) return null;
  return (
    <span class="usage-arrows">
      <AccountToggle
        id="usage-switch-jev"
        label="Jev OpenRouter"
        on={on}
        help={automationHelp("jev", on)}
        onToggle={() => toggleAutomation("jev")}
      />
      <span class="usage-arrow hidden" aria-hidden="true" />
      <span class="usage-arrow hidden" aria-hidden="true" />
    </span>
  );
}

function JevBlock(props: { line: JevLine | null; nowMs: number; on: boolean | null }) {
  const { line, nowMs, on } = props;
  const credit = line?.credit;
  const spend = line && jevSpendingText(line);
  const fraction = line && jevSpendingFraction(line);
  const balance = line?.credit ? money(accountLeft(line.credit), line.cambio) : null;
  const stale = line && (line.problem !== null || line.measuredAt === null || nowMs / 1000 - line.measuredAt > STALE_AFTER_S);
  const note = line && jevNote(line, nowMs);
  return (
    <div class="usage-block" data-account="jev">
      <div class="usage-title-row">
        <span class="usage-title" title={line ? jevHelp(line, nowMs) : JEV_NO_KEY}>
          <span class="usage-engine" aria-hidden="true">⇄</span>
          <span class={`usage-name${on === false ? " faint" : ""}`}>Jev</span>
          {!line && <span class="usage-no-key">sem chave</span>}
        </span>
        {!line && <JevSwitch on={on} />}
      </div>
      {line && (
        <div class="usage-email-row">
          <span class="usage-email" title={jevHelp(line, nowMs)}>OpenRouter</span>
          <RemoveButton account="openrouter" label="Apagar a chave do OpenRouter" help="Desconectar o Jev deste computador" />
        </div>
      )}
      {line && (
        <div class={`usage-bars usage-jev-values ${stale ? "stale" : ""}`}>
          <div class="usage-jev-spending">
            <div class="usage-jev-period" id="usage-jev-spending"
              role="group" aria-label={spend ?? "Gasto em 30 dias: indisponível"}
              title="Gasto em 30 dias do Keep desta máquina. A barra compara o valor ao teto da chave ou ao crédito comprado.">
              <span class="usage-jev-period-label">Gasto em 30 dias</span>
              <span class={fraction === null ? "usage-spacer" : "usage-track"} aria-hidden="true">
                {fraction !== null && fraction > 0 && (
                  <span class={`usage-fill ${level(fraction * 100)}`} style={{ width: `${fraction * 100}%` }} />
                )}
              </span>
              <span class="usage-dollars">{line.spent30d === null ? "—" : money(line.spent30d, line.cambio)}</span>
            </div>
            <JevSwitch on={on} />
          </div>
          <div class="usage-jev-balance">
            <div class="usage-jev-period">
              <span aria-hidden="true">Saldo</span>
              <span class={`usage-dollars ${level(credit ? nearStop(credit) : 0)}`} id="usage-jev-balance"
                aria-label={balance ? `Jev saldo: restam ${balance}` : "Jev saldo: indisponível"}>
                {balance ?? "—"}
              </span>
            </div>
            <button type="button" id="usage-jev-credit" class="usage-credit" title="Abre a página de créditos do OpenRouter"
              onClick={() => void openUrl(OPENROUTER_CREDITS_URL)}>
              Pôr Crédito
            </button>
          </div>
        </div>
      )}
      {note && <div class="usage-note">{note}</div>}
    </div>
  );
}

function JevCompact({ line, on }: { line: JevLine | null; on: boolean | null }) {
  const spending = line && (jevSpendingText(line) ?? "Gasto em 30 dias: indisponível");
  return (
    <div class="usage-compact" data-account="jev">
      <span class="usage-compact-name" title={line ? undefined : JEV_NO_KEY}>
        <span class="usage-engine" aria-hidden="true">⇄</span>
        <span class={`usage-name${on === false ? " faint" : ""}`}>Jev · OpenRouter</span>
        {!line && <span class="usage-no-key">sem chave</span>}
      </span>
      {line && (
        <span class="usage-compact-figures" id="usage-jev-compact-spending" role="group"
          aria-label={spending ?? undefined} title={spending ?? undefined}>
          {line.spent30d === null ? "—" : money(line.spent30d, line.cambio)}
        </span>
      )}
      <JevSwitch on={on} />
    </div>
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
      return on
        ? "Jev ligado: escolhe modelo, esforço e Ponytail a cada mensagem do Claude e do Codex, e responde as perguntas de decisão"
        : "Jev desligado: as mensagens e as perguntas seguem sem ele, e o consumo segue medido";
    case "ponytail":
      return on
        ? "Ponytail ligado no Claude e no Codex: entra quando o Jev decide ou quando a própria IA o chama"
        : "Ponytail desligado: nem o Jev nem as IAs o usam";
    case "pr-agent":
      return on
        ? "PR Agent ligado no Claude e no Codex: revisa o PR antes do merge, pela assinatura do Claude"
        : "PR Agent desligado: as IAs não revisam com ele";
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
    case "fechar-abas":
      return on
        ? "Fechar abas ligado: a aba que terminou e ficou parada 3 min fecha sozinha quando o Jev confirma que nada ficou pendente; Ctrl+Shift+Alt+T a traz de volta no primeiro minuto"
        : "Fechar abas desligado: a aba que terminou fica aberta, e a aba geral recebe o aviso para conferir";
  }
}

function Skills() {
  const expanded = skillsExpanded.value;
  const state = expanded ? automation.value : null;
  return (
    <div class="usage-skills">
      <div class="usage-head">
        <button class="usage-fold" type="button" aria-expanded={expanded} aria-controls="usage-skills-list" onClick={toggleSkills}>
          <icon.Chevron open={expanded} />
          <span>Skills</span>
        </button>
      </div>
      <div class="usage-switches" id="usage-skills-list">
        {state && SKILL_SWITCHES.map((which) => {
          const on = state[which];
          return on === null ? null : (
            <Switch
              key={which}
              id={which}
              onToggle={() => toggleAutomation(which)}
              title={AUTOMATION_TITLES[which]}
              on={on}
              help={automationHelp(which, on)}
            />
          );
        })}
      </div>
    </div>
  );
}

export function UsageFooter() {
  if (!iaAvailable.value) return null;
  const lines = usageLines.value;
  const folded = footerFolded.value;
  const nowMs = usageClock.value;
  const jevProps = { line: jev.value, nowMs, on: automation.value?.jev ?? null };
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
        {(jevProps.line || jevProps.on !== null) &&
          (folded ? <JevCompact line={jevProps.line} on={jevProps.on} /> : <JevBlock {...jevProps} />)}
      </div>
      <Skills />
    </section>
  );
}
