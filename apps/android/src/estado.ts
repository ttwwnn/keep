// Where a tab stands, as the list shows it: the colour of its name and dot (DESIGN.md), and in words only to a screen
// reader (pedido de 15/12/2026: the state in the colours, as on the computer, not in a word). What the tab
// said about itself (`keep estado`) comes first, but for its AI's turn under way, then the turn, then a command: as the
// computer's app colours its sidebar (apps/windows/src/store.ts, tabActivity).

import type { Aba, Workspace } from "./api";

/** Where a tab's turn stands: at work, waiting on the person, over, or over with work it left running (shells,
 *  monitors, agents) that will bring it back, which the Mac's sidebar paints blue. */
export type Atividade = "trabalhando" | "esperando" | "acabou" | "segundo plano";

export function atividade(a: Aba): Atividade | undefined {
  // Paused (`keep pausar`), nothing runs and nobody is waited on: what it said or showed is from before the pause.
  if (a.pausada) return undefined;
  if (a.nivel === "bloqueado") return "esperando";
  // Its turn running, or over with only a shell left (no tokens spent, the blue: pedido de 18/12/2026), says better than
  // the "at work" or the "done" the tab said, the last turn's (pedido de 22/12/2026), as the Mac's `ClaudeActivity.shown`.
  if (a.ia === "trabalhando") return a.segundo_plano.length > 0 ? "segundo plano" : "trabalhando";
  if (a.nivel === "trabalhando") return "trabalhando";
  if (a.nivel === "concluido") return "acabou";
  switch (a.ia) {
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
  if (at === "acabou") return a.naoVista ? "turno-nao-visto" : "turno-encerrado";
  return null;
}

/** The colour of a tab's name, and of its workspace's when it is the general tab, as the Mac's `titleInk` gives it:
 *  waiting on the person, work left running, or a turn at work in the colour of the Claude's mode; and paused, which
 *  the Mac marks on its button. Undefined where the Mac's title has none of its own (idle, over, a program with no
 *  mode): the list's grey. */
export function corDoNome(a: Aba): string | undefined {
  const cor = tinta(a);
  return cor && /^(esperando|segundo-plano|pausada|modo-|turno-nao-visto)/.test(cor) ? cor : undefined;
}

/** A tab that has a dot on its workspace's header: at work, as on the Mac, or waiting on the person. */
export function temPontinho(a: Aba): boolean {
  return noTrabalho(a) || (!a.acabou && atividade(a) === "esperando");
}

/** A tab the list's "Responder" answers: one whose AI itself stopped on a prompt (`ia === "esperando"`). A declared
 *  wait (`keep estado --nivel bloqueado`, the general tab's own written questions and scripts) only paints the line:
 *  on a sub-tab nobody there takes that answer (pedido de 30/12/2026, o "Responder" aparecia sem o Claude perguntar).
 *  The general tab's own wait is offered by its `nivel === "bloqueado"` gate (vista.tsx, main.tsx), not here. */
export function aceitaResposta(a: Aba): boolean {
  return !a.acabou && a.ia === "esperando";
}

/** The workspace as a whole in words, for a screen reader, every tab of it (pedido de 11/12/2026: the general tab alone
 *  said "turno encerrado" with the others at work), in the Mac's order of what calls loudest: a tab waiting on the
 *  person, then one at work, then work left running, then the general tab's turn over. */
export function estadoDoWorkspace(geral: Aba | undefined, outras: Aba[]): string | undefined {
  const vivas = (geral ? [geral, ...outras] : outras).filter((a) => !a.acabou);
  if (vivas.length > 0 && vivas.every((a) => a.pausada)) return "pausado";
  const esperam = vivas.filter((a) => atividade(a) === "esperando").length;
  if (esperam > 0) return esperam > 1 ? `${esperam} esperam você` : "espera você";
  if (vivas.some((a) => noTrabalho(a) && atividade(a) !== "segundo plano")) return "trabalhando";
  if (vivas.some((a) => atividade(a) === "segundo plano")) return "em segundo plano";
  if (geral && (geral.acabou || atividade(geral) === "acabou")) return "terminou";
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

/** What a tab's dot says by its colour, in words, for a screen reader: with the work its turn left running, as the
 *  Claude counts it. */
export function estadoDaAba(a: Aba): string | undefined {
  if (a.pausada) return "pausada por você";
  const at = atividade(a);
  if (at === "segundo plano") return `${DO_TURNO[at]}: ${a.segundo_plano.join(", ")}`;
  return at && DO_TURNO[at];
}

/** The line under the name: what the tab said, else its folder. Paused, what it said is from before the pause. */
export function detalhe(a: Aba): string {
  return (!a.pausada && a.estado_texto) || a.pasta;
}

/** A folder by its own name, the person's own one as "~": the end of a long path, the part that tells tabs apart, was
 *  what the screen cut (pedido de 15/12/2026). */
export function nomeDaPasta(pasta: string): string {
  if (/^(\/Users\/[^/]+|\/home\/[^/]+|\/root|[A-Z]:\\Users\\[^\\]+)[\\/]?$/i.test(pasta)) return "~";
  return pasta.split(/[\\/]/).filter(Boolean).at(-1) ?? pasta;
}

/** The line under a tab's name in its header: the workspace, unless the tab is called the same or is the workspace's
 *  own (`aba` null), and the computer, told only with others paired. */
export function subDaAba(workspace: string, aba: string | null, computador: string | null): string | undefined {
  return [aba !== null && aba !== workspace && workspace, computador].filter(Boolean).join(" · ") || undefined;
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

/** What the list last saw of a computer's tabs, kept between openings of the app: each tab's activity, and the tabs,
 *  "workspace␟aba", whose turn ended while not open here. */
export interface Vistas {
  antes: Record<string, Atividade>;
  naoVistas: string[];
}

/**
 * The tabs whose turn ended out of sight, marked `naoVista`, which the Mac lights lime until entered (`doneUnseen`,
 * pedido de 18/12/2026): a turn at work, or over with work left running, seen over now, the tab not the one open.
 * Opened, at work again or gone, it stops. The general tab waits, as on the Mac, until no other tab of its workspace
 * is at work or waiting.
 */
export function marcaNaoVistas(workspaces: Workspace[], vistas: Vistas, aberta: string | null) {
  const antes: Record<string, Atividade> = {};
  const nao = new Set(vistas.naoVistas);
  const vivas = new Set<string>();
  for (const w of workspaces) {
    for (const a of w.abas) {
      const chave = `${w.nome}␟${a.id}`;
      const at = atividade(a);
      if (at) antes[chave] = at;
      vivas.add(chave);
      if (a.acabou || at !== "acabou" || chave === aberta) nao.delete(chave);
      else if (vistas.antes[chave] === "trabalhando" || vistas.antes[chave] === "segundo plano") nao.add(chave);
    }
  }
  for (const chave of nao) if (!vivas.has(chave)) nao.delete(chave);
  const marcadas = workspaces.map((w) => {
    const segura = w.abas.some((a) => a.id !== w.geral && temPontinho(a));
    return {
      ...w,
      abas: w.abas.map((a) => (nao.has(`${w.nome}␟${a.id}`) && !(a.id === w.geral && segura) ? { ...a, naoVista: true } : a)),
    };
  });
  return { workspaces: marcadas, vistas: { antes, naoVistas: [...nao] } };
}
