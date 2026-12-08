// The computer's footer on the phone (docs/android.md, "Rodapé"), as the computer's apps show it under the list: the
// memory in use there (`keep restauro memoria`), the AI accounts' usage as last measured there (`keep ia uso --cache`;
// the phone never asks for a new measure), each account's switches (on, its Fable, its place in the order: `keep ia
// ordem`), the skills' switches (`keep ia automacao`) and the Jev's credit as last measured (`keep ia jev --cache`).
// Read again while the list is on the screen, and after each switch: the memory every few seconds, as the Mac's bar
// moves; the rest, which changes slowly, every 30 s.

import { useEffect, useState } from "preact/hooks";
import {
  AUTOMATION_TITLES,
  accountLeft,
  automationNamed,
  gigabytes,
  jevNote,
  level,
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
  type JevLine,
  type Memory,
  type UsageLine,
} from "@keep/ui/usage";
import * as api from "./api";

/** How often the footer is read again while the list shows it. */
export const RELEITURA_MS = 30_000;
/** And the memory, as often as the list (`keep restauro memoria` takes a few hundredths of a second there). */
export const MEMORIA_MS = 5_000;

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
  if (linha.reading?.limitReached) return "no limite";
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

/** Whether an account takes conversations: neither switched off by its switch nor by the core's judgement. */
export const ligada = (l: UsageLine) => !(l.desligada ?? l.account.off);

function Chave({ nome, rotulo, ligado, desabilitado, alterna }: {
  nome: string;
  rotulo: string;
  ligado: boolean;
  desabilitado: boolean;
  alterna: () => void;
}) {
  return (
    <button class="chave" role="switch" aria-checked={ligado} aria-label={rotulo} disabled={desabilitado} onClick={alterna}>
      <span class="nome">{nome}</span>
      <span class="trilho" aria-hidden="true" />
    </button>
  );
}

function Barra({ pct, rotulo }: { pct: number; rotulo: string }) {
  return (
    <span class={`barra-de-uso ${level(pct)}`} role="meter" aria-valuemin={0} aria-valuemax={100}
      aria-valuenow={Math.round(pct)} aria-label={rotulo}>
      <span style={{ width: `${Math.min(100, Math.max(0, pct))}%` }} />
    </span>
  );
}

