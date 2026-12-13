// Moving a workspace of the list with the finger, by the handle in its header: the others open a place for it, and
// let go, it goes there on the computer (`keep workspace mover`), in the order the Mac's sidebar and the memory's queue
// follow. The pointer's arithmetic is the one the Windows app's sidebar moves its workspaces by (packages/ui: drag.ts,
// reorder.ts). A tab or a pane, by the handle of its row, goes to another workspace or out of its split (`keep aba
// mover`), as the Windows app's tabs and panes go where they are let go; over a tab of its own workspace, a tab changes
// place in the list (the order kept on the phone), and a pane goes beside it only with PAINEIS_NO_APK.

import { autoScroll, hangGhost, trackDrag, type Ghost, type Point } from "@keep/ui/drag";
import { pitches, slides, slotAt, type Span } from "@keep/ui/reorder";
import type { Aba, Destino } from "./api";
import { PAINEIS_NO_APK, alvosParaJuntar, raiz } from "./operacoes";

/** Where a tab or a pane let go goes: on the computer (`Destino`), or a place in the phone's list, right before or
 *  after the tab `poe` (the top for null). */
export type DoArrasto = Destino | { poe: number | null; depois: boolean };

/** The workspace being carried, and how far each one of the list slides for it, by its place when the move began. */
export interface Arrastando {
  nome: string;
  de: number;
  para: number;
  desliza: number[];
}

/** What a workspace taken from place `de` of `nomes` and let go at place `para` goes right before: null for last. */
export function antesDoLugar(nomes: string[], de: number, para: number): string | null {
  return nomes.filter((_, i) => i !== de)[para] ?? null;
}

/** Where the label of a drag starts across the screen: under the copy of the row (`x`), and whole on the screen, 8 px
 *  from its edges. A finger far to the left takes the copy of the row past the edge, and the label stays. */
export const xDoTexto = (x: number, largura: number, tela: number) => Math.max(8, Math.min(x, tela - largura - 8));

/** Carry the workspace `nome` of `nomes`, as the list shows them, by the handle pressed (`evento`): `mostra` hears each
 *  step and null at the end, `solta` where it was let go, if it moved. */
export function arrastaWorkspace(
  evento: PointerEvent,
  nome: string,
  nomes: string[],
  mostra: (a: Arrastando | null) => void,
  solta: (nome: string, antes: string | null) => void,
): void {
  const alca = evento.currentTarget as HTMLElement;
  const secao = alca.closest<HTMLElement>(".workspace");
  const lista = alca.closest<HTMLElement>(".sidebar-list");
  const de = nomes.indexOf(nome);
  if (!secao || !lista || de < 0) return;
  // The sections' places are taken when the move begins, in the list's own coordinates: the list scrolls under a
  // finger held near its edge, and the place under it changes with it.
  let lugares: Span[] = [];
  let passos: number[] = [];
  let fantasma: Ghost | null = null;
  let paraDeRolar: (() => void) | null = null;
  let dedo: Point | null = null;
  let para = de;
  const naLista = (at: Point) => at.y - lista.getBoundingClientRect().top + lista.scrollTop;
  const olha = (at: Point) => {
    para = Math.max(0, slotAt(lugares, naLista(at)));
    mostra({ nome, de, para, desliza: slides(passos, de, para) });
  };
  trackDrag(evento, {
    threshold: 8,
    start(at) {
      const secoes = [...lista.querySelectorAll<HTMLElement>(".workspace")];
      if (secoes.length !== nomes.length || secoes[de] !== secao) return false;
      const topo = lista.getBoundingClientRect().top - lista.scrollTop;
      lugares = secoes.map((s) => {
        const r = s.getBoundingClientRect();
        return { start: r.top - topo, size: r.height };
      });
      passos = pitches(lugares);
      fantasma = hangGhost(secao.querySelector<HTMLElement>(".cabecalho-workspace") ?? secao, at);
      paraDeRolar = autoScroll(lista, () => dedo, olha);
      return true;
    },
    move(at) {
      dedo = at;
      fantasma?.follow(at);
      olha(at);
    },
    end(_at, solto) {
      paraDeRolar?.();
      fantasma?.remove();
      mostra(null);
      if (solto && para !== de) solta(nome, antesDoLugar(nomes, de, para));
    },
  });
}

/** What is under the finger carrying a tab or a pane, in the list: the workspace whose section it is over (null out of
 *  them all), and the tab of the row it is on, or the general tab under a header that has one (`topo`); on which half,
 *  across and down. */
export interface Sob {
  workspace: string | null;
  aba: number | null;
  direita: boolean;
  abaixo: boolean;
  topo: boolean;
}

/** Where `aba` of `workspace` (`doWorkspace`, its tabs) goes, let go over `sob`: over another workspace, to it; over a
 *  row of its own workspace, a tab right before the tab of that row from its upper half and right after it from its
 *  lower half, or to the top from the general tab's header; anywhere else in the list, a pane out of its split onto a
 *  tab of its own, as Soltar. With PAINEIS_NO_APK, over a tab of its own it goes beside it instead, to the right from
 *  the row's right half and below from its left half, as the sheet's Juntar, and nowhere over itself, what was split
 *  off it or a tab that ended. Nowhere out of the list. */
