// A tab on the screen: xterm.js fed by the tab's events, what is typed sent to it, and its size the screen's. Over
// the keyboard, the keys bar (barra.tsx), whose Compor opens the compose box (compor.tsx); two fingers on the
// terminal change its font; the theme is the phone's.

import { useEffect, useRef, useState } from "preact/hooks";
import { Terminal, type ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { anexa, cola, copia, protege, type Anexada } from "./api";
import { BarraDeTeclas, type Mods } from "./barra";
import { CaixaDeComposicao } from "./compor";
import { ALCANCE, type Pergunta, Vista, escolhe, perguntaNaTela } from "./pergunta";
import { pedeSenha } from "./senha";
import { FONTE, comModificadores, fontePincada, seta, type Seta, type Tecla } from "./teclas";
import { abreSobreposta, esqueceSobreposta } from "./voltar";

export const FUNDO = "#282c34";

/** The terminal's colours: the dark one is xterm's own on the app's ground; the light one, Keep Claro's (GitHub
 *  Light's palette on white, its "yellow" a dark brown to read there), as in apps/windows/src/theme.ts. */
const ESCURO: ITheme = { background: FUNDO };
const CLARO: ITheme = {
  background: "#ffffff",
  foreground: "#1f2328",
  cursor: "#1f2328",
  cursorAccent: "#ffffff",
  selectionBackground: "#b4d5ff",
  selectionForeground: "#1f2328",
  black: "#24292f",
  red: "#cf222e",
  green: "#116329",
  yellow: "#4d2d00",
  blue: "#0969da",
  magenta: "#8250df",
  cyan: "#1b7c83",
  white: "#6e7781",
  brightBlack: "#57606a",
  brightRed: "#a40e26",
  brightGreen: "#1a7f37",
  brightYellow: "#633c01",
  brightBlue: "#218bff",
  brightMagenta: "#a475f9",
  brightCyan: "#3192aa",
  brightWhite: "#8c959f",
};

interface Props {
  computador: string;
  nomeDoComputador: string;
  workspace: string;
  aba: number;
  teclas: Tecla[];
  visivel: boolean;
}

/** What the bar over the terminal says: nothing while the tab is live. */
type Aviso = { texto: string; fim: boolean } | null;

/** The terminal's text, history first, a line the screen wrapped joined back to the one it came from. */
function textoDaTela(term: Terminal): string {
  const b = term.buffer.active;
  const linhas: string[] = [];
  for (let i = 0; i < b.length; i++) {
    const l = b.getLine(i);
    if (!l) continue;
    const t = l.translateToString(!b.getLine(i + 1)?.isWrapped);
    if (l.isWrapped && linhas.length > 0) linhas[linhas.length - 1] += t;
    else linhas.push(t);
  }
  while (linhas.length > 0 && linhas[linhas.length - 1] === "") linhas.pop();
  return linhas.join("\n");
}

export function TelaDaAba({ computador, nomeDoComputador, workspace, aba, teclas, visivel }: Props) {
  const caixa = useRef<HTMLDivElement>(null);
  const mostrando = useRef(visivel);
  mostrando.current = visivel;
  const mudouVisibilidade = useRef<(() => void) | null>(null);
  const [tipografia, setTipografia] = useState<{ fontFamily: string; lineHeight: number } | null>(null);
  const [aviso, setAviso] = useState<Aviso>({ texto: `Abrindo a aba em ${nomeDoComputador}…`, fim: false });
  const [mods, setMods] = useState<Mods>({ ctrl: false, alt: false });
  const [copiando, setCopiando] = useState<string | null>(null);
  const [compondo, setCompondo] = useState(false);
  // A question of the Claude or the Codex at the bottom of the screen: its options as buttons over the bar.
  const [pergunta, setPergunta] = useState<Pergunta | null>(null);
  const areaDeCopia = useRef<HTMLTextAreaElement>(null);
  // What the bar and the compose box do, given by the terminal once it is up.
  const acoes = useRef<{
    aperta: (t: Tecla) => void;
    seta: (s: Seta) => void;
    envia: (texto: string) => void;
    colagem: () => boolean;
    escolhe: (n: number) => void;
  } | null>(null);

  useEffect(() => {
    const css = getComputedStyle(caixa.current!);
    const fontFamily = css.fontFamily;
    const lineHeight = Number(css.getPropertyValue("--entrelinha-terminal"));
    let vivo = true;
    // Measure the actual font from the APK, not the fallback before the face is ready.
    void Promise.allSettled([400, 700].map((peso) => document.fonts.load(`${peso} 13px ${fontFamily}`))).then(() => {
      if (vivo) setTipografia({ fontFamily, lineHeight });
    });
    return () => { vivo = false; };
  }, []);

  useEffect(() => {
    if (!tipografia) return;
    const claro = matchMedia("(prefers-color-scheme: light)");
    const term = new Terminal({
      ...tipografia,
      fontSize: Number(localStorage.getItem(FONTE)) || 13,
      cursorBlink: true,
      scrollback: 10000,
      theme: claro.matches ? CLARO : ESCURO,
    });
    const ajuste = new FitAddon();
    term.loadAddon(ajuste);
    term.open(caixa.current!);
    // The keyboard hands each key as typed: no suggestions over the terminal and no word composed before it reaches
    // the shell (Chromium tells Android TYPE_TEXT_FLAG_NO_SUGGESTIONS for autocomplete="off", which xterm.js does not
    // set). Composed words came back changed, a letter of an earlier word put into the next.
    term.textarea?.setAttribute("autocomplete", "off");
    ajuste.fit();
    const mudouOTema = () => (term.options.theme = claro.matches ? CLARO : ESCURO);
    claro.addEventListener("change", mudouOTema);

    let aberta: Anexada | null = null;
    let fechada = false;
    let protegida = false;
    const codificador = new TextEncoder();

    // While the cursor sits after a prompt for a secret, nothing of the screen may be captured.
    const confereSenha = () => {
      const b = term.buffer.active;
      const linha = b.getLine(b.baseY + b.cursorY)?.translateToString(false, 0, b.cursorX) ?? "";
      const pede = pedeSenha(linha);
      if (pede !== protegida) {
        protegida = pede;
        void protege(pede).catch(() => {});
      }
    };
    term.onWriteParsed(confereSenha);

    // The question read on the screen (its live lines, also with the history scrolled into view) and in the history
    // just over it: the same however tall the screen is.
    const lePergunta = () => {
      const b = term.buffer.active;
      const linha = (y: number) => b.getLine(y)?.translateToString(true) ?? "";
      const de = Math.max(0, b.baseY - ALCANCE);
      const historia = Array.from({ length: b.baseY - de }, (_, i) => linha(de + i));
      return perguntaNaTela(Array.from({ length: term.rows }, (_, i) => linha(b.baseY + i)), historia);
    };
    const vista = new Vista();
    // The buttons follow the pointer too, which does not make the question another one.
    let mostrada = "";
    const conferePergunta = () => {
      const p = lePergunta();
      vista.muda(p, performance.now());
      const texto = JSON.stringify(p);
      if (texto !== mostrada) {
        mostrada = texto;
        setPergunta(p);
      }
    };
    term.onWriteParsed(conferePergunta);
    // A screen of another width wraps the lines again, and nothing is written to it: read again.
    term.onResize(conferePergunta);

    const tamanho = () => (mostrando.current && document.visibilityState === "visible" ? [term.cols, term.rows] : [0, 0]);
    // False with no tab to write to yet.
    const manda = (dados: string) => {
      if (!aberta) return false;
      aberta.escreve(codificador.encode(dados));
      return true;
    };

    // Ctrl and Alt of the bar go to the next key, from the bar or typed; what xterm sends by itself (a sequence, a
    // paste) goes as it is and leaves them lit.
    let presas: Mods = { ctrl: false, alt: false };
    const prende = (m: Mods) => {
      presas = m;
      setMods(m);
    };
    const solta = () => {
      if (presas.ctrl || presas.alt) prende({ ctrl: false, alt: false });
    };
    term.onData((d) => {
      if ((presas.ctrl || presas.alt) && [...d].length === 1) {
        d = comModificadores(d, presas.ctrl, presas.alt);
        solta();
      }
      manda(d);
    });
    term.onBinary((d) => aberta?.escreve(Uint8Array.from(d, (c) => c.charCodeAt(0) & 0xff)));

    const umaSeta = (s: Seta) => {
      manda(seta(s, term.modes.applicationCursorKeysMode, presas.ctrl, presas.alt));
      solta();
    };
    // An option chosen. The question read again first: one gone or changed since the buttons showed, one drawn a
    // moment ago, or one answered already is not answered (Vista). Then the pointer taken to it one arrow at a time,
    // each after the screen shows the one before, and Enter with the pointer on it (escolhe).
    let escolhendo = false;
    const escolheOpcao = async (n: number) => {
      const p = lePergunta();
      if (escolhendo || !p || !vista.responde(p, n, performance.now())) return;
      escolhendo = true;
      solta();
      try {
        if (await escolhe(p, n, lePergunta, manda, (s) => seta(s, term.modes.applicationCursorKeysMode))) vista.respondeu();
      } finally {
        escolhendo = false;
      }
    };

    acoes.current = {
      escolhe: (n) => void escolheOpcao(n),
      seta: umaSeta,
      // The box's text as a paste, then the Enter. A program in bracketed paste takes it whole; without that mode
      // each line goes as an Enter of its own, which the box says before it sends (`colagem`).
      colagem: () => term.modes.bracketedPasteMode,
      envia: (texto) => {
        solta();
        term.paste(texto);
        manda("\r");
      },
      aperta: (t) => {
        switch (t.tipo) {
          case "mod":
            prende({ ...presas, [t.mod]: !presas[t.mod] });
            break;
          case "texto":
            manda(comModificadores(t.dados, presas.ctrl, presas.alt));
            solta();
            break;
          case "seta":
            umaSeta(t.seta);
            break;
          case "acao":
            if (t.acao === "compor") {
              solta();
              abreSobreposta(() => {
                setCompondo(false);
                term.focus();
              });
              setCompondo(true);
            } else if (t.acao === "colar") {
              // What is pasted goes as it is: a Ctrl or Alt lit before it is let go.
              solta();
              void cola().then((texto) => texto && term.paste(texto), avisaPorUmTempo);
            } else if (term.hasSelection()) {
              void copia(term.getSelection()).then(() => term.clearSelection(), avisaPorUmTempo);
            } else {
              abreSobreposta(() => {
                setCopiando(null);
                term.focus();
              });
              setCopiando(textoDaTela(term));
            }
            break;
          case "joystick":
            break;
        }
      },
    };

    const [cols, rows] = tamanho();
    void anexa(computador, workspace, aba, cols, rows, (e) => {
      switch (e.tipo) {
        case "tela":
          // The whole screen, history first: what was here goes, so nothing is there twice. A question on it is a new
          // one: an Enter sent before the drop may not have got there.
          term.reset();
          vista.esquece();
          term.write(e.dados);
          setAviso(null);
          break;
        case "saida":
          term.write(e.dados);
          break;
        case "caiu":
          setAviso({ texto: `Sem conexão com ${nomeDoComputador}: refazendo… (${e.motivo})`, fim: false });
          break;
        case "acabou":
          setAviso({ texto: "Esta aba terminou.", fim: true });
          break;
        case "erro":
          setAviso({ texto: e.motivo, fim: true });
          break;
        case "anexada":
          break;
      }
    }).then(
      (a) => {
        aberta = a;
        if (fechada) a.fecha();
        else reajusta();
      },
      (e) => setAviso({ texto: String(e), fim: true }),
    );

    const reajusta = () => {
      if (mostrando.current) ajuste.fit();
      const [c, r] = tamanho();
      aberta?.tamanho(c, r);
    };
    mudouVisibilidade.current = reajusta;
    const observador = new ResizeObserver(reajusta);
    observador.observe(caixa.current!);
    document.addEventListener("visibilitychange", reajusta);

    // Two fingers: the font follows them, from 8 to 32 px, and is kept for the next tab. Caught before xterm, which
    // would scroll with them.
    let pinca: { distancia: number; fonte: number } | null = null;
    const distancia = (e: TouchEvent) =>
      Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);
    const comeca = (e: TouchEvent) => {
      if (e.touches.length !== 2) return;
      pinca = { distancia: distancia(e), fonte: term.options.fontSize ?? 13 };
      e.stopPropagation();
    };
    const move = (e: TouchEvent) => {
      if (!pinca || e.touches.length !== 2) return;
      e.preventDefault();
      e.stopPropagation();
      const fonte = fontePincada(pinca.fonte, pinca.distancia, distancia(e));
      if (fonte !== term.options.fontSize) {
        term.options.fontSize = fonte;
        reajusta();
      }
    };
    const termina = (e: TouchEvent) => {
      if (!pinca || e.touches.length >= 2) return;
      pinca = null;
      localStorage.setItem(FONTE, String(term.options.fontSize));
    };
    const el = caixa.current!;
    el.addEventListener("touchstart", comeca, { capture: true, passive: true });
    el.addEventListener("touchmove", move, { capture: true, passive: false });
    el.addEventListener("touchend", termina, { capture: true });
    el.addEventListener("touchcancel", termina, { capture: true });
    if (mostrando.current) term.focus();

    return () => {
      fechada = true;
      acoes.current = null;
      mudouVisibilidade.current = null;
      esqueceSobreposta();
      observador.disconnect();
      claro.removeEventListener("change", mudouOTema);
      document.removeEventListener("visibilitychange", reajusta);
      aberta?.fecha();
      term.dispose();
      if (protegida) void protege(false).catch(() => {});
    };
  }, [computador, workspace, aba, tipografia]);
  useEffect(() => mudouVisibilidade.current?.(), [visivel]);

  // The text to copy opens at its end, where the screen was.
  useEffect(() => {
    const t = areaDeCopia.current;
    if (copiando !== null && t) t.scrollTop = t.scrollHeight;
  }, [copiando]);

  /** A paste or a copy that did not go, said over the terminal for a moment. */
  function avisaPorUmTempo(e: unknown) {
    const texto = String(e);
    setAviso({ texto, fim: false });
    setTimeout(() => setAviso((a) => (a?.texto === texto ? null : a)), 3000);
  }

  return (
    <div class="aba">
      {aviso && <div class={aviso.fim ? "aviso fim" : "aviso"}>{aviso.texto}</div>}
      <div class="terminal" ref={caixa} />
      {pergunta && (
        // Each option the question offers: the screen above shows what it asks. A button never takes the focus, so
        // the keyboard stays up.
        <div class="pergunta" role="group" aria-label={pergunta.titulo || "Pergunta da aba"} onMouseDown={(e) => e.preventDefault()}>
          {pergunta.opcoes.map((o, n) => (
            <button
              key={n}
              type="button"
              tabIndex={-1}
              class={n === pergunta.ponteiro ? "opcao atual" : "opcao"}
              onClick={() => acoes.current?.escolhe(n)}
            >
              {o.texto}
            </button>
          ))}
        </div>
      )}
      <BarraDeTeclas
        teclas={teclas}
        mods={mods}
        aperta={(t) => acoes.current?.aperta(t)}
        seta={(s) => acoes.current?.seta(s)}
      />
      {compondo && (
        <CaixaDeComposicao
          chave={`${computador}\n${workspace}\n${aba}`}
          computador={computador}
          nomeDoComputador={nomeDoComputador}
          colagem={() => acoes.current?.colagem() ?? false}
          envia={(texto) => {
            acoes.current?.envia(texto);
            history.back();
          }}
        />
      )}
      {copiando !== null && (
        <div class="copia">
          <p class="detalhe">Toque e segure para escolher o que copiar, ou copie tudo.</p>
          <textarea readOnly value={copiando} ref={areaDeCopia} />
          <div class="acoes">
            <button class="principal" onClick={() => void copia(copiando).then(() => history.back(), avisaPorUmTempo)}>
              Copiar tudo
            </button>
            <button onClick={() => history.back()}>Fechar</button>
          </div>
        </div>
      )}
    </div>
  );
}
