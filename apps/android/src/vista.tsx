// A tab on the screen with its panes, as the computer's apps draw them (packages/ui/panes.ts). Wide, the split side
// by side, each divider moved by a finger; the panes floating over it, moved by their bar and sized by their corner;
// the ones put away as capsules at its foot. On a phone, the pane with the keyboard, and over it a row of the tab's
// panes to go from one to another. Each pane is a terminal of its own (TelaDaAba), at its own size; only the one with
// the keyboard shows the keys bar.

import { useRef, useState } from "preact/hooks";
import {
  FLOAT_SHOWN,
  HALF,
  type PaneTree,
  clampShare,
  firstLeaf,
  floatFrame,
  shareAt,
} from "@keep/ui/panes";
import * as api from "./api";
import type { Aba } from "./api";
import { abaDesenhada } from "./paineis";
import { type Revelar, TelaDaAba } from "./terminal";
import type { Tecla } from "./teclas";

interface Props {
  computador: string;
  nomeDoComputador: string;
  workspace: string;
  /** The workspace's tabs and panes, as the list has them; null before it came. */
  doWorkspace: Aba[] | null;
  /** The pane with the keyboard. */
  focado: number;
  foca: (painel: number) => void;
  /** What a change made here asks of the list: to be read again; resolved once it was. */
  mudou: () => Promise<void> | void;
  teclas: Tecla[];
  visivel: boolean;
  /** Room for the split side by side. */
  largo: boolean;
  rotulo: (a: Aba) => string;
  /** A line found by the search in all tabs, to show in its pane (`aba`) once it is on the screen. */
  revelar?: { aba: number; linha: Revelar } | null;
  revelou?: (id: number) => void;
}

/** The least a side of a split keeps, in pixels: a couple of lines of a terminal. */
const LADO_MIN = 72;
/** A divider's thickness, as the finger takes it. */
const DIVISORIA = 12;

/** What a divider is known by: the panes at the head of its two sides (packages/ui/panes.ts, as splits.ts). */
const chaveDaDivisao = (no: Extract<PaneTree, { kind: "split" }>) =>
  `${no.vertical ? "v" : "h"}${firstLeaf(no.first)}-${firstLeaf(no.second)}`;

