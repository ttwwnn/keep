// A tab on the screen with its panes, as the computer's apps draw them (packages/ui/panes.ts). Wide, the split side
// by side, each divider moved by a finger; the panes floating over it, moved by their bar and sized by their corner;
// the ones put away as capsules at its foot. On a phone, one pane of the split (the one with the keyboard, or the one
// it was on last) with the floating ones over it, and over all a row of the tab's panes to go from one to another. Each pane is a terminal of its own (TelaDaAba), at its own size; only the one with
// the keyboard shows the keys bar. Every pane drawn stands in one place of the page, put where it goes by its frame:
// a change of shape (a pane more or less, the phone turned, a pane floating) moves its terminal, never makes it again.

import { useEffect, useRef, useState } from "preact/hooks";
import { FLOAT_SHOWN, HALF, clampShare, firstLeaf, floatFrame, shareAt } from "@keep/ui/panes";
import * as api from "./api";
import type { Aba } from "./api";
import { aceitaResposta } from "./estado";
import { DIVISORIA, type Divisoria, type Medida, type Quadro, TUDO, abaDesenhada, baseNoCelular, dispoe } from "./paineis";
import { type Revelar, TelaDaAba } from "./terminal";
import type { Tecla } from "./teclas";

interface Props {
  computador: string;
  nomeDoComputador: string;
  workspace: string;
  /** The workspace's tabs and panes, as the list has them; null before it came. */
  doWorkspace: Aba[] | null;
  /** The id of the workspace's general tab: it asks only by declaring it waits, so its Responder keys off that. */
  geral: number | null;
  /** The pane with the keyboard. */
  focado: number;
  foca: (painel: number) => void;
  /** What a change made here asks of the list: to be read again; resolved once it was. */
  mudou: () => Promise<void> | void;
  /** A change made here that did not go (the computer refused it, or did not answer), said where the palette's are. */
  avisa: (texto: string) => void;
  /** Opens the sheet that answers what the tab waits for. */
  responde: (a: Aba) => void;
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

const css = (m: Medida) => `calc(${m.f * 100}% + ${m.px}px)`;
const noQuadro = (q: Quadro) => ({ left: css(q.x), top: css(q.y), width: css(q.w), height: css(q.h) });
/** A floating pane's frame, as the daemon keeps it (tenths of a thousandth of the tab's area). */
const doDaemon = ([x, y, w, h]: [number, number, number, number]): Quadro => {
  const parte = (v: number): Medida => ({ f: v / 10_000, px: 0 });
  return { x: parte(x), y: parte(y), w: parte(w), h: parte(h) };
};

export function VistaDaAba(p: Props) {
  // Where each divider stands, as the near side's share: the screen's own, kept while the tab is open.
  const [partes, setPartes] = useState<Record<string, number>>({});
  // A floating pane's frame while a finger moves or sizes it, until the list says the one the daemon kept.
  const [movendo, setMovendo] = useState<{ id: number; quadro: [number, number, number, number] } | null>(null);
  const area = useRef<HTMLDivElement>(null);
  // Which drag of a floating pane is the last: the end of an earlier one does not take the frame of the one after.
  const arrastos = useRef(0);
  // What is asked of the computer about floating goes one after another: a frame of a later drag is never overtaken
  // by the one of a drag before it (each question goes on a connection of its own).
  const fila = useRef<Promise<unknown>>(Promise.resolve());
  const emOrdem = (pedido: () => Promise<unknown>) => (fila.current = fila.current.then(pedido, pedido));
  const desenho = p.doWorkspace ? abaDesenhada(p.doWorkspace, p.focado) : null;
  const varios = !!desenho && desenho.todos.length >= 2;
  const largo = varios && p.largo;
  // On a phone, the split's pane under the floating ones: the one the keyboard was on last, while a floating one has it.
  const ultimaDaDivisao = useRef<number | null>(null);
  const base = desenho ? baseNoCelular(desenho, p.focado, ultimaDaDivisao.current) : p.focado;
  if (desenho && base === p.focado) ultimaDaDivisao.current = p.focado;
  /** Where the keyboard goes when the floating pane that has it is put away: the split's first pane wide, as on the
   *  computer; on a phone, the one drawn under it. */
  const paraADivisao = () => (largo ? firstLeaf(desenho!.arvore) : base);

  // The pane with the keyboard put away (by its bar, its sheet or the computer) hands the keyboard to the split, as
  // on the computer: wide, it would stay drawn over the tab. One put away that takes the keyboard later (from the
  // palette, the focus history, a line found) is drawn over it while it has it.
  const modoDoFocado = desenho?.todos.find((a) => a.id === p.focado)?.flutua?.modo ?? null;
  const antes = useRef({ id: p.focado, modo: modoDoFocado });
  useEffect(() => {
    const era = antes.current;
    antes.current = { id: p.focado, modo: modoDoFocado };
    if (varios && era.id === p.focado && era.modo === "mostrado" && modoDoFocado === "guardado") p.foca(paraADivisao());
  }, [p.focado, modoDoFocado]);

  const painel = (id: number) => {
    const a = p.doWorkspace?.find((a) => a.id === id);
    return <TelaDaAba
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
      pasta={a?.pasta ?? ""}
      programa={a?.programa ?? null}
      responde={a && (a.id === p.geral ? a.nivel === "bloqueado" : aceitaResposta(a)) ? () => p.responde(a) : undefined}
    />;
  };

  /** The list read again whatever came of a change, and a change that did not go said. */
  const depois = (feita: Promise<unknown>) =>
    feita.then(
      () => p.mudou(),
      (e) => {
        p.avisa(String(e));
        return p.mudou();
      },
    );
  const flutua = (a: Aba, modo: api.Flutua["modo"] | "nao", quadro = a.flutua?.quadro) =>
    void depois(emOrdem(() => api.flutua(p.computador, p.workspace, a.id, modo, quadro)));

  /** A finger on a divider: the share follows it, held to what each side needs. */
  const arrasta = (d: Divisoria) => (e: PointerEvent) => {
    const tab = area.current?.getBoundingClientRect();
    if (!tab) return;
    const divisoria = e.currentTarget as HTMLElement;
    const emPx = (m: Medida, total: number) => m.f * total + m.px;
    const inicio = d.vertical ? tab.left + emPx(d.dentro.x, tab.width) : tab.top + emPx(d.dentro.y, tab.height);
    const comprimento = d.vertical ? emPx(d.dentro.w, tab.width) : emPx(d.dentro.h, tab.height);
    divisoria.setPointerCapture(e.pointerId);
    e.preventDefault();
    const move = (m: PointerEvent) => {
      const em = (d.vertical ? m.clientX : m.clientY) - inicio;
      const minimo = LADO_MIN / comprimento;
      setPartes((ps) => ({ ...ps, [d.chave]: clampShare(shareAt(em, comprimento, DIVISORIA), minimo, minimo) }));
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

  /** A finger on a floating pane's bar (`modo` "move") or corner ("tamanho"): the frame follows it, and the daemon
   *  keeps where it was let go. */
  const pega = (a: Aba, modo: "move" | "tamanho") => (e: PointerEvent) => {
    const tab = area.current?.getBoundingClientRect();
    if (!tab || !a.flutua) return;
    const alvo = e.currentTarget as HTMLElement;
    alvo.setPointerCapture(e.pointerId);
    e.preventDefault();
    // From the frame drawn: the one of a drag let go a moment ago, while the list has not said the kept one yet.
    const [x, y, w, h] = movendo?.id === a.id ? movendo.quadro : a.flutua.quadro;
    const inicio = { x: (x / 10_000) * tab.width, y: (y / 10_000) * tab.height, w: (w / 10_000) * tab.width, h: (h / 10_000) * tab.height };
    const de = { x: e.clientX, y: e.clientY };
    let quadro: [number, number, number, number] = [x, y, w, h];
    let moveu = false;
    // Counted once it moves: a touch that does not move leaves the frame of the drag before it to its own end.
    let meu = 0;
    const move = (m: PointerEvent) => {
      if (!moveu) meu = ++arrastos.current;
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
      void depois(emOrdem(() => api.flutua(p.computador, p.workspace, a.id, "mostrado", quadro))).finally(() => {
        if (arrastos.current === meu) setMovendo(null);
      });
    };
    alvo.addEventListener("pointermove", move);
    alvo.addEventListener("pointerup", solta);
    alvo.addEventListener("pointercancel", solta);
  };

  // Wide, the split's panes and the ones over it; on a phone, one pane of the split over the whole area and the ones
  // over it. A pane put away that has the keyboard is drawn over the tab as a floating one while it has it, here only:
  // put away it stays, for the computer.
  let desenhados: { id: number; quadro: Quadro; sobre?: Aba }[] = [{ id: p.focado, quadro: TUDO }];
  let divisorias: Divisoria[] = [];
  if (varios) {
    const guardadoComFoco = desenho.guardados.find((a) => a.id === p.focado);
    const porCima = (guardadoComFoco ? [...desenho.flutuantes, guardadoComFoco] : desenho.flutuantes).map((a) => ({
      id: a.id,
      quadro: doDaemon(movendo?.id === a.id ? movendo.quadro : a.flutua!.quadro),
      sobre: a,
    }));
    if (largo) {
      const disposto = dispoe(desenho.arvore, partes);
      divisorias = disposto.divisorias;
      desenhados = [...[...disposto.paineis].map(([id, quadro]) => ({ id, quadro })), ...porCima];
    } else {
      desenhados = [{ id: base, quadro: TUDO }, ...porCima];
    }
  }

  return (
    <div class={largo ? "vista-da-aba larga" : "vista-da-aba"}>
      {varios && !p.largo && (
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
      )}
      <div class="paineis" ref={area}>
        {desenhados.map(({ id, quadro, sobre }) => (
          <div
            key={id}
            class={sobre ? (id === p.focado ? "flutuante atual" : "flutuante") : "painel-caixa"}
            data-painel={id}
            role={sobre ? "group" : undefined}
            aria-label={sobre ? `Painel flutuante ${p.rotulo(sobre)}` : undefined}
            style={noQuadro(quadro)}
            onPointerDown={desenhados.length > 1 ? () => id !== p.focado && p.foca(id) : undefined}
          >
            {/* One put away, drawn here while it has the keyboard, is not moved nor sized: that would show it on the
                computer too. Its button shows it there; the other puts it back in the split. */}
            {sobre && (
              <div class="barra-do-flutuante" onPointerDown={sobre.flutua?.modo === "guardado" ? undefined : pega(sobre, "move")}>
                <span class="nome">{p.rotulo(sobre)}</span>
                {sobre.flutua?.modo === "guardado" ? (
                  <button aria-label="Mostrar sobre a aba" onPointerDown={(e) => e.stopPropagation()} onClick={() => flutua(sobre, "mostrado")}>
                    ↥
                  </button>
                ) : (
                  <button
                    aria-label="Guardar numa cápsula"
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={() => {
                      // The keyboard to the split at once, not when the list comes: drawn over it would stay till then.
                      if (id === p.focado) p.foca(paraADivisao());
                      flutua(sobre, "guardado");
                    }}
                  >
                    –
                  </button>
                )}
                <button aria-label="Voltar à divisão" onPointerDown={(e) => e.stopPropagation()} onClick={() => flutua(sobre, "nao")}>
                  ▣
                </button>
              </div>
            )}
            {painel(id)}
            {sobre && sobre.flutua?.modo !== "guardado" && (
              <div class="canto-do-flutuante" aria-hidden="true" onPointerDown={pega(sobre, "tamanho")} />
            )}
          </div>
        ))}
        {divisorias.map((d) => (
          <div
            key={`divisoria-${d.chave}`}
            class={d.vertical ? "divisoria vertical" : "divisoria"}
            role="separator"
            aria-orientation={d.vertical ? "vertical" : "horizontal"}
            aria-label="Divisória entre painéis"
            style={noQuadro(d.quadro)}
            onPointerDown={arrasta(d)}
            onDblClick={() => setPartes((ps) => ({ ...ps, [d.chave]: HALF }))}
          />
        ))}
      </div>
      {largo && desenho.guardados.length > 0 && (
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
