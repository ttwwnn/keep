// What can be done to a tab, a pane or a workspace from the phone (docs/android.md, "Trabalho nas abas"), the names
// the Keep there takes, and the order of the list: the computer's workspaces in its order (moved there, `antesDe`), each
// one's tabs with what the person moved on this phone over the computer's.

import type { Aba } from "./api";

/** The longest name the Keep there takes (crates/keep/src/api.rs, NOME_MAX). */
export const NOME_MAX = 200;

/** Why the Keep there would refuse this name, or null: it takes no control character (a line break) and up to
 *  NOME_MAX characters, the spaces around it trimmed (crates/keep/src/controle.rs, nome_limpo). */
export function nomeRecusado(nome: string): string | null {
  if (/[\u0000-\u001f\u007f-\u009f]/.test(nome)) return "O nome não leva quebra de linha nem outro caractere de controle.";
  if ([...nome.trim()].length > NOME_MAX) return `O nome vai até ${NOME_MAX} caracteres.`;
  return null;
}

/** A tab's root: the tab its splits lead up to (a pane's tab), or itself. */
export function raiz(abas: Aba[], id: number): number {
  let atual = id;
  for (let i = 0; i <= abas.length; i++) {
    const a = abas.find((x) => x.id === atual);
    if (!a || a.painel_de === null || !abas.some((x) => x.id === a.painel_de)) return atual;
    atual = a.painel_de;
  }
  return atual;
}

/** `id` and every pane split off it, and off those. */
export function subarvore(abas: Aba[], id: number): Set<number> {
  const dentro = new Set([id]);
  for (let mudou = true; mudou; ) {
    mudou = false;
    for (const a of abas) {
      if (a.painel_de !== null && dentro.has(a.painel_de) && !dentro.has(a.id)) {
        dentro.add(a.id);
        mudou = true;
      }
    }
  }
  return dentro;
}

/** The tabs as the list shows them: each tab (in `ordem`, the phone's, over the computer's), then the panes split
 *  off it, each under the one it came from. A pane whose tab is not in the list stands as a tab. */
export function emArvore(abas: Aba[], ordem: number[] = []): { aba: Aba; nivel: number }[] {
  const ids = new Set(abas.map((a) => a.id));
  const raizes = naOrdem(abas.filter((a) => a.painel_de === null || !ids.has(a.painel_de)), (a) => a.id, ordem);
  const saida: { aba: Aba; nivel: number }[] = [];
  const visitadas = new Set<number>();
  const desce = (a: Aba, nivel: number) => {
    if (visitadas.has(a.id)) return;
    visitadas.add(a.id);
    saida.push({ aba: a, nivel });
    for (const filho of abas) if (filho.painel_de === a.id && filho.id !== a.id) desce(filho, nivel + 1);
  };
  for (const r of raizes) desce(r, 0);
  return saida;
}

/** The tabs in the order the list shows them, the general one (in the header) apart. */
export const raizesNaOrdem = (abas: Aba[], geral: number | null, ordem?: number[]): number[] =>
  emArvore(abas, ordem)
    .filter((l) => l.nivel === 0 && l.aba.id !== geral)
    .map((l) => l.aba.id);

/** `mostradas` (the tabs as the list shows them) with `chave` taken to right before `alvo`, or right after it
 *  (`depois`); to the top for no `alvo`. */
export function posta<K>(mostradas: K[], chave: K, alvo: K | null, depois: boolean): K[] {
  const resto = mostradas.filter((k) => k !== chave);
  const em = alvo === null ? -1 : resto.indexOf(alvo);
  resto.splice(em < 0 ? 0 : em + (depois ? 1 : 0), 0, chave);
  return resto;
}

/** `itens` in the order kept on the phone (`ordem`, by key); the ones it does not name after them, in their own. */
export function naOrdem<T, K>(itens: T[], chave: (t: T) => K, ordem: K[]): T[] {
  const lugar = new Map(ordem.map((k, i) => [k, i]));
  const conhecidos = itens.filter((t) => lugar.has(chave(t))).sort((a, b) => lugar.get(chave(a))! - lugar.get(chave(b))!);
  return [...conhecidos, ...itens.filter((t) => !lugar.has(chave(t)))];
}

/** `nomes` with `nome` right before `antes`, or last without it: a workspace moved as the computer moves it
 *  (`keep workspace mover`). */
export function antesDe<K>(nomes: K[], nome: K, antes: K | null): K[] {
  const resto = nomes.filter((n) => n !== nome);
  const em = antes === null ? -1 : resto.indexOf(antes);
  return em < 0 ? [...resto, nome] : [...resto.slice(0, em), nome, ...resto.slice(em)];
}

/** What goes right after `nome` when it moves `passo` places (-1 up, +1 down) among `nomes`, as `antesDe` takes it;
 *  undefined when it cannot go that way. */
export function antesDoPasso<K>(nomes: K[], nome: K, passo: -1 | 1): K | null | undefined {
  const em = nomes.indexOf(nome);
  if (em < 0 || em + passo < 0 || em + passo >= nomes.length) return undefined;
  return passo < 0 ? nomes[em - 1] : (nomes[em + 2] ?? null);
}

