// A card that floats over the terminal and is taken by its top to be moved aside (pedido de 05/12/2026: "os modais do
// keep deve ser possivel clicar e arrastar para o lado pra eu conseguir ler o que esta por tras e deve ser possivel eu
// clicar no chat para ir copiando e colando la"): the questions, the passwords, the e-mail accounts and the settings.
// The Mac's LooseSheet.swift is its twin.
//
// It does not hold the window: what is behind it takes clicks, selections and the keyboard while it is up, and a
// click back on it finds what was typed there. Let go with any of it out of the window, it comes back in
// (`sheetPlace.ts`); where it was left is kept for the window, and the next card of the kind opens there. F6 takes the
// keyboard to the card that is up and back to the terminal: Tab goes round inside the card, and in the terminal Tab
// is the shell's.

import { useLayoutEffect, useRef } from "preact/hooks";
import { Spots, clamp } from "../sheetPlace";
import { activeView } from "../store";

const spots = new Spots();
/** The field each card last had the keyboard in, for F6 to go back to. */
const lastFocus = new WeakMap<HTMLElement, HTMLElement>();

function place(card: HTMLElement, x: number, y: number): void {
  const at = clamp(
    { x, y, width: card.offsetWidth, height: card.offsetHeight },
    { x: 0, y: 0, width: window.innerWidth, height: window.innerHeight },
  );
  Object.assign(card.style, {
    position: "fixed",
    left: `${at.x}px`,
    top: `${at.y}px`,
    right: "auto",
    bottom: "auto",
    margin: "0",
  });
}

/**
 * `card` goes on the card, `grip` on what takes it — the grip at its top and its title. `open` is what makes the
 * card appear, for one that stays mounted while there is nothing to show (the questions).
 */
export function useMovable<T extends HTMLElement>(kind: string, open: unknown = true) {
  const card = useRef<T>(null);
  useLayoutEffect(() => {
    const el = card.current;
    if (!el || !open) return;
    const kept = spots.at(kind, el.offsetWidth);
    if (kept) place(el, kept.x, kept.y);
    // A window made smaller keeps a card that was moved inside it; one never moved stays where the page puts it.
    const onResize = () => {
      if (!el.style.left) return;
      const now = el.getBoundingClientRect();
      place(el, now.left, now.top);
    };
    const onFocus = (e: FocusEvent) => {
      if (e.target instanceof HTMLElement && e.target !== el) lastFocus.set(el, e.target);
    };
    window.addEventListener("resize", onResize);
    el.addEventListener("focusin", onFocus);
    return () => {
      window.removeEventListener("resize", onResize);
      el.removeEventListener("focusin", onFocus);
    };
  }, [open]);
  const onPointerDown = (e: PointerEvent) => {
    const el = card.current;
    const handle = e.currentTarget as HTMLElement;
    if (!el || e.button !== 0) return;
    e.preventDefault();
    const start = el.getBoundingClientRect();
    const dx = e.clientX - start.left;
    const dy = e.clientY - start.top;
    handle.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => place(el, m.clientX - dx, m.clientY - dy);
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      const at = el.getBoundingClientRect();
      spots.keep(kind, { x: at.left, y: at.top, width: at.width, height: at.height });
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  };
  return { card, grip: { onPointerDown } };
}

/** F6, before the terminal or the card sees it: to the card that is up, from it back to the terminal. */
export function installCardKey(): void {
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "F6" || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
      const cards = [...document.querySelectorAll<HTMLElement>("[data-movable]")];
      const card = cards[cards.length - 1];
      if (!card) return;
      e.preventDefault();
      e.stopPropagation();
      if (card.contains(document.activeElement)) {
        activeView()?.focus();
        return;
      }
      const last = lastFocus.get(card);
      const first = card.querySelector<HTMLElement>("input:not([disabled]), select:not([disabled]), textarea, button:not([disabled])");
      (last?.isConnected ? last : (first ?? card)).focus();
    },
    true,
  );
}
