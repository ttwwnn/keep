// Where a tab stands, as the list shows it: the dot's colour (DESIGN.md) and the line under its name. What the tab
// said about itself (`keep estado`) comes first, then its AI's turn, then whether a command runs in it: as the
// computer's app colours its sidebar (apps/windows/src/store.ts, tabActivity).

import type { Aba } from "./api";

/** Where a tab's turn stands: at work, waiting on the person, over, or over with work it left running (shells,
 *  monitors, agents) that will bring it back, which the Mac's sidebar paints blue. */
export type Atividade = "trabalhando" | "esperando" | "acabou" | "segundo plano";

export function atividade(a: Aba): Atividade | undefined {
  switch (a.nivel) {
    case "trabalhando":
      return "trabalhando";
    case "bloqueado":
      return "esperando";
    case "concluido":
      return "acabou";
  }
  switch (a.ia) {
    case "trabalhando":
      return a.segundo_plano.length > 0 ? "segundo plano" : "trabalhando";
    case "esperando":
      return "esperando";
    case "parado":
      return "acabou";
  }
  return undefined;
}

/** Only the root named by `keep geral` stands in the header. Old hosts and stale ids leave the list intact. */
export function abasDoWorkspace(abas: Aba[], id: number | null | undefined) {
  const geral = abas.find((a) => a.id === id && a.painel_de === null);
  return { geral, outras: geral ? abas.filter((a) => a !== geral) : abas };
}

/** Like the desktop, an unfinished child keeps the header off the completed highlight. */
export function estadoDaGeral(geral: Aba, outras: Aba[]) {
  const at = atividade(geral);
  if (!geral.acabou && at === "esperando") return "espera você";
  if (!geral.acabou && (at === "trabalhando" || (at === undefined && geral.ocupada))) return "trabalhando";
  if (!geral.acabou && at === "segundo plano") return "em segundo plano";
  if (!geral.acabou && at !== "acabou") return;
  const emAndamento = outras.some((a) => {
    const estado = atividade(a);
    return !a.acabou && (a.ocupada || estado === "trabalhando" || estado === "esperando" || estado === "segundo plano");
  });
  return emAndamento ? "turno encerrado" : "terminou";
}

/** The dot's classes: waiting on the person, busy, attached, idle, or ended. */
export function ponto(a: Aba): string {
  if (a.acabou) return "ponto vazio";
  const at = atividade(a);
  if (at === "esperando") return "ponto esperando";
  if (at === "segundo plano") return "ponto segundo-plano";
  if (at === "trabalhando" || (at === undefined && a.ocupada)) return "ponto ocupado";
  if (a.clientes > 0) return "ponto anexado";
  return "ponto parado";
}

const DO_TURNO: Record<Atividade, string> = {
  trabalhando: "trabalhando",
  esperando: "espera você",
  acabou: "turno encerrado",
  "segundo plano": "em segundo plano",
};

/** The line under the name: what the tab said, else where its AI's turn stands (with the work its turn left
 *  running, as the Claude counts it), else its folder. */
export function detalhe(a: Aba): string {
  if (a.estado_texto) return a.estado_texto;
  const at = atividade(a);
  if (a.ia && at === "segundo plano") return `${DO_TURNO[at]}: ${a.segundo_plano.join(", ")}`;
  if (a.ia && at) return DO_TURNO[at];
  return a.pasta;
}

/** A tab's name as the app shows it: the number the computer knows the tab by (`keep enviar W N`) between the mark
 *  its AI writes and the rest. Drawn only: no name, search or title carries it. The workspace's general tab goes
 *  without: it is the workspace, called by its name (pedido de 10/12/2026). */
export function comNumero(id: number, nome: string, geral: boolean): string {
  if (geral) return nome;
  return nome.replace(/^[✳◐◑◒◓✻✽\s]*/u, (marca) => `${marca}${id} `);
}

/** The tab a notification opens, as the tab's screen needs it: its number and its name. */
export function abaDoAviso(id: number, nome: string): Aba {
  return {
    id,
    titulo: nome,
    comando: "",
    pasta: "",
    ocupada: false,
    acabou: false,
    painel_de: null,
    direcao: null,
    nivel: "",
    estado_texto: "",
    ia: null,
    segundo_plano: [],
    clientes: 0,
    flutua: null,
  };
}
