// The computer's footer on the phone (docs/android.md, "Rodapé"), as the computer's apps show it under the list: the
// memory in use there (`keep restauro memoria`) and the AI accounts' usage as last measured there (`keep ia uso
// --cache`; the phone never asks for a new measure). Read again while the list is on the screen.

import { useEffect, useState } from "preact/hooks";
import {
  gigabytes,
  level,
  memoryOf,
  numberedName,
  percentText,
  untilText,
  usageLines,
  type Memory,
  type UsageLine,
} from "@keep/ui/usage";
import * as api from "./api";

/** How often the footer is read again while the list shows it. */
export const RELEITURA_MS = 30_000;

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
  const [agora, setAgora] = useState(Date.now());
  useEffect(() => {
    let vivo = true;
    const le = () => {
      if (document.hidden) return;
      setAgora(Date.now());
      void api.ia(computador, ["restauro", "memoria"]).then((r) => vivo && setMemoria(memoryOf(r)), () => vivo && setMemoria(null));
      void api.ia(computador, ["ia", "uso", "--cache", "--json"]).then((r) => vivo && setLinhas(usageLines(r)), () => vivo && setLinhas(null));
    };
    le();
    const relogio = setInterval(le, RELEITURA_MS);
    document.addEventListener("visibilitychange", le);
    return () => {
      vivo = false;
      clearInterval(relogio);
      document.removeEventListener("visibilitychange", le);
    };
  }, [computador]);

  if (!memoria && !linhas?.length) return null;
  return (
    <footer class="rodape" aria-label="Rodapé do computador">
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
            return (
              <li key={`${l.account.engine}:${l.account.key}`} class={nota === "desligada" ? "conta desligada" : "conta"}>
                <span class="nome">
                  {nome}
                  {l.account.plan ? ` · ${l.account.plan}` : ""}
                </span>
                {nota && <span class="detalhe">{nota}</span>}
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
    </footer>
  );
}
