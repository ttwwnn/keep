// The keys bar over the keyboard (teclas.ts): one row that scrolls sideways. A key never takes the focus, so the
// keyboard stays up; Ctrl and Alt stay lit until the next key; the joystick sends arrows while the finger is held
// away from where it landed, faster the farther it goes.

import { useRef } from "preact/hooks";
import type { Seta, Tecla } from "./teclas";

export interface Mods {
  ctrl: boolean;
  alt: boolean;
}

interface Props {
  teclas: Tecla[];
  mods: Mods;
  aperta: (t: Tecla) => void;
  seta: (s: Seta) => void;
}

export function BarraDeTeclas({ teclas, mods, aperta, seta }: Props) {
  return (
    // The mouse event a touch ends in would move the focus to the key: kept on the terminal.
    <div class="teclas" role="toolbar" aria-label="Teclas" onMouseDown={(e) => e.preventDefault()}>
      {teclas.map((t, i) =>
        t.tipo === "joystick" ? (
          <Joystick key={i} seta={seta} />
        ) : (
          <button
            key={i}
            type="button"
            tabIndex={-1}
            class={t.tipo === "mod" && mods[t.mod] ? "tecla ligada" : "tecla"}
            aria-pressed={t.tipo === "mod" ? mods[t.mod] : undefined}
            onClick={() => aperta(t)}
          >
            {t.rotulo}
          </button>
        ),
      )}
    </div>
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
