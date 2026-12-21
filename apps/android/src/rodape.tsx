// The computer's footer on the phone (docs/android.md, "Rodapé"), as the computer's apps show it under the list: the
// memory in use there (`keep restauro memoria`), the AI accounts' usage as last measured there (`keep ia uso --cache`;
// the phone never asks for a new measure), each account's switches (on, its Fable, its place in the order: `keep ia
// ordem`) and its bin (`keep ia contas excluir`, asked first), the skills' switches (`keep ia automacao`) and the Jev's
// credit as last measured (`keep ia jev --cache`).
// Read again while the list is on the screen, and after each switch: the memory every 5 s and the accounts every
// 10 s, as the Mac's footer moves (each with its age, "lida há 12 s", "medido há 3 min", so a late one shows: pedido
// de 10/12/2026); the rest, which changes slowly, every 30 s. A reading that fails keeps the last one, its age growing,
// and says why.

import { useEffect, useState } from "preact/hooks";
import {
  AUTOMATION_TITLES,
  SKILL_SWITCHES,
  STALE_AFTER_S,
  accountLeft,
  agoText,
  automationNamed,
  engineTitle,
  fableBeforeTotal,
  gigabytes,
  jevNote,
  level,
  memoryLevel,
  memoryOf,
  money,
  numberedName,
  percentText,
  readAutomation,
  readJev,
  untilText,
  usageLines,
  type Automation,
  type AutomationSwitch,
  type Engine,
  type JevLine,
  type Memory,
  type UsageLine,
} from "@keep/ui/usage";
import * as api from "./api";
import { abreSobreposta, fechaSobrepostaAgora } from "./voltar";

/** How often the footer is read again while the list shows it. */
export const RELEITURA_MS = 30_000;
/** And the memory, as often as the list (`keep restauro memoria` takes a few hundredths of a second there). */
export const MEMORIA_MS = 5_000;
/** And the accounts' usage as the computer last measured it: it measures each every 5 min, and `keep ia uso --cache`
 * costs it about a tenth of a second of work. */
export const USO_MS = 10_000;

/** "lida agora", "lida há 12 s": how old the memory shown is, by the phone's clock when it came. */
export const idadeDaMemoria = (lidaEm: number, agora: number) => `lida ${agoText(lidaEm, agora)}`;

/** "medido há 3 min": how old an account's figures are, by the computer's measure. */
export const idadeDaConta = (linha: UsageLine, agora: number) =>
  linha.measuredAt === null || linha.measuredAt === undefined ? null : `medido ${agoText(linha.measuredAt * 1000, agora)}`;

/** Why a reading of the computer failed, in a few words. */
const motivo = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The bar of one account's window, as the computer's footer words it. */
export function rotuloDaJanela(rotulo: string, pct: number, volta: number | null, agora: number): string {
  const ate = untilText(volta, agora);
  return `${rotulo} ${percentText(pct)}${ate ? `, reinicia em ${ate}` : ""}`;
}

/** What is said beside an account: switched off, its problem, at its limit. */
export function notaDaConta(linha: UsageLine): string | null {
  if (linha.desligada || linha.account.off) return "desligada";
  if (linha.problem) return linha.problem;
  if (linha.account.warning) return linha.account.warning;
  if (linha.reading?.limitReached || linha.noLimite) return "no limite";
  return null;
}

/** What `keep lua conferir --json` finds wrong with the computer's config.lua: nothing when there is none. */
export function problemasDoLua(r: Record<string, unknown>): string[] {
  return r.existe === true && Array.isArray(r.problemas) ? r.problemas.filter((p): p is string => typeof p === "string") : [];
}

/** An account (or its Fable) on or off, as the computer's footer asks it. */
export const pedeLigar = (chave: string, ligar: boolean, fable = false) =>
  ["ia", "ordem", ligar ? "ligar" : "desligar", chave, ...(fable ? ["--fable"] : []), "--json"];

/** An account one place up (`-1`) or down in the order. */
export const pedeMover = (chave: string, passo: -1 | 1) =>
  ["ia", "ordem", "mover", chave, passo < 0 ? "cima" : "baixo", "--por=setas", "--json"];

