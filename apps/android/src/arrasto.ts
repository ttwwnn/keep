// Moving a workspace of the list with the finger, by the handle in its header: the others open a place for it, and
// let go, it goes there on the computer (`keep workspace mover`), in the order the Mac's sidebar and the memory's queue
// follow. The pointer's arithmetic is the one the Windows app's sidebar moves its workspaces by (packages/ui: drag.ts,
// reorder.ts).

import { autoScroll, hangGhost, trackDrag, type Ghost, type Point } from "@keep/ui/drag";
import { pitches, slides, slotAt, type Span } from "@keep/ui/reorder";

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
