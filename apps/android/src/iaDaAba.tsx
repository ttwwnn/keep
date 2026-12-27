// A tab's AI in its sheet (docs/android.md, "IA da aba"): the account its conversation runs on (`keep ia abas`), a move
// to another account or to the order's (`keep ia trocar`, asked first, and asked again before interrupting a tab at
// work), and the conversation put to sleep or woken (`keep restauro adormecer|acordar`), under the computer's rules.

import { useEffect, useState } from "preact/hooks";
import {
  FOLLOW_ORDER,
  numberOf,
  numberedName,
  readSwitch,
  usageLines,
  type UsageLine,
} from "@keep/ui/usage";
import type { CoreAnswer } from "@keep/ui/core";
import * as api from "./api";
import { ligada } from "./rodape";

/** The account a tab runs on, as `keep ia abas` says: the one asked for (`conta`) and the one in use (`atual`). */
export interface ContaDaAba {
  conta: string | null;
  atual: string | null;
}

export function contaDaAba(r: CoreAnswer, workspace: string, aba: number): ContaDaAba | null {
  if (r.ok !== true || !Array.isArray(r.ia)) return null;
  const e = (r.ia as Record<string, unknown>[]).find((x) => x?.workspace === workspace && x?.aba === aba);
  if (!e) return null;
  const s = (v: unknown) => (typeof v === "string" && v ? v : null);
  return { conta: s(e.conta), atual: s(e.atual) };
}

/** Whether `keep restauro adormecidas` has the tab asleep. */
export function adormecida(r: Record<string, unknown>, workspace: string, aba: number): boolean {
  return Array.isArray(r.abas) && (r.abas as Record<string, unknown>[]).some((x) => x?.workspace === workspace && x?.aba === aba);
}

/** The tab moved to `para` (an account's key, or the order's), as the computer's tab menu asks it. */
export const pedeTroca = (workspace: string, aba: number, para: string, interromper: boolean) =>
  ["ia", "trocar", `--ws=${workspace}`, `--aba=${aba}`, `--para=${para}`, ...(interromper ? ["--interromper"] : []), "--por=menu"];

/** What the tab is called on: "IA·2 · Claude", or the order's. */
export function nomeDaConta(chave: string | null, linhas: readonly UsageLine[]): string {
  if (!chave) return "nenhuma";
  if (chave === FOLLOW_ORDER) return "a ordem de prioridade";
  const n = numberOf(chave, linhas);
  return n === null ? chave : numberedName(n, linhas[n - 1].account);
}

type Pergunta = { para: string; nome: string; interromper: boolean };

export function IaDaAba({ computador, workspace, aba }: { computador: string; workspace: string; aba: number }) {
  const [conta, setConta] = useState<ContaDaAba | null>(null);
  const [linhas, setLinhas] = useState<UsageLine[]>([]);
  const [dorme, setDorme] = useState(false);
  const [pergunta, setPergunta] = useState<Pergunta | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [fazendo, setFazendo] = useState(false);
  const [vez, setVez] = useState(0);
  useEffect(() => {
    let vivo = true;
    void Promise.all([
      api.ia(computador, ["ia", "abas", "--json"]),
      api.ia(computador, ["ia", "uso", "--cache", "--json"]).catch(() => null),
      api.ia(computador, ["restauro", "adormecidas"]).catch(() => null),
    ]).then(
      ([abas, uso, adormecidas]) => {
        if (!vivo) return;
        setConta(contaDaAba(abas, workspace, aba));
        setLinhas(uso ? usageLines(uso) : []);
        setDorme(adormecidas ? adormecida(adormecidas, workspace, aba) : false);
      },
      () => {},
    );
    return () => {
      vivo = false;
    };
  }, [computador, workspace, aba, vez]);

  const pede = async (args: string[], depois: (r: CoreAnswer) => void) => {
    setFazendo(true);
    setErro(null);
    setAviso(null);
    try {
      depois(await api.ia(computador, args));
    } catch (e) {
      setErro(e instanceof Error ? e.message : String(e));
    } finally {
      setFazendo(false);
      setVez((v) => v + 1);
    }
  };
  const troca = (p: Pergunta) =>
    void pede(pedeTroca(workspace, aba, p.para, p.interromper), (r) => {
      const fim = readSwitch(r, "", p.interromper);
      setPergunta(fim.kind === "busy" ? { ...p, interromper: true } : null);
      if (fim.kind === "done") setAviso(fim.text || `A aba foi para ${p.nome}.`);
      else if (fim.kind === "login") setAviso(fim.detail);
      else if (fim.kind === "failed") setErro(fim.detail);
    });

  if (!conta && !dorme) return null;
  const emUso = conta ? (conta.atual ?? conta.conta) : null;
  const destinos = [
    ...(conta?.conta !== FOLLOW_ORDER ? [{ para: FOLLOW_ORDER, nome: "a ordem de prioridade" }] : []),
    ...linhas
      .map((l, i) => ({ l, para: l.account.orderKey, nome: numberedName(i + 1, l.account) }))
      // No conversation moves to the Gemini: it opens in a tab of its own.
      .filter(({ l, para }) => l.account.engine !== "gemini" && ligada(l) && para !== emUso && para !== conta?.conta)
      .map(({ para, nome }) => ({ para, nome })),
  ];
  return (
    <section class="ia-da-aba" aria-label="IA da aba">
      <h3>IA da aba</h3>
      {conta && (
        <p class="detalhe">
          Roda em {nomeDaConta(emUso, linhas)}
          {conta.conta === FOLLOW_ORDER ? ", seguindo a ordem de prioridade" : ""}.
        </p>
      )}
      {dorme && <p class="detalhe">A conversa está hibernada.</p>}
      {aviso && (
        <p class="detalhe" role="status">
          {aviso}
        </p>
      )}
      {erro && (
        <p class="erro" role="alert">
          {erro}
        </p>
      )}
      {pergunta ? (
        <span class="botoes">
          <span class="nome">
            {pergunta.interromper
              ? `A aba está trabalhando. Interromper e trocar para ${pergunta.nome}?`
              : `Trocar a conversa desta aba para ${pergunta.nome}?`}
          </span>
          <button class="perigo" disabled={fazendo} onClick={() => troca(pergunta)}>
            Sim
          </button>
          <button disabled={fazendo} onClick={() => setPergunta(null)}>
            Não
          </button>
        </span>
      ) : (
        <ul class="acoes-da-folha">
          {conta &&
            !dorme &&
            destinos.map((d) => (
              <li key={d.para}>
                <button disabled={fazendo} onClick={() => setPergunta({ ...d, interromper: false })}>
                  Trocar para {d.nome}
                </button>
              </li>
            ))}
          <li>
            {dorme ? (
              <button disabled={fazendo}
                onClick={() => void pede(["restauro", "acordar", "--workspace", workspace, "--aba", String(aba)], (r) =>
                  setAviso(Number(r.acordadas) > 0 ? "A conversa acordou." : "O Keep de lá não acordou a conversa."))}>
                Acordar a conversa
              </button>
            ) : (
              <button disabled={fazendo}
                onClick={() => void pede(["restauro", "adormecer", "--agora", workspace, "--aba", String(aba)], (r) => {
                  const dita = Array.isArray(r.abas) ? (r.abas as { situacao?: unknown }[])[0]?.situacao : null;
                  setAviso(Number(r.adormecidas) > 0 ? "A conversa hibernou." : typeof dita === "string" ? dita : "O Keep de lá não hibernou a conversa.");
                })}>
                Hibernar a conversa
              </button>
            )}
          </li>
        </ul>
      )}
    </section>
  );
}