/** A skill (or the Jev) on or off. */
export const pedeAutomacao = (qual: AutomationSwitch, ligar: boolean) =>
  ["ia", "automacao", qual, ligar ? "ligar" : "desligar", "--json"];

/** The bar an account's switch stands beside with its details open, as on the Mac (`switchBar`, pedido de
 *  02/12/2026): the week of all its models ("7d"), else the first that is not Fable's; null without one, and the switch
 *  stays on the name's line. */
export function barraDaChave(janelas: readonly { label: string }[]): string | null {
  const barras = janelas.map((j) => j.label).filter((l) => l !== "Fable");
  return barras.includes("7d") ? "7d" : (barras[0] ?? null);
}

/** What stands in the switches' column at the end of a bar: the account's switch, a Claude account's Fable switch, or
 *  their place kept empty, so the bars stay one length; null when the account has no such column. */
export function naColunaDasChaves(rotulo: string, barra: string | null, motor: Engine, comFable: boolean) {
  const fable = motor === "claude" && comFable;
  if (barra === null && !fable) return null;
  if (rotulo === barra) return "conta";
  return fable && rotulo === "Fable" ? "fable" : "vazia";
}

/** Where an account's bin goes, as on the Mac (pedido de 04/12/2026): only with its details open, beside its address,
 *  or beside its name without one. */
export const ondeALixeira = (aberto: boolean, email: string | null | undefined) =>
  !aberto ? null : email ? "email" : "nome";

/** The question the core words before deleting an account (`keep ia contas excluir --seco`), the Mac's own. */
export interface PerguntaDeExclusao {
  chave: string;
  titulo: string;
  detalhe: string;
  acao: string;
  /** The last account of its service: the yes is also to that (`--ultima`). */
  ultima: boolean;
}

/** Deletes an account from the computer's Keep only after the person said yes to the core's question: its logins
 *  there and its place in the order go, and its tabs go to another account. What it did, in the core's sentence; null
 *  when the person said no. */
export async function excluiConta(
  chave: string,
  ia: (args: string[]) => Promise<Record<string, unknown>>,
  confirma: (p: PerguntaDeExclusao) => Promise<boolean>,
): Promise<string | null> {
  const recusa = (r: Record<string, unknown>, falta: string) =>
    new Error(String(r.detalhe || r.motivo || falta));
  const plano = await ia(["ia", "contas", "excluir", chave, "--seco", "--json"]);
  const q = plano.pergunta as Record<string, unknown> | undefined;
  if (plano.ok !== true || !q || typeof q.titulo !== "string" || typeof q.detalhe !== "string" || typeof q.acao !== "string") {
    throw recusa(plano, "o Keep de lá não disse o que a exclusão faria");
  }
  const p = {
    chave: typeof plano.conta === "string" ? plano.conta : chave,
    titulo: q.titulo,
    detalhe: q.detalhe,
    acao: q.acao,
    ultima: plano.ultima === true,
  };
  if (!(await confirma(p))) return null;
  const r = await ia(["ia", "contas", "excluir", p.chave, ...(p.ultima ? ["--ultima"] : []), "--json"]);
  if (r.ok !== true) throw recusa(r, "o Keep de lá recusou");
  return typeof r.feito === "string" && r.feito ? r.feito : "A conta saiu do Keep.";
}

/** Whether an account takes conversations: neither switched off by its switch nor by the core's judgement. */
export const ligada = (l: UsageLine) => !(l.desligada ?? l.account.off);

/** An account folded, as the computer's footer shows it: its place and its login's name ("1 · ana"), and its first
 *  two windows, Fable's before the week's ("0% · 63%"); a reading older than 15 min, or one a failure kept, is old:
 *  faded, with its age ("há 20 min"). */
export function contaDobrada(l: UsageLine, i: number, agora: number) {
  const janelas = fableBeforeTotal(l.reading?.windows ?? []).slice(0, 2);
  const medida = l.measuredAt ?? null;
  const velha = !!l.problem || medida === null || agora / 1000 - medida > STALE_AFTER_S;
  return {
    curto: `${i + 1} · ${l.account.email?.split("@")[0] ?? engineTitle(l.account.engine)}`,
    janelas,
    velha,
    idade: velha && medida !== null ? agoText(medida * 1000, agora) : null,
  };
}

