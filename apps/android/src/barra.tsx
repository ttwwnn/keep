// The keys bar over the keyboard (teclas.ts): one row that scrolls sideways. A key never takes the focus, so the
// keyboard stays up; Ctrl and Alt stay lit until the next key; the joystick sends arrows while the finger is held
// away from where it landed, faster the farther it goes. At its ends, out of the scrolling: the clip and Enviar, the
// Enter that sends (a typed one breaks the line in an AI's box, teclado.ts).

import { useRef } from "preact/hooks";
import type { Seta, Tecla } from "./teclas";

export interface Mods {
  ctrl: boolean;
  alt: boolean;
}

interface Props {
  /** The clip, at the bar's start whatever its keys are: a file of the phone to the computer. Without it, the clip
   *  and Enviar are the text box's, under the bar (compor.tsx, `CaixaFixa`). */
  anexa?: () => void;
  /** In an AI's tab, whether its text box is there: Compor shows it or puts it away, and is called by what it does. */
  caixa?: boolean;
  teclas: Tecla[];
  mods: Mods;
  aperta: (t: Tecla) => void;
  seta: (s: Seta) => void;
}

export function BarraDeTeclas({ anexa, caixa, teclas, mods, aperta, seta }: Props) {
  const acesa = (t: Tecla) => (t.tipo === "mod" ? mods[t.mod] : undefined);
  const nome = (t: Tecla) =>
    t.tipo === "acao" && t.acao === "compor" && caixa !== undefined ? (caixa ? "Esconder caixa" : "Mostrar caixa") : t.rotulo;
  return (
    // The mouse event a touch ends in would move the focus to the key: kept on the terminal.
    <div class="barra-de-teclas" onMouseDown={(e) => e.preventDefault()}>
      {anexa && (
        <button type="button" tabIndex={-1} class="tecla anexar" aria-label="Anexar arquivo" onClick={anexa}>
          <ClipeIcon />
        </button>
      )}
      <div class="teclas" role="toolbar" aria-label="Teclas">
      {teclas.map((t, i) =>
        t.tipo === "joystick" ? (
          <Joystick key={i} seta={seta} />
        ) : (
          <button
            key={i}
            type="button"
            tabIndex={-1}
            class={acesa(t) ? "tecla ligada" : "tecla"}
            aria-pressed={acesa(t)}
            onClick={() => aperta(t)}
          >
            {nome(t)}
          </button>
        ),
      )}
      </div>
      {anexa && (
        <button type="button" tabIndex={-1} class="tecla enviar" aria-label="Enviar"
          onClick={() => aperta({ tipo: "texto", rotulo: "Enviar", dados: "\r" })}>
          <AviaoIcon />
        </button>
      )}
    </div>
  );
}

export function AviaoIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true" fill="currentColor">
      <path d="M2.2 15.6 16.4 9 2.2 2.4v5.1L11 9l-8.8 1.5z" />
    </svg>
  );
}

export function ClipeIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.6"
      stroke-linecap="round" stroke-linejoin="round">
      <path d="m15 8.4-6.2 6.2a3.6 3.6 0 0 1-5.1-5.1l6.4-6.4a2.4 2.4 0 0 1 3.4 3.4l-6.4 6.4a1.2 1.2 0 0 1-1.7-1.7l5.7-5.7" />
    </svg>
  );
}

/** Below this, the finger has not left the joystick's middle yet. */
const FOLGA = 16;

function Joystick({ seta }: { seta: (s: Seta) => void }) {
  const arraste = useRef<{ x: number; y: number; dir?: Seta; dist: number; vez?: number } | null>(null);
  const para = () => {
    clearTimeout(arraste.current?.vez);
    arraste.current = null;
  };
  const repete = () => {
    const a = arraste.current;
    if (!a?.dir) return;
    seta(a.dir);
    a.vez = window.setTimeout(repete, Math.max(40, 220 - a.dist * 3));
  };
  return (
    <div
      class="tecla joystick"
      role="img"
      aria-label="Joystick: arraste para os lados para mandar setas"
      onPointerDown={(e) => {
        e.preventDefault();
        (e.currentTarget as Element).setPointerCapture(e.pointerId);
        arraste.current = { x: e.clientX, y: e.clientY, dist: 0 };
      }}
      onPointerMove={(e) => {
        const a = arraste.current;
        if (!a) return;
        const dx = e.clientX - a.x;
        const dy = e.clientY - a.y;
        a.dist = Math.hypot(dx, dy);
        const dir: Seta | undefined =
          a.dist < FOLGA ? undefined : Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? "C" : "D") : dy > 0 ? "B" : "A";
        if (dir === a.dir) return;
        clearTimeout(a.vez);
        a.dir = dir;
        repete();
      }}
      onPointerUp={para}
      onPointerCancel={para}
    >
      ✥
    </div>
  );
}