/** The keys as shown, with `chave` one place up (-1) or down (+1); the same at either end. */
export function movida<K>(mostradas: K[], chave: K, passo: -1 | 1): K[] {
  const de = mostradas.indexOf(chave);
  const para = de + passo;
  if (de < 0 || para < 0 || para >= mostradas.length) return mostradas;
  const nova = [...mostradas];
  [nova[de], nova[para]] = [nova[para], nova[de]];
  return nova;
}

/** Splitting a tab and putting one beside another from the phone: the user joined two tabs by mistake trying to change
 *  their order, and has no use for it here. The computer's panes stay as they are, shown and let out of their split
 *  (Soltar); dragged over another tab, a tab only changes place. Desligado a pedido em 13/12; religar aqui. */
export const PAINEIS_NO_APK = false;

export type AcaoDaAba =
  | "renomear"
  | "dividir-direita"
  | "dividir-abaixo"
  | "flutuar"
  | "guardar"
  | "mostrar"
  | "voltar-a-divisao"
  | "soltar"
  | "juntar"
  | "mover"
  | "subir"
  | "descer"
  | "arquivos"
  | "fechar";

/** What can be done to `aba` among the live tabs and panes of its workspace (`doWorkspace`), shown in `raizes`
 *  order (the tabs, for moving one up or down). */
export function acoesDaAba(aba: Aba, doWorkspace: Aba[], raizes: number[]): AcaoDaAba[] {
  if (aba.acabou) return ["fechar"];
  const vivas = doWorkspace.filter((a) => !a.acabou);
  const acoes: AcaoDaAba[] = ["renomear"];
  if (PAINEIS_NO_APK) acoes.push("dividir-direita", "dividir-abaixo");
  // The files of its conversation, where a Claude Code or a Codex runs.
  if (aba.ia !== null) acoes.unshift("arquivos");
  const minha = raiz(vivas, aba.id);
  // The daemon floats no pane that is the last one left in its split.
  const naDivisao = vivas.filter((a) => raiz(vivas, a.id) === minha && a.flutua === null);
  if (aba.flutua === null) {
    if (naDivisao.length >= 2) acoes.push("flutuar");
  } else {
    acoes.push(aba.flutua.modo === "mostrado" ? "guardar" : "mostrar", "voltar-a-divisao");
  }
  if (aba.painel_de !== null) acoes.push("soltar");
  if (PAINEIS_NO_APK && alvosParaJuntar(aba, vivas).length > 0) acoes.push("juntar");
  acoes.push("mover");
  const em = raizes.indexOf(aba.id);
  if (em > 0) acoes.push("subir");
  if (em >= 0 && em < raizes.length - 1) acoes.push("descer");
  acoes.push("fechar");
  return acoes;
}

/** The panes `aba` can go beside, in its workspace: any live one but itself and those split off it. */
export function alvosParaJuntar(aba: Aba, doWorkspace: Aba[]): Aba[] {
  const fora = subarvore(doWorkspace, aba.id);
  return doWorkspace.filter((a) => !a.acabou && !fora.has(a.id));
}

export type AcaoDoWorkspace = "nova-aba" | "renomear" | "subir" | "descer" | "fechar";

/** What can be done to a workspace shown at `em` among `total` (-1 where the computer does not keep their order). */
export function acoesDoWorkspace(em: number, total: number): AcaoDoWorkspace[] {
  const acoes: AcaoDoWorkspace[] = ["nova-aba", "renomear"];
  if (em > 0) acoes.push("subir");
  if (em >= 0 && em < total - 1) acoes.push("descer");
  acoes.push("fechar");
  return acoes;
}

/** Where a new tab of a workspace starts: in the folder of the tab on the screen, if it is of that workspace, else of
 *  its first tab that says one; the home there when none does. */
export function pastaDaNova(doWorkspace: Aba[], naTela: number | null): string | undefined {
  const vista = doWorkspace.find((a) => a.id === naTela && !a.acabou && a.pasta);
  return (vista ?? doWorkspace.find((a) => !a.acabou && a.pasta))?.pasta || undefined;
}

/** What the phone keeps of the order of a computer's list: each workspace's tabs by number for the daemon that gave
 *  them (`inicio`); another daemon's numbers name other tabs. The workspaces' order is the computer's, not kept here
 *  (what an earlier version kept of it is left unread). */
export interface Ordem {
  inicio: number;
  abas: Record<string, number[]>;
}

export function ordemLida(texto: string | null, inicio: number): Ordem {
  try {
    const o = JSON.parse(texto ?? "null") as Partial<Ordem> | null;
    const abas: Record<string, number[]> = {};
    if (o?.inicio === inicio && o.abas && typeof o.abas === "object") {
      for (const [w, ids] of Object.entries(o.abas)) {
        if (Array.isArray(ids)) abas[w] = ids.filter((n): n is number => Number.isInteger(n));
      }
    }
    return { inicio, abas };
  } catch {
    return { inicio, abas: {} };
  }
}

/** `f`, one call at a time: a call while the last has not answered does nothing, as a double tap on a slow network
 *  must send one request, not two (a second Reopen brings back an older close, one the person did not ask for). */
export function umDeCadaVez<A extends unknown[]>(f: (...a: A) => Promise<void>): (...a: A) => Promise<void> {
  let ocupado = false;
  return async (...a: A) => {
    if (ocupado) return;
    ocupado = true;
    try {
      await f(...a);
    } finally {
      ocupado = false;
    }
  };
}
