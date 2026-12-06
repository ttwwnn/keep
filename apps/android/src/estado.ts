// Where a tab stands, as the list shows it: the dot's colour (DESIGN.md) and the line under its name. What the tab
// said about itself (`keep estado`) comes first, then its AI's turn, then whether a command runs in it: as the
// computer's app colours its sidebar (apps/windows/src/store.ts, tabActivity).

import type { Aba } from "./api";

/** Where a tab's turn stands: at work, waiting on the person, or over. */
export type Atividade = "trabalhando" | "esperando" | "acabou";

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
      return "trabalhando";
    case "esperando":
      return "esperando";
    case "parado":
      return "acabou";
  }
  return undefined;
}

/** The dot's classes: waiting on the person, busy, attached, idle, or ended. */
export function ponto(a: Aba): string {
  if (a.acabou) return "ponto vazio";
  const at = atividade(a);
  if (at === "esperando") return "ponto esperando";
  if (at === "trabalhando" || (at === undefined && a.ocupada)) return "ponto ocupado";
  if (a.clientes > 0) return "ponto anexado";
  return "ponto parado";
}

const DO_TURNO: Record<Atividade, string> = {
  trabalhando: "trabalhando",
  esperando: "espera você",
  acabou: "turno encerrado",
};

/** The line under the name: what the tab said, else where its AI's turn stands, else its folder. */
export function detalhe(a: Aba): string {
  if (a.estado_texto) return a.estado_texto;
  const at = atividade(a);
  if (a.ia && at) return DO_TURNO[at];
  return a.pasta;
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
    nivel: "",
    estado_texto: "",
    ia: null,
    clientes: 0,
  };
}