/** An account's name, whole, with an old reading's age in a small line under it: beside the figures, the age took
 *  the name's room, and the phone showed "1 ·…" (pedido de 14/12/2026). */
export const NomeDaConta = ({ curto, idade }: { curto: string; idade: string | null }) => (
  <span class="nome">
    <span>{curto}</span>
    {idade && <span class="idade" aria-hidden="true">{idade}</span>}
  </span>
);

/** The Jev folded: what it spent in 30 days ("R$ 1,49"), as the computer's footer shows it. */
export const gastoDoJev = (jev: JevLine | null) =>
  !jev ? "sem chave" : jev.spent30d === null ? "—" : money(jev.spent30d, jev.cambio);

function Chave({ nome, rotulo, ligado, desabilitado, alterna }: {
  nome?: string;
  rotulo: string;
  ligado: boolean;
  desabilitado: boolean;
  alterna: () => void;
}) {
  return (
    <button class="chave" role="switch" aria-checked={ligado} aria-label={rotulo} disabled={desabilitado} onClick={alterna}>
      {nome && <span class="nome">{nome}</span>}
      <span class="trilho" aria-hidden="true" />
    </button>
  );
}

/** An account's bin, faint as the arrows; while it is deleted, or anything else is done, nothing to press. */
const Lixeira = ({ nome, desabilitado, exclui }: { nome: string; desabilitado: boolean; exclui: () => void }) => (
  <button class="lixeira" aria-label={`Excluir ${nome}`} disabled={desabilitado} onClick={exclui}>
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.4"
      stroke-linecap="round" stroke-linejoin="round">
      <path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4M6.8 6.5v4.5M9.2 6.5v4.5" />
    </svg>
  </button>
);

function Barra({ pct, rotulo, nivel = level(pct) }: { pct: number; rotulo: string; nivel?: string }) {
  return (
    <span class={`barra-de-uso ${nivel}`} role="meter" aria-valuemin={0} aria-valuemax={100}
      aria-valuenow={Math.round(pct)} aria-label={rotulo}>
      <span style={{ width: `${Math.min(100, Math.max(0, pct))}%` }} />
    </span>
  );
}

