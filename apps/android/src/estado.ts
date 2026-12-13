// Where a tab stands, as the list shows it: the dot's colour (DESIGN.md) and the line under its name. What the tab
// said about itself (`keep estado`) comes first, then its AI's turn, then whether a command runs in it: as the
// computer's app colours its sidebar (apps/windows/src/store.ts, tabActivity).

import type { Aba } from "./api";

/** Where a tab's turn stands: at work, waiting on the person, over, or over with work it left running (shells,
 *  monitors, agents) that will bring it back, which the Mac's sidebar paints blue. */
export type Atividade = "trabalhando" | "esperando" | "acabou" | "segundo plano";

export function atividade(a: Aba): Atividade | undefined {
  // Paused (`keep pausar`), nothing runs and nobody is waited on: what it said or showed is from before the pause.
  if (a.pausada) return undefined;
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

/** A tab at work, as the Mac's sidebar has it (`Session.isAtWork`, apps/macos): its turn running, or over with work
 *  it left running; with no turn to tell, a command running in it. Waiting on the person or over, it is not. */
export function noTrabalho(a: Aba): boolean {
  if (a.acabou || a.pausada) return false;
  const at = atividade(a);
  return at === "trabalhando" || at === "segundo plano" || (at === undefined && a.ocupada);
}

/** A tab's colour, as the Mac paints its title and its dot on the workspace's header (`dotInk`, `titleInk`,
 *  apps/macos/Sources/Keep/UI/WorkspaceSidebar.swift): waiting on the person, Claude Code's orange; work its turn
 *  left running, the blue; a turn at work, the colour of the Claude's mode, else its program's mark (the Claude's
 *  orange, the Codex's blue-green, any other program's yellow); a turn over, the grey. Null where the Mac gives none. */
export function tinta(a: Aba): string | null {
  if (a.acabou) return null;
  if (a.pausada) return "pausada";
  const at = atividade(a);
  if (at === "esperando") return "esperando";
  if (at === "segundo plano") return "segundo-plano";
  if (at === "trabalhando" || (at === undefined && a.ocupada)) {
    if (a.modo) return `modo-${a.modo}`;
    // The program as the Mac names it (`Session.program`): the AI the core found, else what runs in the tab.
    const programa = a.programa ?? a.comando;
    return programa === "claude" ? "claude" : programa === "codex" ? "codex" : "ocupado";
  }
  if (at === "acabou") return "turno-encerrado";
  return null;
}

/** The workspace as a whole, every tab of it (pedido de 11/12/2026: the general tab alone said "turno encerrado" with
 *  the others at work), in the Mac's order of what calls loudest: a tab waiting on the person, then one at work, then
 *  work left running, then the general tab's turn over. With its colour, the first such tab's. */
export function estadoDoWorkspace(geral: Aba | undefined, outras: Aba[]): { texto: string; tinta: string } | undefined {
  const vivas = (geral ? [geral, ...outras] : outras).filter((a) => !a.acabou);
  if (vivas.length > 0 && vivas.every((a) => a.pausada)) return { texto: "pausado", tinta: "pausada" };
  const esperam = vivas.filter((a) => atividade(a) === "esperando").length;
  if (esperam > 0) return { texto: esperam > 1 ? `${esperam} esperam você` : "espera você", tinta: "esperando" };
  const trabalha = vivas.find((a) => noTrabalho(a) && atividade(a) !== "segundo plano");
  if (trabalha) return { texto: "trabalhando", tinta: tinta(trabalha) ?? "ocupado" };
  if (vivas.some((a) => atividade(a) === "segundo plano")) return { texto: "em segundo plano", tinta: "segundo-plano" };
  if (geral && (geral.acabou || atividade(geral) === "acabou")) return { texto: "terminou", tinta: "terminou" };
  return undefined;
}

/** The dot's classes: the tab's colour as the Mac paints it; with none, attached, idle, or ended. */
export function ponto(a: Aba): string {
  if (a.acabou) return "ponto vazio";
  const cor = tinta(a);
  if (cor) return `ponto ${cor}`;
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
  if (a.pausada) return "pausada por você";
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
    programa: null,
    segundo_plano: [],
    modo: null,
    clientes: 0,
    flutua: null,
  };
}
