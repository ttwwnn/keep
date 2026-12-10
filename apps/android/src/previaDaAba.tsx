// The picture of a tab's screen (docs/android.md, "Paleta e busca"), as the computer's apps show the tab their list
// would go to: the screen with its colours, as the daemon there repaints a terminal with it, drawn by a terminal that
// is only looked at (apps/windows/src/ui/PickerPreview.tsx), its last written row in view. In the palette, and in the
// sheet that answers a tab's question without opening it (folhaDaResposta.tsx), which reads the question on the very
// picture it shows.

import { Terminal } from "@xterm/xterm";
import { useEffect, useRef } from "preact/hooks";
import { rowsToSkip } from "@keep/ui/preview";
import * as api from "./api";
import { contraste, temaAtual } from "./terminal";

/** Smaller than the terminal's own text: a picture of one. */
const FONTE = 9;
/** How long the palette rests on a tab before its screen is asked: typing asks only for the one it stops on. */
const ESPERA_MS = 150;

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

/** A terminal only looked at, in `tela` inside the frame `quadro`, for as long as they are up, hidden until something
 *  is drawn on it. `desenha` puts a tab's screen on it, one screen at a time (a screen still being read would land on
 *  the next), and gives the rows drawn, as the tab shows them; null once the picture is gone, or hidden by `esconde`
 *  since it was asked. The same screen again is not drawn again: a picture read every moment does not blink. */
export function useRetrato(fonte = FONTE) {
  const quadro = useRef<HTMLDivElement>(null);
  const tela = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);
  const fila = useRef<Promise<unknown>>(Promise.resolve());
  const desenhada = useRef("");
  /** Counts `esconde`: a screen asked for before the last one is for a tab the picture has left. */
  const vez = useRef(0);

  // One terminal for as long as the picture is up: a new one per tab would be a new one per letter typed.
  useEffect(() => {
    const css = getComputedStyle(quadro.current!);
    const t = new Terminal({
      cursorBlink: false,
      disableStdin: true,
      fontFamily: css.fontFamily,
      fontSize: fonte,
      lineHeight: Number(css.getPropertyValue("--entrelinha-terminal")) || 1,
      scrollback: 0,
    });
    tela.current!.style.visibility = "hidden";
    t.open(tela.current!);
    // Never a place for the keyboard: the palette's field keeps it, and a sheet's buttons.
    t.textarea?.setAttribute("tabindex", "-1");
    term.current = t;
    // The tab's look, on the frame too: the picture is narrower or shorter than the frame at times.
    void temaAtual().then((tema) => {
      t.options.theme = tema;
      t.options.minimumContrastRatio = contraste(tema);
      if (quadro.current) quadro.current.style.background = tema.background ?? "";
    });
    return () => {
      t.dispose();
      term.current = null;
    };
  }, []);

  const linhas = (t: Terminal) => {
    const b = t.buffer.active;
    return Array.from({ length: t.rows }, (_, i) => b.getLine(b.baseY + i)?.translateToString(true) ?? "");
  };

  const desenha = (p: api.Previa): Promise<string[] | null> => {
    const minha = vez.current;
    const desenho = fila.current.then(
      () =>
        new Promise<string[] | null>((pronto) => {
          const t = term.current;
          const el = tela.current;
          if (!t || !el || vez.current !== minha) return pronto(null);
          const chave = `${p.colunas}x${p.linhas}\u001f${p.texto}`;
          if (chave === desenhada.current) return pronto(linhas(t));
          desenhada.current = chave;
          t.reset();
          t.resize(Math.max(2, p.colunas), Math.max(1, p.linhas));
          // The cursor hidden: a picture of a screen has no one typing in it.
          t.write(`${p.texto}\x1b[?25l`, () => {
            if (term.current !== t || !quadro.current || vez.current !== minha) return pronto(null);
            assenta(t, el, quadro.current);
            el.style.visibility = "";
            pronto(linhas(t));
          });
        }),
    );
    fila.current = desenho.catch(() => {});
    return desenho;
  };

  /** The last picture taken away at once: a screen shown for another tab, the moment the next takes to come, is
   *  worse than none. */
  const esconde = () => {
    vez.current++;
    desenhada.current = "";
    if (tela.current) tela.current.style.visibility = "hidden";
  };

  return { quadro, tela, desenha, esconde };
}

/** The palette's picture of the tab it is on. */
export function PreviaDaAba({ computador, workspace, aba }: { computador: string; workspace: string; aba: number }) {
  const { quadro, tela, desenha, esconde } = useRetrato();

  useEffect(() => {
    esconde();
    let vivo = true;
    const espera = window.setTimeout(async () => {
      const p = await api.previa(computador, workspace, aba).catch(() => null);
      if (vivo && p) await desenha(p);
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