export function Rodape({ computador }: { computador: string }) {
  const [memoria, setMemoria] = useState<Memory | null>(null);
  const [memoriaEm, setMemoriaEm] = useState(0);
  const [linhas, setLinhas] = useState<UsageLine[] | null>(null);
  /** Why the last reading of the memory, or of the accounts, failed; the one before stays, with its age. */
  const [semMemoria, setSemMemoria] = useState<string | null>(null);
  const [semUso, setSemUso] = useState<string | null>(null);
  const [automacao, setAutomacao] = useState<Automation | null>(null);
  const [jev, setJev] = useState<JevLine | null>(null);
  const [lua, setLua] = useState<string[]>([]);
  const [agora, setAgora] = useState(Date.now());
  const [fazendo, setFazendo] = useState(false);
  /** The account being deleted, from the core's question to its answer, and that question while it waits on the person. */
  const [excluindo, setExcluindo] = useState<string | null>(null);
  const [pergunta, setPergunta] = useState<{ p: PerguntaDeExclusao; responde: (sim: boolean) => void } | null>(null);
  /** The person said yes: the computer is deleting it. */
  const [apagando, setApagando] = useState(false);
  const [feito, setFeito] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [vez, setVez] = useState(0);
  /** The arrow of "Consumo de IA": each account's details (its note, its bars, its Fable), folded as on the computer. */
  const [aberto, setAberto] = useState(false);
  /** And the arrow of "Skills", folded too (pedido de 16/12/2026). */
  const [comSkills, setComSkills] = useState(false);
  useEffect(() => {
    let vivo = true;
    let vezes = 0;
    const le = (n: number) => {
      if (document.hidden) return;
      setAgora(Date.now());
      void api.ia(computador, ["restauro", "memoria"]).then(
        (r) => {
          if (!vivo) return;
          setMemoria(memoryOf(r));
          setMemoriaEm(Date.now());
          setAgora(Date.now());
          setSemMemoria(null);
        },
        (e) => vivo && setSemMemoria(motivo(e)),
      );
      if (n % (USO_MS / MEMORIA_MS) !== 0) return;
      void api.ia(computador, ["ia", "uso", "--cache", "--json"]).then(
        (r) => {
          if (!vivo) return;
          setLinhas(usageLines(r));
          setSemUso(r.ok === true ? null : r.detalhe || r.motivo || "o Keep de lá não respondeu o uso");
        },
        (e) => vivo && setSemUso(motivo(e)),
      );
      if (n % (RELEITURA_MS / MEMORIA_MS) !== 0) return;
      void api.ia(computador, ["ia", "automacao", "--json"]).then((r) => vivo && setAutomacao(readAutomation(r)), () => {});
      void api.ia(computador, ["ia", "jev", "--cache", "--json"]).then((r) => vivo && setJev(readJev(r.jev)), () => {});
      void api.ia(computador, ["lua", "conferir", "--json"]).then((r) => vivo && setLua(problemasDoLua(r)), () => {});
    };
    const visivel = () => le(0);
    visivel();
    const relogio = setInterval(() => le(++vezes), MEMORIA_MS);
    document.addEventListener("visibilitychange", visivel);
    return () => {
      vivo = false;
      clearInterval(relogio);
      document.removeEventListener("visibilitychange", visivel);
    };
  }, [computador, vez]);

  const ocupado = fazendo || excluindo !== null;
  /** A switch turned there; what the computer refuses is said, and the footer is read again either way. */
  const faz = async (args: string[], falhou: string) => {
    if (ocupado) return;
    setFazendo(true);
    setErro(null);
    try {
      const r = await api.ia(computador, args);
      if (r.ok !== true) throw new Error(r.detalhe || r.motivo || "o Keep de lá recusou");
    } catch (e) {
      setErro(`${falhou}: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setFazendo(false);
      setVez((v) => v + 1);
    }
  };

  /** The bin: the core's question in a sheet over the screen (back is a no), and the deletion only after a yes. */
  const exclui = async (chave: string, nome: string) => {
    if (ocupado) return;
    setExcluindo(chave);
    setErro(null);
    setFeito(null);
    try {
      const dito = await excluiConta(chave, (args) => api.ia(computador, args), (p) =>
        new Promise<boolean>((ok) => {
          let respondida = false;
          const responde = (sim: boolean) => {
            if (respondida) return;
            respondida = true;
            setPergunta(null);
            setApagando(sim);
            ok(sim);
          };
          if (!abreSobreposta(() => responde(false))) return responde(false);
          setPergunta({ p, responde: (sim) => {
            responde(sim);
            void fechaSobrepostaAgora();
          } });
        }));
      if (dito) setFeito(dito);
    } catch (e) {
      setErro(`Não deu para excluir ${nome}: ${motivo(e)}`);
    } finally {
      setExcluindo(null);
      setApagando(false);
      setVez((v) => v + 1);
    }
  };

  const skills = automacao ? SKILL_SWITCHES.filter((k) => automacao[k] !== null) : [];
  const comJev = !!jev || (automacao !== null && automacao.jev !== null);
  if (!memoria && !linhas?.length && !skills.length && !lua.length) return null;
  return (
    <footer class="rodape" aria-label="Rodapé do computador">
      {lua.length > 0 && (
        <div class="erro" role="alert">
          <p>
            O config.lua do computador tem {lua.length === 1 ? "um problema" : `${lua.length} problemas`} (keep lua conferir):
          </p>
          <ul>
            {lua.slice(0, 5).map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        </div>
      )}
      {memoria && (
        <div class="memoria">
          <span class="nome">
            Memória RAM <span class="idade">{idadeDaMemoria(memoriaEm, agora)}</span>
          </span>
          <Barra pct={memoria.percent} nivel={memoryLevel(memoria)} rotulo={`Memória RAM ${percentText(memoria.percent)}`} />
          <span class="detalhe">
            {gigabytes(memoria.used)} / {gigabytes(memoria.total)}
          </span>
          {memoria.tight && <span class="detalhe aperto">{memoria.tight}</span>}
          {semMemoria && <span class="detalhe aperto">sem leitura nova: {semMemoria}</span>}
        </div>
      )}
      {((linhas && linhas.length > 0) || comJev) && (
        <section class="uso" aria-label="Consumo de IA">
          <button class="dobra" aria-expanded={aberto} onClick={() => setAberto((a) => !a)}>
            <span class="seta" aria-hidden="true">
              {aberto ? "▾" : "▸"}
            </span>
            Consumo de IA
          </button>
          {semUso && linhas && linhas.length > 0 && <p class="detalhe">Sem leitura nova: {semUso}</p>}
          <ul class="contas">
            {(linhas ?? []).map((l, i) => {
              const nome = numberedName(i + 1, l.account);
              const { curto, janelas, velha, idade } = contaDobrada(l, i, agora);
              const nota = notaDaConta(l);
              const detalhe = [nota, idadeDaConta(l, agora)].filter(Boolean).join(" · ");
              const chave = l.account.orderKey;
              const janelasAbertas = fableBeforeTotal(l.reading?.windows ?? []);
              // Open, the account's switch goes to its bar, in the switches' column (pedido de 02/12/2026).
              const barra = aberto ? barraDaChave(janelasAbertas) : null;
              const comFable = janelasAbertas.some((x) => x.label === "Fable");
              const lixeira = ondeALixeira(aberto, l.account.email);
              const daConta = (
                <Chave rotulo={`${nome} ligada`} ligado={ligada(l)} desabilitado={ocupado}
                  alterna={() => void faz(pedeLigar(chave, !ligada(l)), `Não deu para ${ligada(l) ? "desligar" : "ligar"} ${nome}`)} />
              );
              const aLixeira = <Lixeira nome={nome} desabilitado={ocupado} exclui={() => void exclui(chave, nome)} />;
              const seta = (passo: -1 | 1) => {
                const nenhuma = passo < 0 ? i === 0 : i === (linhas?.length ?? 0) - 1;
                const verbo = passo < 0 ? "Subir" : "Descer";
                return (
                  <button class={nenhuma ? "mover vazio" : "mover"} aria-label={`${verbo} ${nome}`} aria-hidden={nenhuma}
                    tabIndex={nenhuma ? -1 : 0} disabled={ocupado || nenhuma}
                    onClick={() => void faz(pedeMover(chave, passo), `Não deu para ${verbo.toLowerCase()} ${nome}`)}>
                    {passo < 0 ? "↑" : "↓"}
                  </button>
                );
              };
              return (
                <li key={`${l.account.engine}:${l.account.key}`} class={nota === "desligada" ? "conta desligada" : "conta"}>
                  <div class="linha-da-conta">
                    <NomeDaConta curto={curto} idade={idade} />
                    {lixeira === "nome" && aLixeira}
                    <span class="controles">
                    <span class={velha ? "numeros velha" : "numeros"}
                      aria-label={`${nome} ${janelas.map((j) => percentText(j.percent)).join(" · ")}${idade ? `, medido ${idade}` : ""}`}>
                      {janelas.length === 0
                        ? "—"
                        : janelas.map((j, k) => (
                            <span key={j.label}>
                              {k > 0 && " · "}
                              <span class={`pct ${level(j.percent)}`}>{percentText(j.percent)}</span>
                            </span>
                          ))}
                    </span>
                    {barra === null ? daConta : <span class="chave-vazia" aria-hidden="true" />}
                    {seta(-1)}
                    {seta(1)}
                    </span>
                  </div>
                  {aberto && (
                    <div class="detalhes-da-conta">
                      {l.account.email && (
                        <span class="email-da-conta">
                          <span class="detalhe">{l.account.email}</span>
                          {lixeira === "email" && aLixeira}
                        </span>
                      )}
                      {detalhe && <span class="detalhe">{detalhe}</span>}
                      {(l.problem || l.account.warning) && (
                        // The computer reads the account's login again in its own session, at once (`--reler`), and
                        // the warning goes by itself when the reading works.
                        <button class="tentar" disabled={ocupado}
                          onClick={() => void faz(["ia", "uso", "--cache", "--reler", "--json"], `Não deu para pedir ao computador que leia ${nome} de novo`)}>
                          Tentar de novo
                        </button>
                      )}
                      {janelasAbertas.map((j) => {
                        const coluna = naColunaDasChaves(j.label, barra, l.account.engine, comFable);
                        return (
                        <span key={j.label} class="janela">
                          <span class="rotulo">{j.label}</span>
                          <Barra pct={j.percent} rotulo={`${nome} ${rotuloDaJanela(j.label, j.percent, j.resetsAt, agora)}`} />
                          <span class={`pct ${level(j.percent)}`}>{percentText(j.percent)}</span>
                          {/* How long until it starts over, beside the figure as on the Mac's footer (pedido de 13/12/2026). */}
                          <span class="volta" aria-hidden="true">{untilText(j.resetsAt, agora) ?? ""}</span>
                          {/* The account's switch beside its bar, and a Claude account's Fable switch beside its Fable row, as
                              on the Mac (pedidos de 02/12 e 14/12/2026); the other rows keep their place, so the bars stay
                              one length. */}
                          {coluna === "conta" && daConta}
                          {coluna === "fable" && (
                            <Chave rotulo={`Fable da conta ${nome}`} ligado={!l.account.fableOff} desabilitado={ocupado}
                              alterna={() => void faz(pedeLigar(chave, !!l.account.fableOff, true), `Não deu para mudar o Fable de ${nome}`)} />
                          )}
                          {coluna === "vazia" && <span class="chave-vazia" aria-hidden="true" />}
                        </span>
                        );
                      })}
                    </div>
                  )}
                </li>
              );
            })}
            {comJev && (
              <li class={automacao?.jev === false ? "conta desligada" : "conta"}>
                <div class="linha-da-conta">
                  <span class="nome"><span>Jev · OpenRouter</span></span>
                  <span class="controles">
                  <span class="numeros">{gastoDoJev(jev)}</span>
                  {automacao && automacao.jev !== null && (
                    <Chave rotulo="Jev OpenRouter" ligado={automacao.jev} desabilitado={ocupado}
                      alterna={() => void faz(pedeAutomacao("jev", !automacao.jev), `Não deu para ${automacao.jev ? "desligar" : "ligar"} ${automationNamed("jev")}`)} />
                  )}
                  <span class="mover vazio" aria-hidden="true" />
                  <span class="mover vazio" aria-hidden="true" />
                  </span>
                </div>
                {aberto && jev?.credit && (
                  <div class="detalhes-da-conta">
                    <span class="detalhe">
                      Saldo {money(accountLeft(jev.credit), jev.cambio)}
                      {jevNote(jev, agora) ? ` · ${jevNote(jev, agora)}` : ""}
                    </span>
                  </div>
                )}
              </li>
            )}
          </ul>
        </section>
      )}
      {skills.length > 0 && automacao && (
        <section class="skills" aria-label="Skills">
          <button class="dobra" aria-expanded={comSkills} onClick={() => setComSkills((a) => !a)}>
            <span class="seta" aria-hidden="true">
              {comSkills ? "▾" : "▸"}
            </span>
            Skills
          </button>
          {comSkills && (
            <div class="grade-de-chaves">
              {skills.map((k) => (
                <Chave key={k} nome={AUTOMATION_TITLES[k]} rotulo={AUTOMATION_TITLES[k]} ligado={automacao[k] === true}
                  desabilitado={ocupado}
                  alterna={() => void faz(pedeAutomacao(k, !automacao[k]), `Não deu para ${automacao[k] ? "desligar" : "ligar"} ${automationNamed(k)}`)} />
              ))}
            </div>
          )}
        </section>
      )}
      {(apagando || feito) && (
        <p class="detalhe" role="status">
          {apagando ? "Excluindo a conta…" : feito}
        </p>
      )}
      {erro && (
        <p class="erro" role="alert">
          {erro}
        </p>
      )}
      {pergunta && (
        <>
          <div class="folha-fundo" aria-hidden="true" onClick={() => pergunta.responde(false)} />
          <section class="folha exclusao" role="alertdialog" aria-modal="true" aria-labelledby="exclusao-titulo"
            aria-describedby="exclusao-texto">
            <h2 id="exclusao-titulo">{pergunta.p.titulo}</h2>
            <p id="exclusao-texto" class="detalhe">{pergunta.p.detalhe}</p>
            <button onClick={() => pergunta.responde(false)}>Cancelar</button>
            <button class="perigo" onClick={() => pergunta.responde(true)}>{pergunta.p.acao}</button>
          </section>
        </>
      )}
    </footer>
  );
}
