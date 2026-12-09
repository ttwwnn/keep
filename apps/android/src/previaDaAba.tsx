// The picture of a tab's screen in the palette (docs/android.md, "Paleta e busca"), as the computer's apps show the
// tab their list would go to: the screen with its colours, as the daemon there repaints a terminal with it, drawn by
// a terminal that is only looked at (apps/windows/src/ui/PickerPreview.tsx), its last written row in view.

import { Terminal } from "@xterm/xterm";
import { useEffect, useRef } from "preact/hooks";
import { rowsToSkip } from "@keep/ui/preview";
import * as api from "./api";
import { temaAtual } from "./terminal";

/** Smaller than the terminal's own text: a picture of one. */
const FONTE = 9;
/** How long the palette rests on a tab before its screen is asked: typing asks only for the one it stops on. */
const ESPERA_MS = 150;

/** Everything written so far has been read. */
const lido = (term: Terminal) => new Promise<void>((pronto) => term.write("", pronto));

/** The rows that do not fit the frame taken off the top of the picture, so its last written row is in view; a program
 *  on the alternate screen is a whole page drawn, whose top says what it is. */
function assenta(term: Terminal, tela: HTMLElement, quadro: HTMLElement) {
  const b = term.buffer.active;
  let ultima = -1;
  for (let y = term.rows - 1; y >= 0 && ultima < 0; y--) {
    if ((b.getLine(b.viewportY + y)?.translateToString(true) ?? "").trim() !== "") ultima = y;
  }
  const linhas = tela.querySelector<HTMLElement>(".xterm-rows");
  const altura = linhas?.children[0]?.getBoundingClientRect().height ?? 0;
  const css = getComputedStyle(quadro);
  const lugar = quadro.clientHeight - parseFloat(css.paddingTop) - parseFloat(css.paddingBottom);
  const pula = b.type === "alternate" ? 0 : rowsToSkip(ultima, altura, lugar);
  tela.style.transform = `translateY(${-((linhas?.children[pula] as HTMLElement | undefined)?.offsetTop ?? 0)}px)`;
}

export function PreviaDaAba({ computador, workspace, aba }: { computador: string; workspace: string; aba: number }) {
  const quadro = useRef<HTMLDivElement>(null);
  const tela = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);

  // One terminal for as long as the picture is up: a new one per tab would be a new one per letter typed.
  useEffect(() => {
    const css = getComputedStyle(quadro.current!);
    const t = new Terminal({
      cursorBlink: false,
      disableStdin: true,
      fontFamily: css.fontFamily,
      fontSize: FONTE,
      lineHeight: Number(css.getPropertyValue("--entrelinha-terminal")) || 1,
      scrollback: 0,
    });
    t.open(tela.current!);
    // Never a place for the keyboard: the palette's field keeps it.
    t.textarea?.setAttribute("tabindex", "-1");
    term.current = t;
    // The tab's look, on the frame too: the picture is narrower or shorter than the frame at times.
    void temaAtual().then((tema) => {
      t.options.theme = tema;
      if (quadro.current) quadro.current.style.background = tema.background ?? "";
    });
    return () => {
      t.dispose();
      term.current = null;
    };
  }, []);

  useEffect(() => {
    const t = term.current;
    const el = tela.current;
    if (!t || !el) return;
    // The last picture goes at once: a screen shown for another tab, the moment the next takes to come, is worse
    // than none.
    el.style.visibility = "hidden";
    let vivo = true;
    const espera = window.setTimeout(async () => {
      let p: api.Previa;
      try {
        p = await api.previa(computador, workspace, aba);
      } catch {
        return;
      }
      // Reset only once what was written before is read: a write still being read would land on the new screen.
      if (!vivo) return;
      await lido(t);
      if (!vivo) return;
      t.reset();
      t.resize(Math.max(2, p.colunas), Math.max(1, p.linhas));
      // The cursor hidden: a picture of a screen has no one typing in it.
      t.write(`${p.texto}\x1b[?25l`, () => {
        if (!vivo || !quadro.current) return;
        assenta(t, el, quadro.current);
        el.style.visibility = "";
      });
    }, ESPERA_MS);
    return () => {
      vivo = false;
      clearTimeout(espera);
    };
  }, [computador, workspace, aba]);

  return (
    <div class="paleta-previa" ref={quadro} aria-hidden="true">
      <div class="paleta-tela" ref={tela} />
    </div>
  );
}