export function destinoDoArrasto(workspace: string, aba: Aba, doWorkspace: Aba[], sob: Sob | null): DoArrasto | null {
  if (!sob) return null;
  if (sob.workspace !== null && sob.workspace !== workspace) return { para: sob.workspace };
  if (sob.workspace !== null && sob.aba !== null) {
    if (PAINEIS_NO_APK) {
      if (!alvosParaJuntar(aba, doWorkspace).some((a) => a.id === sob.aba)) return null;
      return { junto: sob.aba, direcao: sob.direita ? "direita" : "abaixo" };
    }
    if (aba.painel_de !== null) return { solta: true };
    if (sob.topo) return { poe: null, depois: false };
    const alvo = raiz(doWorkspace, sob.aba);
    return alvo === aba.id ? null : { poe: alvo, depois: sob.abaixo };
  }
  return aba.painel_de !== null ? { solta: true } : null;
}

/** What letting go does, said under the row carried; nothing where it does nothing. */
export function dicaDoArrasto(destino: DoArrasto | null, rotuloDe: (aba: number) => string, nomeDe: (workspace: string) => string): string {
  if (!destino) return "";
  if ("poe" in destino) return destino.poe === null ? "Pôr no topo" : `Pôr ${destino.depois ? "depois" : "antes"} de ${rotuloDe(destino.poe)}`;
  if ("para" in destino) return `Mover para ${nomeDe(destino.para)}`;
  if ("solta" in destino) return "Soltar numa aba só dele";
  return `Juntar ${destino.direcao === "direita" ? "à direita de" : "abaixo de"} ${rotuloDe(destino.junto)}`;
}

/** What is under the point `at` of the list `lista` (the ghost hanging from the finger lets the touch through). */
function sobODedo(lista: HTMLElement, at: Point): Sob | null {
  const sob = document.elementFromPoint(at.x, at.y);
  if (!sob || !lista.contains(sob)) return null;
  const secao = sob.closest<HTMLElement>(".workspace[data-workspace]");
  const linha = sob.closest<HTMLElement>("li[data-aba]") ?? sob.closest<HTMLElement>(".cabecalho-workspace[data-geral]");
  const caixa = linha?.getBoundingClientRect();
  return {
    workspace: secao?.dataset.workspace ?? null,
    aba: secao && linha ? Number(linha.dataset.aba ?? linha.dataset.geral) : null,
    direita: !!caixa && at.x > caixa.left + caixa.width / 2,
    abaixo: !!caixa && at.y > caixa.top + caixa.height / 2,
    topo: !!secao && linha?.dataset.aba === undefined && linha?.dataset.geral !== undefined,
  };
}

/** The tab or pane being carried, and where letting it go takes it. */
export interface Levando {
  workspace: string;
  aba: number;
  destino: DoArrasto | null;
}

/** Carry the tab or pane `aba` of `workspace` (`doWorkspace`, its tabs) by the handle of its row pressed (`evento`):
 *  `mostra` hears where it would go each time that changes, and null at the end; `solta`, where it was let go, if
 *  that is somewhere; `dica` says what letting go there does. */
export function arrastaAba(
  evento: PointerEvent,
  workspace: string,
  aba: Aba,
  doWorkspace: Aba[],
  mostra: (l: Levando | null) => void,
  solta: (destino: DoArrasto) => void,
  dica: (destino: DoArrasto | null) => string,
): void {
  const alca = evento.currentTarget as HTMLElement;
  const linha = alca.closest<HTMLElement>(".linha-com-acoes");
  const lista = alca.closest<HTMLElement>(".sidebar-list");
  if (!linha || !lista) return;
  let fantasma: Ghost | null = null;
  let texto: HTMLElement | null = null;
  let paraDeRolar: (() => void) | null = null;
  let dedo: Point | null = null;
  let pega: Point = { x: 0, y: 0 };
  let altura = 0;
  let destino: DoArrasto | null = null;
  const olha = (at: Point) => {
    const agora = destinoDoArrasto(workspace, aba, doWorkspace, sobODedo(lista, at));
    if (JSON.stringify(agora) === JSON.stringify(destino)) return;
    destino = agora;
    if (texto) {
      texto.textContent = dica(agora);
      texto.hidden = !texto.textContent;
      poeOTexto(at);
    }
    mostra({ workspace, aba: aba.id, destino });
  };
  const poeOTexto = (at: Point) => {
    if (!texto) return;
    const x = xDoTexto(at.x - pega.x, texto.offsetWidth, innerWidth);
    texto.style.transform = `translate(${Math.round(x)}px, ${Math.round(at.y - pega.y + altura + 6)}px)`;
  };
  const segue = (at: Point) => {
    fantasma?.follow(at);
    poeOTexto(at);
  };
  trackDrag(evento, {
    threshold: 8,
    start(at) {
      const caixa = linha.getBoundingClientRect();
      pega = { x: at.x - caixa.left, y: at.y - caixa.top };
      altura = caixa.height;
      fantasma = hangGhost(linha, at);
      // What letting go does, under the copy of the row, where the finger on its handle does not cover it.
      texto = document.createElement("div");
      texto.className = "dica-do-arrasto";
      texto.hidden = true;
      document.body.appendChild(texto);
      paraDeRolar = autoScroll(lista, () => dedo, olha);
      mostra({ workspace, aba: aba.id, destino: null });
      segue(at);
      return true;
    },
    move(at) {
      dedo = at;
      segue(at);
      olha(at);
    },
    end(_at, solto) {
      paraDeRolar?.();
      fantasma?.remove();
      texto?.remove();
      mostra(null);
      if (solto && destino) solta(destino);
    },
  });
}