export function VistaDaAba(p: Props) {
  // Where each divider stands, as the near side's share: the screen's own, kept while the tab is open.
  const [partes, setPartes] = useState<Record<string, number>>({});
  // A floating pane's frame while a finger moves or sizes it, until the list says the one the daemon kept.
  const [movendo, setMovendo] = useState<{ id: number; quadro: [number, number, number, number] } | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const desenho = p.doWorkspace ? abaDesenhada(p.doWorkspace, p.focado) : null;

  const painel = (id: number) => (
    <TelaDaAba
      key={id}
      computador={p.computador}
      nomeDoComputador={p.nomeDoComputador}
      workspace={p.workspace}
      aba={id}
      teclas={p.teclas}
      visivel={p.visivel}
      focado={id === p.focado}
      revelar={p.revelar?.aba === id ? p.revelar.linha : null}
      revelou={p.revelou}
    />
  );

  if (!desenho || desenho.todos.length < 2) return painel(p.focado);

  if (!p.largo) {
    return (
      <div class="vista-da-aba">
        <div class="faixa-de-paineis" role="tablist" aria-label="Painéis desta aba">
          {desenho.todos.map((a) => (
            <button
              key={a.id}
              role="tab"
              aria-selected={a.id === p.focado}
              class={a.id === p.focado ? "painel-da-faixa atual" : "painel-da-faixa"}
              onClick={() => p.foca(a.id)}
            >
              {p.rotulo(a)}
              {a.flutua && <span class="flutua">{a.flutua.modo === "mostrado" ? "flutua" : "guardado"}</span>}
            </button>
          ))}
        </div>
        {painel(p.focado)}
      </div>
    );
  }

  const flutua = (a: Aba, modo: api.Flutua["modo"] | "nao", quadro = a.flutua?.quadro) =>
    void api.flutua(p.computador, p.workspace, a.id, modo, quadro).then(p.mudou, p.mudou);

  /** A finger on a divider: the share follows it, held to what each side needs. */
  const arrasta = (chave: string, vertical: boolean) => (e: PointerEvent) => {
    const divisoria = e.currentTarget as HTMLElement;
    const caixa = divisoria.parentElement!.getBoundingClientRect();
    const comprimento = vertical ? caixa.width : caixa.height;
    divisoria.setPointerCapture(e.pointerId);
    e.preventDefault();
    const move = (m: PointerEvent) => {
      const em = vertical ? m.clientX - caixa.left : m.clientY - caixa.top;
      const minimo = LADO_MIN / comprimento;
      setPartes((ps) => ({ ...ps, [chave]: clampShare(shareAt(em, comprimento, DIVISORIA), minimo, minimo) }));
    };
    const solta = () => {
      divisoria.removeEventListener("pointermove", move);
      divisoria.removeEventListener("pointerup", solta);
      divisoria.removeEventListener("pointercancel", solta);
    };
    divisoria.addEventListener("pointermove", move);
    divisoria.addEventListener("pointerup", solta);
    divisoria.addEventListener("pointercancel", solta);
  };

  const no = (n: PaneTree): preact.JSX.Element => {
    if (n.kind === "leaf") {
      return (
        <div key={n.id} class="painel-caixa" data-painel={n.id} onPointerDown={() => n.id !== p.focado && p.foca(n.id)}>
          {painel(n.id)}
        </div>
      );
    }
    const chave = chaveDaDivisao(n);
    const parte = partes[chave] ?? HALF;
    return (
      <div key={chave} class={n.vertical ? "divisao lado-a-lado" : "divisao um-sobre-o-outro"}>
        <div class="parte" style={{ flex: `0 0 calc(${parte * 100}% - ${DIVISORIA / 2}px)` }}>{no(n.first)}</div>
        <div
          class="divisoria"
          role="separator"
          aria-orientation={n.vertical ? "vertical" : "horizontal"}
          aria-label="Divisória entre painéis"
          onPointerDown={arrasta(chave, n.vertical)}
          onDblClick={() => setPartes((ps) => ({ ...ps, [chave]: HALF }))}
        />
        <div class="parte" style={{ flex: "1 1 0" }}>{no(n.second)}</div>
      </div>
    );
  };

  /** A finger on a floating pane's bar (`modo` "move") or corner ("tamanho"): the frame follows it, and the daemon
   *  keeps where it was let go. */
  const pega = (a: Aba, modo: "move" | "tamanho") => (e: PointerEvent) => {
    const tab = area.current?.getBoundingClientRect();
    if (!tab || !a.flutua) return;
    const alvo = e.currentTarget as HTMLElement;
    alvo.setPointerCapture(e.pointerId);
    e.preventDefault();
    const [x, y, w, h] = a.flutua.quadro;
    const inicio = { x: (x / 10_000) * tab.width, y: (y / 10_000) * tab.height, w: (w / 10_000) * tab.width, h: (h / 10_000) * tab.height };
    const de = { x: e.clientX, y: e.clientY };
    let quadro = a.flutua.quadro;
    let moveu = false;
    const move = (m: PointerEvent) => {
      moveu = true;
      const dx = m.clientX - de.x;
      const dy = m.clientY - de.y;
      const rect = modo === "move" ? { ...inicio, x: inicio.x + dx, y: inicio.y + dy } : { ...inicio, w: inicio.w + dx, h: inicio.h + dy };
      const f = floatFrame(rect, tab.width, tab.height, FLOAT_SHOWN);
      quadro = [f.x, f.y, f.w, f.h];
      setMovendo({ id: a.id, quadro });
    };
    const solta = () => {
      alvo.removeEventListener("pointermove", move);
      alvo.removeEventListener("pointerup", solta);
      alvo.removeEventListener("pointercancel", solta);
      // A touch that did not move asks nothing; one that did keeps its frame drawn until the list says the kept one.
      if (!moveu) return;
      void api
        .flutua(p.computador, p.workspace, a.id, "mostrado", quadro)
        .then(() => p.mudou(), () => p.mudou())
        .finally(() => setMovendo(null));
    };
    alvo.addEventListener("pointermove", move);
    alvo.addEventListener("pointerup", solta);
    alvo.addEventListener("pointercancel", solta);
  };

  // A pane put away that takes the keyboard (from the palette, the focus history, a line found) is drawn over the
  // tab as a floating one while it has it, here only: put away it stays, for the computer.
  const guardadoComFoco = desenho.guardados.find((a) => a.id === p.focado);
  const porCima = guardadoComFoco ? [...desenho.flutuantes, guardadoComFoco] : desenho.flutuantes;
  return (
    <div class="vista-da-aba larga" ref={area}>
      {no(desenho.arvore)}
      {porCima.map((a) => {
        const [x, y, w, h] = movendo?.id === a.id ? movendo.quadro : a.flutua!.quadro;
        const pc = (v: number) => `${v / 100}%`;
        return (
          <section
            key={a.id}
            class={a.id === p.focado ? "flutuante atual" : "flutuante"}
            data-painel={a.id}
            aria-label={`Painel flutuante ${p.rotulo(a)}`}
            style={{ left: pc(x), top: pc(y), width: pc(w), height: pc(h) }}
            onPointerDown={() => a.id !== p.focado && p.foca(a.id)}
          >
            {/* One put away, drawn here while it has the keyboard, is not moved nor sized: that would show it on the
                computer too. Its button shows it there; the other puts it back in the split. */}
            <div class="barra-do-flutuante" onPointerDown={a.flutua?.modo === "guardado" ? undefined : pega(a, "move")}>
              <span class="nome">{p.rotulo(a)}</span>
              {a.flutua?.modo === "guardado" ? (
                <button aria-label="Mostrar sobre a aba" onPointerDown={(e) => e.stopPropagation()} onClick={() => flutua(a, "mostrado")}>
                  ↥
                </button>
              ) : (
                <button aria-label="Guardar numa cápsula" onPointerDown={(e) => e.stopPropagation()} onClick={() => flutua(a, "guardado")}>
                  –
                </button>
              )}
              <button aria-label="Voltar à divisão" onPointerDown={(e) => e.stopPropagation()} onClick={() => flutua(a, "nao")}>
                ▣
              </button>
            </div>
            {painel(a.id)}
            {a.flutua?.modo !== "guardado" && (
              <div class="canto-do-flutuante" aria-hidden="true" onPointerDown={pega(a, "tamanho")} />
            )}
          </section>
        );
      })}
      {desenho.guardados.length > 0 && (
        <div class="capsulas" role="group" aria-label="Painéis guardados">
          {desenho.guardados.map((a) => (
            <button key={a.id} class="capsula" onClick={() => (flutua(a, "mostrado"), p.foca(a.id))}>
              {p.rotulo(a)}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
