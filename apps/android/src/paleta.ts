// The palette's list (paleta.tsx): what can be done, the tabs to go to and the folders to open one in, found by what
// is typed. As the computer's palette lists them, without what only a computer has (windows, the menu bar).

import type { Aba, Workspace } from "./api";
import { PAINEIS_NO_APK } from "./operacoes";
import { rotuloDaAba, rotuloDoWorkspace } from "./trabalho";

export type Comando =
  | "nova-aba"
  | "novo-workspace"
  | "dividir-direita"
  | "dividir-abaixo"
  | "flutuar"
  | "guardar"
  | "voltar-a-divisao"
  | "renomear"
  | "fechar"
  | "reabrir"
  | "buscar-no-painel"
  | "modo-de-copia"
  | "arquivos"
  | "buscar-em-todas"
  | "voltar"
  | "avancar"
  | "senhas"
  | "email"
  | "aparelhos"
  | "teclas"
  | "aparencia";

export type Item =
  | { tipo: "comando"; comando: Comando; rotulo: string }
  | { tipo: "aba"; workspace: string; aba: number; rotulo: string; detalhe: string; geral: boolean }
  | { tipo: "pasta"; workspace: string; pasta: string; rotulo: string; detalhe: string };

const ROTULOS: Record<Comando, string> = {
  "nova-aba": "Nova aba neste workspace",
  "novo-workspace": "Novo workspace",
  "dividir-direita": "Dividir à direita",
  "dividir-abaixo": "Dividir abaixo",
  flutuar: "Flutuar o painel sobre a aba",
  guardar: "Guardar o painel numa cápsula",
  "voltar-a-divisao": "Voltar o painel à divisão",
  renomear: "Renomear a aba",
  fechar: "Fechar a aba…",
  reabrir: "Reabrir a aba fechada",
  "buscar-no-painel": "Buscar neste painel",
  "modo-de-copia": "Modo de cópia",
  arquivos: "Arquivos da conversa",
  "buscar-em-todas": "Buscar em todas as abas",
  voltar: "Voltar ao lugar anterior",
  avancar: "Avançar ao lugar seguinte",
  senhas: "Senhas para a IA",
  email: "E-mail para a IA",
  aparelhos: "Aparelhos e servidores",
  teclas: "Teclas da barra",
  aparencia: "Aparência: tema e tamanho do texto",
};

/** The commands for the screen: the tab's only with one on it, a float's by where the pane stands. */
export function comandos(naTela: Aba | null, podeFlutuar: boolean, voltar: boolean, avancar: boolean): Item[] {
  const ids: Comando[] = [];
  if (naTela) {
    ids.push("buscar-no-painel", "modo-de-copia");
    if (naTela.ia !== null) ids.push("arquivos");
    if (PAINEIS_NO_APK) ids.push("dividir-direita", "dividir-abaixo");
    if (naTela.flutua === null && podeFlutuar) ids.push("flutuar");
    if (naTela.flutua?.modo === "mostrado") ids.push("guardar");
    if (naTela.flutua) ids.push("voltar-a-divisao");
    ids.push("renomear", "nova-aba", "fechar");
  }
  ids.push("buscar-em-todas", "reabrir", "novo-workspace");
  if (voltar) ids.push("voltar");
  if (avancar) ids.push("avancar");
  ids.push("senhas", "email", "aparelhos", "teclas", "aparencia");
  return ids.map((comando) => ({ tipo: "comando", comando, rotulo: ROTULOS[comando] }));
}

/** The tabs of the computer to go to, the ones gone to last first (`recentes`, by "workspace␟aba"), the panes of a
 *  tab with it. */
export function abas(workspaces: Workspace[], recentes: string[]): Item[] {
  const todas: Item[] = [];
  for (const w of workspaces) {
    for (const a of w.abas) {
      if (a.acabou) continue;
      const nome = a.id === w.geral ? rotuloDoWorkspace(w) : rotuloDaAba(a);
      todas.push({ tipo: "aba", workspace: w.nome, aba: a.id, rotulo: nome, detalhe: `${rotuloDoWorkspace(w)}${a.pasta ? ` · ${a.pasta}` : ""}`, geral: a.id === w.geral });
    }
  }
  const lugar = (i: Item) => (i.tipo === "aba" ? recentes.indexOf(`${i.workspace}\u001f${i.aba}`) : -1);
  return [...todas.filter((i) => lugar(i) >= 0).sort((a, b) => lugar(a) - lugar(b)), ...todas.filter((i) => lugar(i) < 0)];
}

/** The folders to open a new tab in: the ones the computer's tabs work in, each once (in the workspace of the first
 *  tab that works in it); then the ones zoxide knows there (`doZoxide`, `keep pastas`, the most visited first), each
 *  opened as the computer's apps open one: a workspace of its own, named after it. One named as a workspace there is
 *  is left out, as they leave it out: that workspace is in the list already. */
export function pastas(workspaces: Workspace[], doZoxide: readonly string[] = []): Item[] {
  const nome = (pasta: string) => pasta.split("/").filter(Boolean).pop() ?? "";
  const vistas = new Map<string, string>();
  for (const w of workspaces) for (const a of w.abas) if (!a.acabou && a.pasta && !vistas.has(a.pasta)) vistas.set(a.pasta, w.nome);
  const itens: Item[] = [...vistas].map(([pasta, workspace]) => ({
    tipo: "pasta",
    workspace,
    pasta,
    rotulo: `Nova aba em ${nome(pasta) || pasta}`,
    detalhe: pasta,
  }));
  const existentes = new Set(workspaces.map((w) => w.nome.toLowerCase()));
  for (const pasta of doZoxide) {
    const workspace = nome(pasta);
    if (!workspace || vistas.has(pasta) || existentes.has(workspace.toLowerCase())) continue;
    vistas.set(pasta, workspace);
    itens.push({ tipo: "pasta", workspace, pasta, rotulo: `Novo workspace em ${workspace}`, detalhe: pasta });
  }
  return itens;
}

/** Lower case, without accents: "Pré" is found by "pre". */
const plano = (s: string) => s.normalize("NFD").replace(/\p{Mn}/gu, "").toLowerCase();

/** How well an item answers what is typed, smaller first; null when a word of it is not in the item at all. The
 *  label starting with it, then a word of the label starting with it, then the label or the detail with it. */
export function nota(item: Item, busca: string): number | null {
  const palavras = plano(busca).split(/\s+/).filter(Boolean);
  if (palavras.length === 0) return 0;
  const rotulo = plano(item.rotulo);
  const tudo = `${rotulo} ${plano(item.tipo === "comando" ? "" : item.detalhe)}`;
  if (!palavras.every((p) => tudo.includes(p))) return null;
  const junta = palavras.join(" ");
  if (rotulo.startsWith(junta)) return 0;
  if (rotulo.split(/[\s/·._-]+/).some((w) => w.startsWith(palavras[0]))) return 1;
  return rotulo.includes(palavras[0]) ? 2 : 3;
}

/** The items that answer, the best first, in their own order among equals. */
export function filtra(itens: Item[], busca: string): Item[] {
  return itens
    .map((item, i) => ({ item, i, n: nota(item, busca) }))
    .filter((x): x is { item: Item; i: number; n: number } => x.n !== null)
    .sort((a, b) => a.n - b.n || a.i - b.i)
    .map((x) => x.item);
}