export function Rodape({ computador }: { computador: string }) {
  const [memoria, setMemoria] = useState<Memory | null>(null);
  const [linhas, setLinhas] = useState<UsageLine[] | null>(null);
  const [automacao, setAutomacao] = useState<Automation | null>(null);
  const [jev, setJev] = useState<JevLine | null>(null);
  const [lua, setLua] = useState<string[]>([]);
  const [agora, setAgora] = useState(Date.now());
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [vez, setVez] = useState(0);
  useEffect(() => {
    let vivo = true;
    let vezes = 0;
    const le = (tudo: boolean) => {
      if (document.hidden) return;
      void api.ia(computador, ["restauro", "memoria"]).then((r) => vivo && setMemoria(memoryOf(r)), () => vivo && setMemoria(null));
      if (!tudo) return;
      setAgora(Date.now());
      void api.ia(computador, ["ia", "uso", "--cache", "--json"]).then((r) => vivo && setLinhas(usageLines(r)), () => vivo && setLinhas(null));
      void api.ia(computador, ["ia", "automacao", "--json"]).then((r) => vivo && setAutomacao(readAutomation(r)), () => {});
      void api.ia(computador, ["ia", "jev", "--cache", "--json"]).then((r) => vivo && setJev(readJev(r.jev)), () => {});
      void api.ia(computador, ["lua", "conferir", "--json"]).then((r) => vivo && setLua(problemasDoLua(r)), () => {});
    };
    const visivel = () => le(true);
    visivel();
    const relogio = setInterval(() => le(++vezes % (RELEITURA_MS / MEMORIA_MS) === 0), MEMORIA_MS);
    document.addEventListener("visibilitychange", visivel);
    return () => {
      vivo = false;
      clearInterval(relogio);
      document.removeEventListener("visibilitychange", visivel);
    };
  }, [computador, vez]);

  /** A switch turned there; what the computer refuses is said, and the footer is read again either way. */
  const faz = async (args: string[], falhou: string) => {
    if (fazendo) return;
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

  const skills = automacao
    ? (Object.keys(AUTOMATION_TITLES) as AutomationSwitch[]).filter((k) => automacao[k] !== null)
    : [];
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
          <span class="nome">Memória RAM</span>
          <Barra pct={memoria.percent} rotulo={`Memória RAM ${percentText(memoria.percent)}`} />
          <span class="detalhe">
            {gigabytes(memoria.used)} / {gigabytes(memoria.total)}
          </span>
          {memoria.tight && <span class="detalhe aperto">{memoria.tight}</span>}
        </div>
      )}
      {linhas && linhas.length > 0 && (
        <ul class="contas" aria-label="Consumo de IA">
          {linhas.map((l, i) => {
            const nome = numberedName(i + 1, l.account);
            const nota = notaDaConta(l);
            const chave = l.account.orderKey;
            return (
              <li key={`${l.account.engine}:${l.account.key}`} class={nota === "desligada" ? "conta desligada" : "conta"}>
                <span class="nome">
                  {nome}
                  {l.account.plan ? ` · ${l.account.plan}` : ""}
                </span>
                {nota && <span class="detalhe">{nota}</span>}
                <span class="acoes-da-conta">
                  <Chave nome="Ligada" rotulo={`${nome} ligada`} ligado={ligada(l)} desabilitado={fazendo}
                    alterna={() => void faz(pedeLigar(chave, !ligada(l)), `Não deu para ${ligada(l) ? "desligar" : "ligar"} ${nome}`)} />
                  {l.account.engine === "claude" && (
                    <Chave nome="Fable" rotulo={`Fable da conta ${nome}`} ligado={!l.account.fableOff} desabilitado={fazendo}
                      alterna={() => void faz(pedeLigar(chave, !!l.account.fableOff, true), `Não deu para mudar o Fable de ${nome}`)} />
                  )}
                  <button class="mover" aria-label={`Subir ${nome}`} disabled={fazendo || i === 0}
                    onClick={() => void faz(pedeMover(chave, -1), `Não deu para subir ${nome}`)}>
                    ↑
                  </button>
                  <button class="mover" aria-label={`Descer ${nome}`} disabled={fazendo || i === linhas.length - 1}
                    onClick={() => void faz(pedeMover(chave, 1), `Não deu para descer ${nome}`)}>
                    ↓
                  </button>
                </span>
                {(l.reading?.windows ?? []).map((j) => (
                  <span key={j.label} class="janela">
                    <span class="rotulo">{j.label}</span>
                    <Barra pct={j.percent} rotulo={`${nome} ${rotuloDaJanela(j.label, j.percent, j.resetsAt, agora)}`} />
                    <span class={`pct ${level(j.percent)}`}>{percentText(j.percent)}</span>
                  </span>
                ))}
              </li>
            );
          })}
        </ul>
      )}
      {jev?.credit && (
        <p class="detalhe jev">
          Jev: saldo {money(accountLeft(jev.credit), jev.cambio)}
          {jevNote(jev, agora) ? ` · ${jevNote(jev, agora)}` : ""}
        </p>
      )}
      {skills.length > 0 && automacao && (
        <div class="skills" role="group" aria-label="Skills">
          {skills.map((k) => (
            <Chave key={k} nome={AUTOMATION_TITLES[k]} rotulo={AUTOMATION_TITLES[k]} ligado={automacao[k] === true}
              desabilitado={fazendo}
              alterna={() => void faz(pedeAutomacao(k, !automacao[k]), `Não deu para ${automacao[k] ? "desligar" : "ligar"} ${automationNamed(k)}`)} />
          ))}
        </div>
      )}
      {erro && (
        <p class="erro" role="alert">
          {erro}
        </p>
      )}
    </footer>
  );
}
