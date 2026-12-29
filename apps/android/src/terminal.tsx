// A tab on the screen: xterm.js fed by the tab's events, what is typed sent to it, and its size the screen's. Over
// the keyboard, the keys bar (barra.tsx), whose Compor opens the compose box (compor.tsx); two fingers on the
// terminal change its font; the theme is the phone's.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Terminal, type ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon, type ISearchDecorationOptions, type ISearchOptions } from "@xterm/addon-search";
import { showLine } from "@keep/ui/reveal";
import { around, rangeOf, reachesEdge } from "@keep/ui/lines";
import { addressesIn } from "@keep/ui/urls";
import { keysOf } from "@keep/ui/copyMode";
import {
  copyModeKey,
  copyModeStatus,
  dragTo,
  endCopyMode,
  grabHandle,
  holdAt,
  inCopyMode,
  letGo,
  placeCursor,
  pressCopyKey,
  readRows,
  rollHeld,
  rowsCame,
  rowsOf,
  startCopyMode,
  type TermView,
} from "@keep/ui/copyModeView";
import "@xterm/xterm/css/xterm.css";
import { abreLink, anexa, cola, copia, protege, type Anexada } from "./api";
import { arquivoDaImagem, caminhoTocado, imagemTocada } from "./caminhos";
import { BarraDeTeclas, type Mods } from "./barra";
import {
  CaixaDeComposicao, CaixaFixa, Envios, type Recusa, anexa as anexaArquivos, campoDaCaixa, doSeletor, poeNaCaixa, recebeCaminhos,
} from "./compor";
import { fileirasDaCaixa, leCaixa, linhasDaTela, ondeComeca } from "./caixaDaIa";
import { escritoAqui, espelha, inteiro, linhaALinha, mesmoTexto, muda, ouve, rascunho } from "./composicao";
import { Costura } from "./costura";
import { aspasDoShell } from "./arquivos";
import { guardaOFundo } from "./encolher";
import { desenhaMiniaturas, juntaAsMarcas, Miniaturas, temMiniatura } from "./miniaturas";
import { ehRegua, mapaDaGrade, recuo } from "./reflui";
import { ALCANCE, type Pergunta, Vista, escolhe, faltaAltura, perguntaNaTela } from "./pergunta";
import { pedeSenha } from "./senha";
import { FONTE_MIN, comModificadores, ehAviso, ehMouseSemLugar, fonteNaGrade, fontePincada, seta, type Seta, type Tecla } from "./teclas";
import { espelhaOTeclado, trocaDoEnter } from "./teclado";
import { MUDOU, coresDoTema, fonteAtual, fonteDaAba, guardaFonteDaAba, temaEscolhido } from "./aparencia";
import { abreSobreposta, esqueceSobreposta, temSobreposta } from "./voltar";

export const FUNDO = "#282c34";

/** How much of its speed the history keeps each millisecond it slides on after the finger: about a second to stop. */
const ATRITO = 0.997;
/** The fastest it slides on, in px/ms: a flick as fast as a phone's list goes. */
const VELOCIDADE_MAX = 8;

/** The person's messages in Keep Escuro (Claude Code's dark-ansi brightBlack), as on the computer. */
const VERDE_LIMAO = "#a3e635";

/** The terminal's colours, as in apps/windows/src/theme.ts: the dark one, Keep Escuro's palette (Ghostty's, with the
 *  person's messages lime and the secondary text #fafafa) on the app's ground; the light one, Keep Claro's (GitHub
 *  Light's palette on white, its "yellow" a dark brown to read there). Until 0.3.266 the dark one was xterm's own,
 *  and the person's messages came out grey. */
const ESCURO: ITheme = {
  background: FUNDO,
  foreground: "#fafafa",
  cursor: "#ffffff",
  cursorAccent: FUNDO,
  selectionBackground: "rgba(255, 255, 255, 0.26)",
  black: "#1d1f21",
  red: "#cc6666",
  green: "#b5bd68",
  yellow: "#f0c674",
  blue: "#81a2be",
  magenta: "#b294bb",
  cyan: "#8abeb7",
  white: "#fafafa",
  brightBlack: VERDE_LIMAO,
  brightRed: "#d54e53",
  brightGreen: "#b9ca4a",
  brightYellow: "#e7c547",
  brightBlue: "#7aa6da",
  brightMagenta: "#c397d8",
  brightCyan: "#70c0b1",
  brightWhite: "#fafafa",
};

/** The letter on the lime turns dark where white does not read on it (apps/windows/src/terminals.ts, `contrastFor`). */
export const contraste = (tema: ITheme) => (tema.brightBlack === VERDE_LIMAO ? 4.5 : 1);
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

/** The terminals' colours now: the theme chosen in Aparência, else the phone's light or dark. */
export async function temaAtual(): Promise<ITheme> {
  const padrao = matchMedia("(prefers-color-scheme: light)").matches ? CLARO : ESCURO;
  const nome = temaEscolhido();
  if (!nome) return padrao;
  return coresDoTema(nome).then((cores) => cores ?? padrao, () => padrao);
}

/** The search's marks, read on each ground: the matches a muted amber, the one the search is on a bright one. */
const BUSCA_ESCURA: ISearchDecorationOptions = {
  matchBackground: "#4d4117",
  activeMatchBackground: "#7a661c",
  matchOverviewRuler: "#888888",
  activeMatchColorOverviewRuler: "#ffaa00",
};
const BUSCA_CLARA: ISearchDecorationOptions = {
  matchBackground: "#fff0b3",
  activeMatchBackground: "#ffd60a",
  matchOverviewRuler: "#888888",
  activeMatchColorOverviewRuler: "#ffaa00",
};

/** A line of this tab's history to put on the screen and mark (a hit of the search in all tabs), once: `id` says
 *  which request it is, so that a screen that comes again (a reconnection) does not go back to it. */
export interface Revelar {
  id: number;
  texto: string;
  linha: number;
  total: number;
  /** Where the match is in `texto`, in characters. */
  trecho: [number, number];
}

/** The event that opens the search bar of the pane with the keyboard (the palette's "Buscar neste painel"). */
export const BUSCAR_NO_PAINEL = "keep-buscar-no-painel";
/** The event that puts the pane with the keyboard in copy mode (the palette's "Modo de cópia"). */
export const MODO_DE_COPIA = "keep-modo-de-copia";
/** The event that types a text into the pane with the keyboard, as a paste (a file's path from the conversation's
 *  files): its `detail` is the text. */
export const POR_NA_ABA = "keep-por-na-aba";
/** The event that opens the sheet of a file or folder of the computer whose path was tapped in a tab: its `detail` is
 *  `{ computador, workspace, aba, caminho, pasta }`. */
export const ABRIR_CAMINHO = "keep-abrir-caminho";
/** How long the computer has to say a tapped path is there before the tap is let go. */
const ESPERA_DO_CAMINHO = 5000;
/** How long a finger stays still on the terminal before it chooses text (copy mode, from where it is held). */
const SEGURAR_MS = 450;
/** The least between two sizes a pinch gives the tab. */
const PINCA_MS = 150;
/** The rows an AI's tab keeps with its text box under the keys and the keyboard up, the top ones out of sight: with
 *  fewer, the Claude Code stops drawing parts of its own box, which is read off the screen. */
const LINHAS_DA_IA = 10;
/** How long the AI's own box is off the screen before typing goes to the tab: it draws its screen in steps. */
const SEM_A_CAIXA_MS = 400;
/** How long a text stands in the AI's own box before it is brought to the one under the keys, or that box shows: a
 *  message on its way only passes by it. */
const PASSAGEM_MS = 500;
/** How long a text brought from the AI's box stays erased here before it is erased there: one chosen whole to be
 *  written over is empty for a moment. */
const APAGADO_MS = 1000;
/** How long the rows the AI's own box takes stay another number before the tab's size changes with them. */
const FILEIRAS_MS = 300;
/** How long a program has to answer a turn of the wheel while text is chosen, and how long its output stops before
 *  the screen is read: a frame may come in two pieces. */
const RODA_MS = 700;
const QUIETO_MS = 40;
/** How often the screen rolls a line under a finger held past its top or foot, choosing text. */
const BORDA_MS = 80;

/** The keys of copy mode on a phone, over the keyboard's place: what each shows, the vim keys it presses
 *  (`keysOf`), and what a screen reader says. A finger on the terminal puts the cursor there. */
const TECLAS_DA_COPIA: [string, string, string][] = [
  ["←", "h", "Esquerda"],
  ["↓", "j", "Abaixo"],
  ["↑", "k", "Acima"],
  ["→", "l", "Direita"],
  ["w", "w", "Palavra seguinte"],
  ["b", "b", "Palavra anterior"],
  ["0", "0", "Começo da linha"],
  ["$", "$", "Fim da linha"],
  ["⇞", "<C-b>", "Uma tela acima"],
  ["⇟", "<C-f>", "Uma tela abaixo"],
  ["Seleção", "v", "Selecionar por caractere"],
  ["Linhas", "V", "Selecionar por linha"],
  ["Bloco", "<C-v>", "Selecionar em bloco"],
  ["Copiar", "y", "Copiar a seleção e sair"],
  ["Sair", "<Esc>", "Sair do modo de cópia"],
];

interface Props {
  computador: string;
  nomeDoComputador: string;
  workspace: string;
  aba: number;
  teclas: Tecla[];
  visivel: boolean;
  /** The pane with the keyboard, of the tab's panes on the screen: only it shows the keys bar, a question's buttons,
   *  the compose box and the text to copy. One alone on the screen always is. */
  focado?: boolean;
  /** A line to show once the tab's screen has come: put on the screen and marked. */
  revelar?: Revelar | null;
  /** Told once the line was shown: the request is spent. */
  revelou?: (id: number) => void;
  /** Where the tab's shell is on the computer, as its list says; empty when it does not say. */
  pasta?: string;
  /** The AI the computer found in the tab (`ia.programa`: claude, codex), as its list says; null with none. */
  programa?: string | null;
  /** Opens the sheet that answers what the tab declared it waits for; undefined with nothing to answer. */
  responde?: () => void;
}

/** What the bar over the terminal says: nothing while the tab is live. */
type Aviso = { texto: string; fim: boolean } | null;

/** The terminal's text, history first, a line the screen wrapped joined back to the one it came from; without the
 *  screen's rows that are not drawn (`fora`). */
function textoDaTela(term: Terminal, fora: number[]): string {
  const b = term.buffer.active;
  const linhas: string[] = [];
  for (let i = 0; i < b.length; i++) {
    const l = b.getLine(i);
    if (!l || fora.includes(i - b.baseY)) continue;
    const t = l.translateToString(!b.getLine(i + 1)?.isWrapped);
    if (l.isWrapped && linhas.length > 0) linhas[linhas.length - 1] += t;
    else linhas.push(t);
  }
  while (linhas.length > 0 && linhas[linhas.length - 1] === "") linhas.pop();
  return linhas.join("\n");
}

/** A line of the tab's history on the screen, and marked for a moment (packages/ui/reveal.ts). */
function mostraLinha(term: Terminal, ir: Revelar) {
  const claro = matchMedia("(prefers-color-scheme: light)").matches;
  const look = { search: claro ? BUSCA_CLARA : BUSCA_ESCURA, terminal: term.options.theme ?? {} };
  showLine(term, { text: ir.texto, line: ir.linha, total: ir.total, span: ir.trecho }, look);
}

export function TelaDaAba({
  computador, nomeDoComputador, workspace, aba, teclas, visivel, focado = true, revelar = null, revelou, pasta = "",
  programa = null, responde,
}: Props) {
  const pastaDaAba = useRef(pasta);
  pastaDaAba.current = pasta;
  const programaDaAba = useRef(programa);
  programaDaAba.current = programa;
  // The rows' flow looked at again, for a program the list found after the screen came.
  const refazOFluxo = useRef<(() => void) | null>(null);
  useEffect(() => refazOFluxo.current?.(), [programa]);
  const caixa = useRef<HTMLDivElement>(null);
  const mostrando = useRef(visivel);
  mostrando.current = visivel;
  const comFoco = useRef(focado);
  comFoco.current = focado;
  const terminal = useRef<Terminal | null>(null);
  const mudouVisibilidade = useRef<(() => void) | null>(null);
  const [tipografia, setTipografia] = useState<{ fontFamily: string; lineHeight: number } | null>(null);
  const [aviso, setAviso] = useState<Aviso>({ texto: `Abrindo a aba em ${nomeDoComputador}…`, fim: false });
  const [mods, setMods] = useState<Mods>({ ctrl: false, alt: false });
  const [copiando, setCopiando] = useState<string | null>(null);
  const [compondo, setCompondo] = useState(false);
  // The text box of a tab with an AI, under the keys (CaixaFixa): there while what is typed is for the AI's own box.
  const ia = programa === "claude" || programa === "codex";
  const [naCaixa, setNaCaixa] = useState(false);
  // Copy mode (packages/ui/copyModeView.ts): what it says of itself while on; its keys in the bar's place, unless a
  // held finger opened it (`peloToque`): then the keys bar stays, as the keyboard does.
  const [estadoDaCopia, setEstadoDaCopia] = useState<string | null>(null);
  const [copiaPeloToque, setCopiaPeloToque] = useState(false);
  const vistaDaCopia = useRef<TermView | null>(null);
  // The search bar over the terminal: what is looked for, and whether it was found.
  const [busca, setBusca] = useState<{ texto: string; achou: boolean | null } | null>(null);
  // The request to show a line, and the one already shown: each request once, however often the screen comes.
  const revela = useRef(revelar);
  revela.current = revelar;
  const jaRevelada = useRef<number | null>(null);
  const avisaRevelou = useRef(revelou);
  avisaRevelou.current = revelou;
  // Whether the tab's screen came: a line asked for after it is shown at once.
  const pintou = useRef(false);
  // A question of the Claude or the Codex at the bottom of the screen: its options as buttons over the bar.
  const [pergunta, setPergunta] = useState<Pergunta | null>(null);
  // Whether the question's buttons are up, for reajusta.
  const comBotoes = useRef(false);
  comBotoes.current = focado && pergunta !== null;
  const areaDeCopia = useRef<HTMLTextAreaElement>(null);
  const chave = `${computador}\n${workspace}\n${aba}`;
  // What the bar and the compose box do, given by the terminal once it is up.
  const acoes = useRef<{
    aperta: (t: Tecla) => void;
    seta: (s: Seta) => void;
    envia: (texto: string) => void;
    enviaNaIa: (texto: string, insiste: boolean) => Promise<Recusa | null>;
    direto: (tecla: string) => boolean;
    comModificador: (letra: string) => boolean;
    colagem: () => boolean;
    escolhe: (n: number) => void;
    procura: (texto: string, para: 1 | -1, incremental?: boolean) => boolean;
    largaBusca: () => void;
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
      // The search's marks and the mark of a line gone to are decorations, a proposed part of xterm.js.
      allowProposedApi: true,
      ...tipografia,
      fontSize: fonteDaAba(chave) ?? fonteAtual(),
      cursorBlink: true,
      // The computer's own (GhosttyApp.swift, `cursor-style = bar`), until a program asks for another.
      cursorStyle: "bar",
      scrollback: 10000,
      theme: claro.matches ? CLARO : ESCURO,
      minimumContrastRatio: contraste(claro.matches ? CLARO : ESCURO),
      // A link a program draws behind its text (OSC 8; Claude Code's are), tapped: in the phone's browser. Without
      // this, xterm.js asks with a dialog and opens it in the app's own page, which it takes the place of. Only http
      // and https reach here (xterm.js's own rule without allowNonHttpProtocols).
      linkHandler: { activate: (_e, url) => void abreLink(url).catch(avisaPorUmTempo) },
    });
    const ajuste = new FitAddon();
    term.loadAddon(ajuste);
    const procura = new SearchAddon({ highlightLimit: 2000 });
    term.loadAddon(procura);
    const opcoesDaBusca = (): ISearchOptions => ({ decorations: claro.matches ? BUSCA_CLARA : BUSCA_ESCURA });
    // The addresses written as plain text (as `gh` prints a pull request's), pieced back across the rows a program
    // broke them over, as on the computer (@keep/ui/urls): a tap on one opens it in the phone's browser too. Only the
    // web's: a `file:` one names a file of the computer.
    term.registerLinkProvider({
      provideLinks(y, callback) {
        const { lines, row } = around(term.buffer.active, y - 1);
        if (lines[row].text === "") return callback(undefined);
        const links = addressesIn(lines.map((l) => l.text), row, (i) => reachesEdge(lines[i], term.cols))
          .filter((hit) => /^https?:/i.test(hit.url))
          .map((hit) => ({
            range: rangeOf(lines, hit.pieces),
            text: hit.url,
            decorations: { underline: true, pointerCursor: false },
            activate: () => void abreLink(hit.url).catch(avisaPorUmTempo),
          }));
        callback(links.length > 0 ? links : undefined);
      },
    });
    // The cell measured in the DOM, where the rows are drawn: the WebView scales the page's text by Android's font size
    // (1.15 on a Galaxy S25), and an OffscreenCanvas, which xterm.js measures in when there is one, does not, so the
    // letters came out wider than their cells, over one another.
    const comCanvas = globalThis as { OffscreenCanvas?: unknown };
    const offscreen = comCanvas.OffscreenCanvas;
    comCanvas.OffscreenCanvas = undefined;
    try {
      term.open(caixa.current!);
    } finally {
      comCanvas.OffscreenCanvas = offscreen;
    }
    terminal.current = term;
    // The pictures sent to the tab, which xterm.js leaves out, read off what is written to it.
    const miniaturas = new Miniaturas();
    juntaAsMarcas(term);
    const escreve = (dados: Uint8Array, pronto?: () => void) => {
      miniaturas.le(dados);
      term.write(dados, pronto);
    };
    // The keyboard hands each key as typed: no suggestions over the terminal and no word composed before it reaches
    // the shell (Chromium tells Android TYPE_TEXT_FLAG_NO_SUGGESTIONS for autocomplete="off", which xterm.js does not
    // set). Composed words came back changed, a letter of an earlier word put into the next.
    term.textarea?.setAttribute("autocomplete", "off");
    // Gboard may suggest all the same: what it changes in the field goes to the tab as the change it is.
    const esqueceOTeclado = espelhaOTeclado(term);
    // With the AI's text box under the keys, the keyboard is the box's: whatever gives the terminal the focus (a tap,
    // a sheet closed, the copy mode left) gives it to the box. Not to choose text, which turns the keyboard off.
    let comCaixa = false;
    term.textarea?.addEventListener("focus", () => {
      if (comCaixa && term.textarea?.getAttribute("inputmode") !== "none") campoDaCaixa(chave)?.focus();
    });
    /** Whether the keyboard is the tab's: typing in it, or in its box. */
    const comOTeclado = () =>
      document.activeElement !== null &&
      (document.activeElement === term.textarea || document.activeElement === campoDaCaixa(chave));
    ajuste.fit();
    // The theme chosen in Aparência, else the phone's light or dark; the font, as Aparência or a pinch left it.
    const mudouOTema = () => void temaAtual().then((tema) => {
      term.options.theme = tema;
      term.options.minimumContrastRatio = contraste(tema);
    });
    mudouOTema();
    const mudouAAparencia = () => {
      mudouOTema();
      reajusta();
    };
    // What this pane opened over itself, forgotten when it goes (and only that: another pane may have one open).
    let sobreposta: (() => void) | null = null;
    const sobrepoe = (fecha: () => void) => {
      if (!abreSobreposta(fecha)) return false;
      sobreposta = fecha;
      return true;
    };
    // "Buscar neste painel", from the palette: the bar opens over the pane with the keyboard.
    const abreABusca = () => {
      if (!comFoco.current || !mostrando.current) return;
      solta();
      const abriu = sobrepoe(() => {
        setBusca(null);
        acoes.current?.largaBusca();
        // The keyboard back here only if this pane still has it (another one may have taken it meanwhile).
        if (comFoco.current) term.focus();
      });
      if (abriu) setBusca({ texto: "", achou: null });
    };
    window.addEventListener(BUSCAR_NO_PAINEL, abreABusca);
    // Copy mode: back leaves it, as y and Esc do; a key of a keyboard plugged in is the mode's while it is on.
    const naCopia: TermView = { term, element: caixa.current! };
    vistaDaCopia.current = naCopia;
    term.attachCustomKeyEventHandler((ev) => {
      if (inCopyMode(naCopia) && copyModeKey(naCopia, ev)) return false;
      // Here and not in onData, where a pasted line break is an Enter too: only the typed one changes.
      const troca = trocaDoEnter(ev, programaDaAba.current, () => lePergunta() !== null);
      if (troca === null) return true;
      ev.preventDefault();
      solta();
      esqueceOTeclado();
      term.input(troca);
      return false;
    });
    // Opened by a held finger (segurou), as a phone chooses its own text, rather than by the palette or the bar.
    let peloToque = false;
    // What the tab wrote while text was chosen, written once it is left: the text stays where it was chosen, also when
    // the whole screen comes again (the computer could not keep up, in the middle of a long answer: pedido de 11/12/2026).
    let retida: Uint8Array[] = [];
    let telaRetida: Uint8Array | null = null;
    // Whether the keyboard was up as the last finger came down: Chromium's own long press takes the focus from the
    // field (its mouse focus, on what lies under the finger) before or after the hold's time.
    let tecladoNoToque = false;
    // The rows of an AI's tab pieced together while text is chosen in it and its screen rolls (`rolaAEscolha`).
    let costura: Costura | null = null;
    // What was held back, written: whether there was any.
    const soltaARetida = () => {
      const tela = telaRetida;
      telaRetida = null;
      const pedacos = retida.splice(0);
      if (tela) escreveATela(tela);
      for (const dados of pedacos) escreve(dados);
      return tela !== null || pedacos.length > 0;
    };
    const abreACopia = (toque = false) => {
      if (!comFoco.current || !mostrando.current || inCopyMode(naCopia)) return;
      solta();
      let saiu = false;
      const abriu = sobrepoe(() => {
        saiu = true;
        endCopyMode(naCopia);
      });
      if (!abriu) return;
      // The phone's keyboard goes while choosing, and comes back after if it was up: the screen is the text's. The
      // field keeps the focus, for a keyboard plugged in, which types the mode's keys; Android reads the change on focus.
      const comTeclado = toque ? tecladoNoToque : comOTeclado();
      term.textarea?.setAttribute("inputmode", "none");
      if (comTeclado) {
        campoDaCaixa(chave)?.blur();
        term.blur();
        term.focus();
      }
      peloToque = toque;
      paraOTexto(true);
      startCopyMode(naCopia, {
        copy: (texto) => copia(texto).catch(avisaPorUmTempo),
        touch: true,
        cells: () => (reflui || semADela ? mapaDaGrade(term) : null),
        foot: () => (fora.length ? { from: fora[0], hidden: fora.length } : null),
        roll: (para, linhas) => {
          if (!rolaPeloPrograma()) return false;
          void rolaAEscolha(para, linhas);
          return true;
        },
        ended: () => {
          setEstadoDaCopia(null);
          costura = null;
          paraOTexto(false);
          term.textarea?.removeAttribute("inputmode");
          if (comTeclado && comFoco.current && mostrando.current) {
            term.blur();
            term.focus();
          }
          if (!soltaARetida()) decideACaixa();
          escondeADela();
          // Left by its own keys (y, Esc): the back it put in the history goes too.
          if (!saiu) history.back();
        },
      });
      setCopiaPeloToque(toque);
      setEstadoDaCopia(copyModeStatus(naCopia));
    };
    /** Text chosen by a held finger goes with a touch elsewhere, a key or what is pasted, as a phone's own text does. */
    const largaOToque = () => {
      if (peloToque && inCopyMode(naCopia)) endCopyMode(naCopia);
    };
    const abreACopiaPelaPaleta = () => abreACopia();
    window.addEventListener(MODO_DE_COPIA, abreACopiaPelaPaleta);
    const poe = (e: Event) => {
      const texto = (e as CustomEvent<string>).detail;
      if (!comFoco.current || !mostrando.current || typeof texto !== "string") return;
      if (comCaixa && poeNaCaixa(chave, texto)) return;
      term.paste(texto);
      term.focus();
    };
    window.addEventListener(POR_NA_ABA, poe);
    // The path of a file sent from the keys bar, typed where the cursor is, apart from the word before it. Not over a
    // question or a prompt for a secret, nor in copy mode, nor with the connection down: there it waits in Compor.
    const naoRecebeCaminhos = recebeCaminhos(chave, (caminho) => {
      if (!viva || protegida || inCopyMode(naCopia) || lePergunta()) return false;
      const b = term.buffer.active;
      const antes = b.getLine(b.baseY + b.cursorY)?.translateToString(false, 0, b.cursorX) ?? "";
      solta();
      term.paste(`${/[\p{L}\p{N}]$/u.test(antes) ? " " : ""}${aspasDoShell(caminho)} `);
      return true;
    });
    claro.addEventListener("change", mudouOTema);
    window.addEventListener(MUDOU, mudouAAparencia);

    let aberta: Anexada | null = null;
    let fechada = false;
    // Whether what is typed gets to the tab: not while its connection is made again.
    let viva = false;
    let protegida = false;
    const codificador = new TextEncoder();

    // While the cursor sits after a prompt for a secret, nothing of the screen may be captured.
    const confereSenha = () => {
      const b = term.buffer.active;
      const linha = b.getLine(b.baseY + b.cursorY)?.translateToString(false, 0, b.cursorX) ?? "";
      const pede = pedeSenha(linha);
      if (pede !== protegida) {
        protegida = pede;
        void protege(term, pede).catch(() => {});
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
      return perguntaNaTela(Array.from({ length: term.rows }, (_, i) => linha(b.baseY + i)), historia, term.cols);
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
      decideACaixa(p);
      // The keyboard's room goes to the options, which come with it.
      if (p === null && comOTeclado() && faltaAltura(linhasDaTela(term))) (document.activeElement as HTMLElement).blur();
    };
    // Why typing goes to the tab with an AI in it: a command of its ("/", whose list follows each letter) until its box
    // is empty again; a question or a window of its, tapped or answered by a button, until it goes.
    let direto: "comando" | "janela" | null = null;
    // When the command began, until its first letter is seen in the AI's box.
    let comandoDesde = 0;
    let semCaixaDesde = 0;
    let relogioDaCaixa = 0;
    /** Whether the box under the keys is there: while the AI's own is on the screen, or with something written. */
    const decideACaixa = (p = lePergunta()) => {
      if (inCopyMode(naCopia) || fechada) return;
      clearTimeout(relogioDaCaixa);
      const agora = performance.now();
      const temIa = programaDaAba.current === "claude" || programaDaAba.current === "codex";
      const dentro = temIa ? leCaixa(term, programaDaAba.current) : null;
      const janela = dentro === null || p !== null;
      if (!temIa) direto = null;
      if (direto === "comando") {
        if (dentro || janela) comandoDesde = 0;
        else if (agora - comandoDesde > 5000) direto = null;
        else relogioDaCaixa = window.setTimeout(decideACaixa, 5100);
      } else if (direto === "janela" && !janela) direto = null;
      const podia = temIa && !protegida && direto === null;
      const quer = podia && (!janela || escritoAqui(rascunho(chave)));
      if (quer || !podia) semCaixaDesde = 0;
      else if (comCaixa && agora - (semCaixaDesde ||= agora) < SEM_A_CAIXA_MS) {
        relogioDaCaixa = window.setTimeout(decideACaixa, SEM_A_CAIXA_MS);
        return;
      }
      if (quer === comCaixa) return;
      comCaixa = quer;
      // To the tab before the box goes, so that the keyboard stays up.
      if (!quer && document.activeElement === campoDaCaixa(chave)) term.focus();
      setNaCaixa(quer);
      escondeADela(true);
    };
    // With the box under the keys there, the one the AI draws is not (pedido de 15/12/2026: "uma caixa de texto só"):
    // its rows (caixaDaIa.ts) are left out of the drawing here, and the grid gets as many more, which go to the
    // conversation. What is written in it, on the computer or by another tab, is brought to the one under the keys once
    // it stands still (`espelha`); only over a text of the phone's own does that box show, with its text.
    let semADela = false;
    let enviando = false;
    let escritoDesde = 0;
    let lido: string | null = null;
    let lidoDesde = 0;
    let apagadoDesde = 0;
    /** The screen's rows left out. */
    let fora: number[] = [];
    /** How many rows more than fit the grid has for them, and how many it is to have. */
    let aMais = 0;
    let pedidas = 0;
    let relogioDaDela = 0;
    let relogioDasFileiras = 0;
    const escondeADela = (ja = false) => {
      const desenhadas = term.element?.querySelector(".xterm-rows")?.children;
      if (!desenhadas || fechada) return;
      const programa = programaDaAba.current;
      // Text being chosen stays as it stands.
      if (!inCopyMode(naCopia)) {
        clearTimeout(relogioDaDela);
        const dentro = comCaixa ? leCaixa(term, programa) : null;
        const agora = performance.now();
        if (dentro !== lido) [lido, lidoDesde] = [dentro, agora];
        if (dentro !== null && !enviando) {
          if (agora - lidoDesde < PASSAGEM_MS) relogioDaDela = window.setTimeout(escondeADela, PASSAGEM_MS);
          else espelha(chave, dentro);
        }
        const r = rascunho(chave);
        const trazido = r.daIa !== undefined && dentro !== null && mesmoTexto(dentro, r.daIa);
        // Brought here and erased here: erased there.
        if (!trazido || r.texto !== "" || enviando) apagadoDesde = 0;
        else if (agora - (apagadoDesde ||= agora) < APAGADO_MS) relogioDaDela = window.setTimeout(escondeADela, PASSAGEM_MS);
        else void apagaADela();
        if (!dentro || enviando || trazido || !escritoAqui(r)) escritoDesde = 0;
        else if (agora - (escritoDesde ||= agora) < PASSAGEM_MS) relogioDaDela = window.setTimeout(escondeADela, PASSAGEM_MS);
        semADela = dentro !== null && (escritoDesde === 0 || agora - escritoDesde < PASSAGEM_MS);
        caixa.current?.classList.toggle("sem-a-dela", semADela);
      }
      fora = semADela ? fileirasDaCaixa(linhasDaTela(term), programa) : [];
      // Rolled up in the history, as many rows are left out, from the last one up, so the rest stays where it was.
      const { baseY, viewportY } = term.buffer.active;
      const some = new Set(fora.map((y) => y + baseY - viewportY));
      let passadas = fora.filter((y) => y + baseY - viewportY >= desenhadas.length).length;
      for (let i = desenhadas.length - 1; i >= 0; i--) {
        desenhadas[i].classList.toggle("da-ia", some.has(i) || (passadas > 0 && passadas-- > 0));
      }
      if (inCopyMode(naCopia) || (fora.length === pedidas && !ja)) return;
      pedidas = fora.length;
      clearTimeout(relogioDasFileiras);
      if (pedidas === aMais) return;
      // With the box under the keys come or gone, the room changes too, and the size is counted once for both.
      if (ja) aMais = pedidas;
      relogioDasFileiras = window.setTimeout(() => {
        if (inCopyMode(naCopia)) return void (pedidas = aMais);
        aMais = pedidas;
        reajusta();
      }, FILEIRAS_MS);
    };
    term.onRender(() => escondeADela());
    const naoOuveORascunho = ouve(chave, () => escondeADela());
    /** The text held where it is drawn while it is chosen: the keyboard that goes makes the room taller under it. */
    const paraOTexto = (para: boolean) => {
      const el = caixa.current;
      const dentro = term.element;
      if (!el || !dentro) return;
      if (para) el.style.setProperty("--topo", `${dentro.getBoundingClientRect().top - el.getBoundingClientRect().top + el.scrollTop}px`);
      el.classList.toggle("texto-parado", para && semADela);
    };
    term.onWriteParsed(conferePergunta);
    // A screen of another width wraps the lines again, and nothing is written to it: read again.
    term.onResize(conferePergunta);

    // While the computer in use shows the tab too, the size its window set (the core tells it, `grade`): in the tab's
    // own font, the same as when the computer does not show it, its rows flowing at the phone's width, a rule cut at
    // the side (`reflui`, reflui.ts); a program of the whole screen (vim, less) keeps its grid, the rest a finger away to
    // the side (`ampliada`). Two fingers make the font smaller down to where the lines fit the phone's width as they are
    // (`menor`, below 8 px when they need it), and bigger again; the tab keeps where they left it (fonteDaAba). Until
    // 0.3.282 the lines stood whole with the rest to the side; until 0.3.275 the tab opened where its lines fit, small;
    // 0.3.269 broke the rows themselves at the phone's width, and the program drew over them in pieces.
    let grade: [number, number] | null = null;
    // The phone's own size of the tab: what it tells, whichever one is drawn. It has it while the computer is not in use.
    let propria: [number, number] = [term.cols, term.rows];
    let ampliada = false;
    let reflui = false;
    /** The rows that only draw a rule, a frame or a picture, cut at the side, and how far each row's next lines go in. */
    const marcaAsLinhas = () => {
      const linhas = term.element?.querySelector<HTMLElement>(".xterm-rows");
      if (!reflui || !linhas) return;
      const b = term.buffer.active;
      const primeira = linhas.firstElementChild as HTMLElement | null;
      if (primeira) caixa.current?.style.setProperty("--alta", primeira.style.height);
      for (let i = 0; i < linhas.children.length; i++) {
        const texto = b.getLine(b.viewportY + i)?.translateToString(true) ?? "";
        const el = linhas.children[i] as HTMLElement;
        el.classList.toggle("regua", ehRegua(texto) || temMiniatura(texto));
        el.style.setProperty("--recuo", `${recuo(texto)}ch`);
      }
    };
    /** The rows flow while the computer's grid is wider than the phone and holds text, not a program's whole screen.
     *  The Claude Code's and the Codex's whole screen is text too: rows of the conversation, not a layout as vim's or
     *  less's (since its 2.1.346 the Claude Code draws in the alternate screen, and the tab a Mac window showed stood
     *  cut at the phone's side, pedido de 11/12/2026). */
    const ajustaOFluxo = () => {
      const deTexto = term.buffer.active.type === "normal" || programaDaAba.current === "claude" || programaDaAba.current === "codex";
      const agora = !!grade && ampliada && deTexto;
      if (agora !== reflui) {
        reflui = agora;
        caixa.current?.classList.toggle("reflui", agora);
        if (agora) caixa.current!.scrollLeft = 0;
      }
      marcaAsLinhas();
      mostraAsMiniaturas();
    };
    const mostraAsMiniaturas = () => desenhaMiniaturas(term, miniaturas, reflui);
    term.onRender(marcaAsLinhas);
    // At every row drawn again, before the page shows it: xterm.js draws them all too with the focus come or gone and
    // with a selection, which onRender does not say.
    const redesenhadas = new MutationObserver(mostraAsMiniaturas);
    redesenhadas.observe(term.element!.querySelector(".xterm-rows")!, { childList: true, subtree: true });
    term.buffer.onBufferChange(ajustaOFluxo);
    refazOFluxo.current = () => {
      ajustaOFluxo();
      decideACaixa();
    };
    // While the rows flow, what a program that asked for the mouse is told (a tap, the finger's wheel) is of the cell
    // under the finger as it is drawn: xterm.js counts cells from the screen's corner in the grid's measures, and the
    // flowing rows are taller than that.
    const naGradeDoXterm = (x: number, y: number) => {
      const tela = term.element?.querySelector<HTMLElement>(".xterm-screen");
      const sob = (reflui || semADela) && tela ? mapaDaGrade(term)?.at(x, y) : null;
      if (!tela || !sob) return { x, y };
      const r = tela.getBoundingClientRect();
      const largura = parseFloat(tela.style.width) / term.cols || 8;
      const altura = parseFloat(tela.style.height) / term.rows || largura * 2;
      return { x: r.left + (sob.col + 0.5) * largura, y: r.top + (sob.row + 0.5) * altura };
    };
    const levaOMouse = (e: MouseEvent) => {
      if (!(reflui || semADela) || !e.isTrusted || term.modes.mouseTrackingMode === "none") return;
      e.stopImmediatePropagation();
      e.preventDefault();
      const { x, y } = naGradeDoXterm(e.clientX, e.clientY);
      e.target?.dispatchEvent(new MouseEvent(e.type, {
        bubbles: true, cancelable: true, clientX: x, clientY: y, button: e.button, buttons: e.buttons, detail: e.detail,
        ctrlKey: e.ctrlKey, altKey: e.altKey, shiftKey: e.shiftKey, metaKey: e.metaKey,
      }));
    };
    const EVENTOS_DO_MOUSE = ["mousedown", "mousemove", "mouseup", "click"] as const;
    for (const t of EVENTOS_DO_MOUSE) term.element?.addEventListener(t, levaOMouse, { capture: true });
    // Two fingers on the terminal: how far apart they started and the middle between them, the font then, and the
    // one they ask for now.
    let pinca: { distancia: number; x: number; y: number; fonte: number; pede: number } | null = null;
    /** The tab's font: as it was pinched to, else Aparência's. */
    const fonteNoCelular = () => fonteDaAba(chave) ?? fonteAtual();
    // The cursor's row in view on the computer's screen, where the prompt and the newest lines are, from when it is
    // laid out (opened, the keyboard up or down) until a finger moves it: it stood at the top, or where the phone's own
    // screen had the cursor before the computer's came (Android brings the keyboard's field into view, and xterm.js
    // keeps that field at the cursor), the prompt a finger away below.
    let seguindo = false;
    let quadroDoCursor = 0;
    const mostraOCursor = () => {
      quadroDoCursor ||= requestAnimationFrame(() => {
        quadroDoCursor = 0;
        const el = caixa.current, tela = term.element?.querySelector<HTMLElement>(".xterm-screen");
        if (!el || !tela || !grade || !seguindo || pinca || inCopyMode(naCopia)) return;
        // The cursor's row as it is drawn (taller while the rows flow), in the box's own pixels.
        const linha = term.element?.querySelector(".xterm-rows")?.children[term.buffer.active.cursorY];
        if (!linha) return;
        const r = linha.getBoundingClientRect();
        // In the AI's box, which is not drawn: the conversation's end.
        if (r.height === 0) {
          el.scrollTop = el.scrollHeight;
          return;
        }
        const topo = r.top - el.getBoundingClientRect().top + el.scrollTop;
        const base = topo + r.height;
        if (base > el.scrollTop + el.clientHeight || topo < el.scrollTop) el.scrollTop = base - el.clientHeight;
      });
    };
    term.onWriteParsed(() => {
      if (seguindo) mostraOCursor();
    });
    const aplicaGrade =([cols, rows]: [number, number]) => {
      // Rolada para cima, a tela não volta ao fim sozinha: só segue o fim quem já estava nele (pedido de 29/12/2026).
      const naBase = grade
        ? caixa.current!.scrollHeight - caixa.current!.clientHeight - caixa.current!.scrollTop < 1
        : term.buffer.active.viewportY >= term.buffer.active.baseY;
      const fonte = fonteNoCelular();
      if (term.options.fontSize !== fonte) term.options.fontSize = fonte;
      const cabe = ajuste.proposeDimensions();
      if (cabe) propria = [cabe.cols, cabe.rows];
      const menor = cabe ? fonteNaGrade(fonte, [cabe.cols, cabe.rows], [cols, rows]) : fonte;
      const pedida = pinca?.pede ?? fonte;
      ampliada = pedida > Math.max(menor, FONTE_MIN);
      const mostra = ampliada ? pedida : menor;
      if (mostra !== fonte) term.options.fontSize = mostra;
      if (!ampliada) caixa.current!.scrollLeft = 0;
      if (term.cols !== cols || term.rows !== rows) {
        guardaOFundo(term, rows);
        term.resize(cols, rows);
      }
      ajustaOFluxo();
      if (!pinca) {
        seguindo = naBase;
        mostraOCursor();
      }
    };
    const tamanho = () => (mostrando.current && document.visibilityState === "visible" ? propria : [0, 0]);
    // Told when it changes, and again at a touch while the computer has the size: the size goes to the last one touched.
    let dito = "";
    const dizOTamanho = (tocado = false) => {
      const [c, r] = tamanho();
      if (!aberta || (!tocado && dito === `${c}x${r}`)) return;
      dito = `${c}x${r}`;
      aberta.tamanho(c, r);
    };
    const tocado = () => {
      if (grade) dizOTamanho(true);
    };
    const pane = caixa.current!.parentElement!;
    pane.addEventListener("touchstart", tocado, { passive: true });
    // False with no tab to write to yet.
    const manda = (dados: string) => {
      if (!aberta) return false;
      aberta.escreve(codificador.encode(dados));
      return true;
    };
    // From the bar or a question's buttons, not from Android's keyboard: its field no longer says what the tab has.
    const mandaTecla = (dados: string) => {
      esqueceOTeclado();
      return manda(dados);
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
      if (ehMouseSemLugar(d)) return;
      // In copy mode nothing typed reaches the program (the phone's keyboard hands text, not keys); over text a finger
      // chose, a paste (Compor, a path) leaves the text and goes on. What xterm.js reports by itself is not typed:
      // Chromium's long press moves the focus and the mouse, and a program that asked for them (the Claude Code) took
      // the text a finger had just chosen away, until 0.3.275.
      const aviso = ehAviso(d);
      // The focus went from the terminal to the box under the keys: the AI still has the keyboard.
      if (comCaixa && d === "\x1b[O") return;
      if (!aviso && !daRoda) largaOToque();
      if (inCopyMode(naCopia) && !daRoda) {
        if (!aviso) esqueceOTeclado();
        return;
      }
      if ((presas.ctrl || presas.alt) && [...d].length === 1) {
        d = comModificadores(d, presas.ctrl, presas.alt);
        solta();
        esqueceOTeclado();
      }
      manda(d);
    });
    term.onBinary((d) => aberta?.escreve(Uint8Array.from(d, (c) => c.charCodeAt(0) & 0xff)));

    const umaSeta = (s: Seta) => {
      mandaTecla(seta(s, term.modes.applicationCursorKeysMode, presas.ctrl, presas.alt));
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
      // An option may be a field to write in: the keyboard is the question's from here, until it goes.
      if (comCaixa) direto = "janela";
      solta();
      try {
        if (await escolhe(p, n, lePergunta, mandaTecla, (s) => seta(s, term.modes.applicationCursorKeysMode))) vista.respondeu();
      } finally {
        escolhendo = false;
      }
    };

    const ate = async (sim: () => boolean, ms: number) => {
      const fim = performance.now() + ms;
      while (!sim() && performance.now() < fim) await new Promise((ok) => setTimeout(ok, 30));
      return sim();
    };
    /** The AI's own box emptied with Backspace, as the person would there. */
    const apagaADela = async () => {
      const ha = () => leCaixa(term, programaDaAba.current);
      enviando = true;
      for (let i = 0; i < 5 && viva && ha(); i++) {
        manda("\x7f".repeat(inteiro(ha()!) ? ha()!.length + 1 : 4000));
        await ate(() => ha() === "", 1500);
      }
      enviando = false;
      muda(chave, (r) => ({ ...r, daIa: undefined }));
    };
    /** The text of the box under the keys sent to the AI: pasted whole in its own box, seen there, and then the Enter.
     *  Brought from that one (`espelha`), it goes from there: as it stands, only the Enter; with more written at its
     *  end, that much; rewritten, in its place. Never with what else is in it (typed on the computer, or a message a
     *  hook gave back): the Claude puts it aside (Ctrl+S) and back after the message goes; in the Codex, which has no
     *  such key, it is said. */
    const enviaNaIa = async (texto: string, insiste: boolean): Promise<Recusa | null> => {
      const nome = programaDaAba.current === "codex" ? "Codex" : "Claude";
      const semResposta = { motivo: `Sem resposta de ${nomeDoComputador}: a mensagem continua aqui.` };
      const dentro = () => leCaixa(term, programaDaAba.current);
      largaOToque();
      solta();
      if (!viva) return semResposta;
      if (lePergunta()) return { motivo: "Há uma pergunta na tela: responda por um botão, ou toque nela para digitar." };
      if (dentro() === null && !insiste) {
        return { motivo: `A caixa do ${nome} não está à vista. Feche o que está aberto nele (Esc), ou envie de novo assim mesmo.`, insiste: true };
      }
      const { daIa } = rascunho(chave);
      // What is still to be pasted; null when it is all the text.
      let cola = texto === daIa ? "" : daIa !== undefined && texto.startsWith(daIa) && mesmoTexto(dentro() ?? "", daIa) ? texto.slice(daIa.length) : null;
      if (cola !== "" && linhaALinha(texto, term.modes.bracketedPasteMode) && !insiste) {
        return { motivo: "O programa da aba não recebe colagem: cada linha iria como uma mensagem. Envie de novo para mandar assim mesmo.", insiste: true };
      }
      // Sent on the computer since it was brought here.
      if (texto === daIa && dentro() === "") return null;
      // A hook of the Claude's looks at the message before this one, and may give it back to the box.
      await ate(() => !linhasDaTela(term).some((l) => l.includes("running UserPromptSubmit hook")), 30000);
      // Pasted by a try before this one whose answer came late: only the Enter is missing.
      if (mesmoTexto(dentro() ?? "", texto)) cola = "";
      if (cola === null && daIa !== undefined && inteiro(daIa) && dentro() && mesmoTexto(dentro()!, daIa)) await apagaADela();
      if (cola === null) {
        if (dentro() && nome === "Claude") {
          manda("\x13");
          await ate(() => dentro() === "", 3000);
        }
        if (dentro()) return { motivo: `A caixa do ${nome} já tem outro texto. Recorte este e toque em Enviar, que manda o de lá; depois, cole e envie o seu.` };
        cola = daIa?.startsWith("…") ? texto.replace(/^…/, "") : texto;
      }
      enviando = true;
      if (cola !== "") {
        const antes = dentro();
        term.paste(cola);
        if (!(await ate(() => dentro() !== antes, 4000)) && antes !== null) {
          enviando = false;
          return semResposta;
        }
      }
      if (!viva) {
        enviando = false;
        return semResposta;
      }
      const colado = dentro();
      manda("\r");
      // The first Enter may go to a list the text opened (a file's name after @): once more while it is still there.
      void ate(() => dentro() !== colado, 2500).then((foi) => {
        enviando = false;
        if (!foi && colado && viva && !fechada && !lePergunta()) manda("\r");
        escondeADela();
      });
      return null;
    };

    acoes.current = {
      enviaNaIa,
      direto: (tecla) => {
        if (!viva || leCaixa(term, programaDaAba.current) !== "") return false;
        direto = "comando";
        comandoDesde = performance.now();
        manda(tecla);
        decideACaixa();
        return true;
      },
      comModificador: (letra) => {
        if (!presas.ctrl && !presas.alt) return false;
        manda(comModificadores(letra, presas.ctrl, presas.alt));
        solta();
        return true;
      },
      procura: (texto, para, incremental = false) =>
        para > 0 ? procura.findNext(texto, { ...opcoesDaBusca(), incremental }) : procura.findPrevious(texto, opcoesDaBusca()),
      largaBusca: () => {
        procura.clearDecorations();
        term.clearSelection();
      },
      escolhe: (n) => void escolheOpcao(n),
      seta: (s) => {
        largaOToque();
        umaSeta(s);
      },
      // The box's text as a paste, then the Enter. A program in bracketed paste takes it whole; without that mode
      // each line goes as an Enter of its own, which the box says before it sends (`colagem`).
      colagem: () => term.modes.bracketedPasteMode,
      envia: (texto) => {
        solta();
        term.paste(texto);
        manda("\r");
      },
      aperta: (t) => {
        // Over text a finger chose, the bar's Copiar copies it and Seleção brings the mode's keys; any other key leaves it.
        if (peloToque && inCopyMode(naCopia) && t.tipo === "acao" && (t.acao === "copiar" || t.acao === "selecao")) {
          if (t.acao === "copiar") pressCopyKey(naCopia, { text: "y" });
          else {
            peloToque = false;
            setCopiaPeloToque(false);
          }
          return;
        }
        largaOToque();
        switch (t.tipo) {
          case "mod":
            prende({ ...presas, [t.mod]: !presas[t.mod] });
            break;
          case "texto":
            // A character of the bar's is the text's, as one of the keyboard's.
            if (comCaixa && !presas.ctrl && !presas.alt && /^\P{Cc}+$/u.test(t.dados)) {
              const comando = rascunho(chave).texto === "" && /^[/!]$/.test(t.dados);
              if (!(comando && acoes.current?.direto(t.dados))) poeNaCaixa(chave, t.dados);
              break;
            }
            mandaTecla(comModificadores(t.dados, presas.ctrl, presas.alt));
            solta();
            break;
          case "seta":
            umaSeta(t.seta);
            break;
          case "acao":
            if (t.acao === "buscar") {
              abreABusca();
            } else if (t.acao === "selecao") {
              abreACopia();
            } else if (t.acao === "compor") {
              solta();
              const abriu = sobrepoe(() => {
                setCompondo(false);
                if (comFoco.current) term.focus();
              });
              if (abriu) setCompondo(true);
            } else if (t.acao === "colar") {
              // What is pasted goes as it is: a Ctrl or Alt lit before it is let go. An image goes as a file.
              solta();
              void anexaArquivos(chave, computador, () => cola().then(({ texto, arquivos }) => {
                if (arquivos.length === 0 && texto && !(comCaixa && poeNaCaixa(chave, texto))) term.paste(texto);
                return arquivos;
              }), true);
            } else if (term.hasSelection()) {
              void copia(term.getSelection()).then(() => term.clearSelection(), avisaPorUmTempo);
            } else {
              const abriu = sobrepoe(() => {
                setCopiando(null);
                if (comFoco.current) term.focus();
              });
              if (abriu) setCopiando(textoDaTela(term, fora));
            }
            break;
          case "joystick":
            break;
        }
      },
    };

    // The whole screen, history first: what was here goes, so nothing is there twice. A question on it is a new one: an
    // Enter sent before the drop may not have got there. Rolled up by the person: the same line once the screen is
    // written again. The whole screen comes again too when the computer could not keep up with this device, in the
    // middle of a long answer.
    const escreveATela = (dados: Uint8Array) => {
      const b = term.buffer.active;
      const lida = b.type === "normal" && b.viewportY < b.baseY ? b.viewportY : null;
      term.reset();
      vista.esquece();
      // A line to go to, once: on the screen as soon as the history is written.
      const ir = revela.current && revela.current.id !== jaRevelada.current ? revela.current : null;
      if (ir) jaRevelada.current = ir.id;
      escreve(dados, () => {
        pintou.current = true;
        if (ir) {
          mostraLinha(term, ir);
          avisaRevelou.current?.(ir.id);
        } else if (lida !== null) {
          term.scrollToLine(Math.min(lida, term.buffer.active.baseY));
        }
      });
    };

    const [cols, rows] = tamanho();
    void anexa(computador, workspace, aba, cols, rows, (e) => {
      switch (e.tipo) {
        case "tela": {
          viva = true;
          // The whole screen again: what came before it is in it.
          retida = [];
          if (inCopyMode(naCopia) && !aoVivo) telaRetida = e.dados;
          else escreveATela(e.dados);
          setAviso(null);
          break;
        }
        case "saida":
          if (inCopyMode(naCopia) && !aoVivo) retida.push(e.dados);
          else escreve(e.dados);
          break;
        case "caiu":
          viva = false;
          setAviso({ texto: `Sem conexão com ${nomeDoComputador}: refazendo… (${e.motivo})`, fim: false });
          break;
        case "acabou":
          viva = false;
          setAviso({ texto: "Esta aba terminou.", fim: true });
          break;
        case "erro":
          viva = false;
          setAviso({ texto: e.motivo, fim: true });
          break;
        case "grade":
          grade = e.cols > 0 && e.rows > 0 ? [e.cols, e.rows] : null;
          pinca = null;
          if (!grade) ampliada = false;
          caixa.current?.classList.toggle("na-grade", grade !== null);
          ajustaOFluxo();
          if (!grade) caixa.current!.scrollLeft = 0;
          reajusta();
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
      if (mostrando.current) {
        if (grade) {
          caixa.current?.classList.remove("segura-linhas");
          aplicaGrade(grade);
        } else {
          const fonte = pinca?.pede ?? fonteNoCelular();
          if (term.options.fontSize !== fonte) term.options.fontSize = fonte;
          // With the question's buttons up, the grid keeps its rows, and the screen shows its bottom (the options and
          // the hint) over them. Made shorter for them, the Claude Code 2.1.340 laid the question out again with fewer
          // options in view: the question read went, the buttons with it, the screen grew back, and again, and a tap
          // landed on the terminal.
          const cabe = ajuste.proposeDimensions();
          const linhas = !cabe ? 0 : comBotoes.current && cabe.rows < term.rows ? term.rows : comCaixa ? Math.max(cabe.rows + aMais, LINHAS_DA_IA) : cabe.rows;
          const segura = !!cabe && linhas > cabe.rows;
          caixa.current?.classList.toggle("segura-linhas", segura);
          if (segura) {
            if (cabe.cols !== term.cols || linhas !== term.rows) {
              guardaOFundo(term, linhas);
              term.resize(cabe.cols, linhas);
            }
          } else {
            // Shorter (the keyboard), what is under the cursor stays on the screen.
            if (cabe) guardaOFundo(term, cabe.rows);
            ajuste.fit();
          }
          propria = [term.cols, term.rows];
        }
      }
      dizOTamanho();
    };
    mudouVisibilidade.current = reajusta;
    const observador = new ResizeObserver(reajusta);
    observador.observe(caixa.current!);
    document.addEventListener("visibilitychange", reajusta);

    // Two fingers: the font follows them, from 8 to 32 px, and is kept for this tab. Caught before xterm, which
    // would scroll with them. The screen gets its new size, here and there, at most once every PINCA_MS while they
    // move, and at the end.
    let passoDaPinca = 0;
    const aplicaPinca = () => {
      clearTimeout(passoDaPinca);
      passoDaPinca = 0;
      const antes = term.options.fontSize ?? 13;
      if (!pinca || pinca.pede === antes) return;
      seguindo = false;
      reajusta();
      if (!grade) return;
      // What is under the fingers stays there: only on the computer's size is there more of the screen than shown.
      const cresceu = (term.options.fontSize ?? antes) / antes;
      const { left, top } = el.getBoundingClientRect();
      el.scrollLeft = (el.scrollLeft + pinca.x - left) * cresceu - (pinca.x - left);
      el.scrollTop = (el.scrollTop + pinca.y - top) * cresceu - (pinca.y - top);
    };
    // One finger up or down rolls the history: xterm.js 6 does not roll on touch. A line per line's height the finger
    // went, and on after it leaves, slowing down as a native list does; in a full-screen program (no history there),
    // as a wheel, which xterm hands it as it would a mouse's.
    let dedo: { x: number; y: number; rolando: boolean; v: number; t: number; naTela: boolean } | null = null;
    /** The touches so far: a path's answer is for the last one. */
    let toques = 0;
    // A finger held still on the text chooses from there (copy mode), and moved without leaving, to where it is; past
    // the screen's top or foot, the screen rolls a line at a time while it stays there.
    let segura = 0;
    // The hold the timer showed and no event of the touch has borne out yet, with what undoes it (`confereASegura`).
    let desfazASegura: (() => void) | null = null;
    // The finger that takes an end of the stretch along, and how far it is from the end's cell (a handle hangs under it).
    let arrasto: { x: number; y: number; dx: number; dy: number } | null = null;
    let borda = 0;
    let bordaPara: -1 | 0 | 1 = 0;
    const paraABorda = () => {
      clearInterval(borda);
      borda = 0;
      bordaPara = 0;
    };
    const naBorda = (para: -1 | 0 | 1) => {
      if (para === bordaPara) return;
      paraABorda();
      if (para === 0) return;
      bordaPara = para;
      borda = window.setInterval(() => {
        if (!arrasto || !rollHeld(naCopia, para, arrasto.x - arrasto.dx, arrasto.y - arrasto.dy)) paraABorda();
        else setEstadoDaCopia(copyModeStatus(naCopia));
      }, BORDA_MS);
    };
    // What is being typed (the field holds it, teclado.ts) chosen whole, in the field put under the finger as xterm.js
    // puts it for a right click: Android's own selection of it, with its menu (Recortar, Copiar, Colar, Selecionar
    // tudo), over the keyboard that stays; what goes from the field goes from the tab.
    const digitando = () => !!term.textarea?.value && !inCopyMode(naCopia);
    const escolheODigitado = (x: number, y: number) => {
      const campo = term.textarea;
      const tela = term.element?.querySelector(".xterm-screen")?.getBoundingClientRect();
      if (!campo || !tela) return;
      Object.assign(campo.style, { left: `${x - tela.left - 10}px`, top: `${y - tela.top - 10}px`, width: "20px", height: "20px", zIndex: "1000" });
      campo.focus();
      campo.select();
    };
    // The hold's time up with the finger still there: copy mode, choosing from under it. On a busy page (a slow phone,
    // a software GPU) a touch's events come late, and a move or the release made well before the time may come after
    // the timer: until an event made after the time comes, the hold can still be undone.
    const segurou = (x: number, y: number) => {
      segura = 0;
      if (!dedo || dedo.rolando || pinca) return;
      // Over text being typed, the finger chooses it, not the screen's (pedido de 13/12/2026: the keyboard went, and
      // Selecionar tudo took the whole screen).
      if (digitando()) return escolheODigitado(x, y);
      const abriu = !inCopyMode(naCopia);
      const { viewportY, baseY } = term.buffer.active;
      if (abriu) abreACopia(true);
      if (!inCopyMode(naCopia)) return;
      const volta = holdAt(naCopia, x, y);
      arrasto = { x, y, dx: 0, dy: 0 };
      setEstadoDaCopia(copyModeStatus(naCopia));
      desfazASegura = () => {
        arrasto = null;
        paraABorda();
        if (!abriu) {
          volta();
          setEstadoDaCopia(copyModeStatus(naCopia));
        } else if (inCopyMode(naCopia)) {
          endCopyMode(naCopia);
          // Back where it was in the history; at the end, it stays at the end, where the output went on meanwhile.
          if (viewportY < baseY) term.scrollToLine(viewportY);
        }
      };
    };
    // The hold the timer showed, against a touch event's own time: made after the hold's time, the event bears it
    // out; made before, by a finger that did not hold (it went 8 px or more, it left, a second one came), it undoes it.
    const confereASegura = (e: TouchEvent, naoSegurou: boolean) => {
      const desfaz = desfazASegura;
      if (!desfaz || !dedo) return;
      if (e.timeStamp - dedo.t >= SEGURAR_MS) desfazASegura = null;
      else if (naoSegurou) {
        desfazASegura = null;
        desfaz();
      }
    };
    const largaASegura = () => {
      clearTimeout(segura);
      segura = 0;
      desfazASegura = null;
    };
    // The line's height, measured once a gesture (a layout read at every move made each one wait for the last frame),
    // and the part of a line the finger went that has not rolled one yet.
    let linha = 16;
    let resto = 0;
    let inercia = 0;
    // In a full-screen program, the part of a line the finger went not sent yet, and where the finger was (a mouse
    // report says the cell). Claude Code and the Codex move a line per wheel step: a step per line's height the finger
    // went, as many as it went in a frame sent at once. A small wheel in pixels is worth a third of a line to xterm.js,
    // which made the finger go three lines for one.
    let roda = 0;
    let rodaEm = { x: 0, y: 0 };
    let rodaQuadro = 0;
    const giraARoda = (passos: number, em: { x: number; y: number }) => {
      const { x, y } = naGradeDoXterm(em.x, em.y);
      for (let i = 0; i < Math.abs(passos); i++) {
        term.element?.dispatchEvent(
          new WheelEvent("wheel", { deltaY: Math.sign(passos), deltaMode: WheelEvent.DOM_DELTA_LINE, clientX: x, clientY: y, bubbles: true, cancelable: true }),
        );
      }
    };
    const mandaRoda = () => {
      rodaQuadro = 0;
      const passos = Math.trunc(roda / linha);
      if (inCopyMode(naCopia) && rolaPeloPrograma()) {
        // Over chosen text, as many as the screens that come can be pieced together: the rest with the next ones.
        if (!passos || aoVivo) return;
        const vao = Math.sign(passos) * Math.min(Math.abs(passos), passoDaEscolha());
        roda -= vao * linha;
        void rolaAEscolha(vao < 0 ? -1 : 1, Math.abs(vao));
        return;
      }
      roda -= passos * linha;
      giraARoda(passos, rodaEm);
    };
    // Text chosen in an AI's tab: its conversation rolls by the wheel the program takes, and each screen it draws is
    // pieced to the rows known so far (costura.ts), the stretch going on over them, also the ones out of sight. What
    // the tab writes shows only while a turn of the wheel is answered (`aoVivo`); held back again after it.
    let aoVivo = false;
    let daRoda = false;
    let escrita = 0;
    let semNovidade = 0;
    term.onWriteParsed(() => (escrita = performance.now()));
    const rolaPeloPrograma = () =>
      term.buffer.active.type !== "normal" && (programaDaAba.current === "claude" || programaDaAba.current === "codex");
    // A burst goes further than a row a turn: short of the screen's height, for the next one to share rows with it.
    const passoDaEscolha = () => Math.max(1, Math.floor((costura?.altura ?? term.rows) / 5));
    /** Something written from now on, and then nothing for a moment; false with nothing in `ms`. */
    const assentou = async (ms: number) => {
      const desde = performance.now();
      const veio = await ate(() => escrita > desde && performance.now() - escrita >= QUIETO_MS, ms);
      return veio || escrita > desde;
    };
    const rolaAEscolha = async (para: -1 | 1, linhas: number) => {
      const conhecidas = rowsOf(naCopia);
      if (aoVivo || !conhecidas) return;
      aoVivo = true;
      const programaAqui = programaDaAba.current;
      const nova = !costura;
      const c = (costura ??= new Costura(conhecidas, (textos) => ondeComeca(textos, programaAqui)));
      const vale = () => costura === c && !fechada && inCopyMode(naCopia);
      const conta = (antes: number) => {
        rowsCame(naCopia, { before: antes, top: c.topo, height: c.altura, reach: c.alcance });
        if (arrasto) dragTo(naCopia, arrasto.x - arrasto.dx, arrasto.y - arrasto.dy);
        setEstadoDaCopia(copyModeStatus(naCopia));
      };
      const le = (assim: boolean) => {
        const r = c.le(readRows(term), assim);
        if (r) conta(r.antes);
        return r;
      };
      try {
        if (nova) semNovidade = 0;
        if (soltaARetida()) {
          await assentou(RODA_MS);
          if (!vale()) return;
          paraOTexto(false);
          le(true);
        } else if (nova) le(true);
        const r = el.getBoundingClientRect();
        daRoda = true;
        try {
          giraARoda(para * Math.min(linhas, passoDaEscolha()), { x: r.left + r.width / 2, y: r.top + r.height / 4 });
        } finally {
          daRoda = false;
        }
        const fim = performance.now() + RODA_MS;
        let andou = false;
        while (!andou && performance.now() < fim && (await assentou(fim - performance.now()))) {
          if (!vale()) return;
          andou = !!le(false)?.andou;
        }
        if (!vale()) return;
        if (!andou) andou = !!le(true)?.andou;
        semNovidade = andou ? 0 : semNovidade + 1;
        // Twice nothing: the conversation's end that way, where nothing lies over its last rows.
        if (semNovidade >= 2 && !c.acabou[para]) {
          c.acabou[para] = true;
          conta(0);
        }
      } finally {
        aoVivo = false;
      }
      if (vale() && Math.abs(roda) >= linha) mandaRoda();
    };
    const rodaPx = (px: number) => {
      if (mostraORestoDaGrade(px)) return;
      roda += px;
      if (!rodaQuadro) rodaQuadro = requestAnimationFrame(mandaRoda);
    };
    const paraAInercia = () => {
      if (!inercia) return;
      cancelAnimationFrame(inercia);
      inercia = 0;
      assenta();
    };
    // The part line shown as the rows moved by it, so the history follows the finger pixel by pixel between lines.
    const mostraResto = () => {
      const tela = term.element?.querySelector<HTMLElement>(".xterm-screen");
      if (tela) tela.style.transform = resto ? `translateY(${-resto}px)` : "";
    };
    /** On the computer's size, what of the screen lies above or below the phone's comes first: whether the finger's
     *  way went to show it. */
    const mostraORestoDaGrade = (px: number) => {
      seguindo = false;
      if (!grade || (px > 0 ? el.scrollHeight - el.clientHeight - el.scrollTop : el.scrollTop) < 1) return false;
      el.scrollTop += px;
      return true;
    };
    const rolaPx = (px: number) => {
      if (mostraORestoDaGrade(px)) return;
      const { viewportY, baseY } = term.buffer.active;
      const andou = resto + px;
      let linhas = Math.trunc(andou / linha);
      resto = andou - linhas * linha;
      // At an end there is nothing past it to show, not even part of a line.
      if (andou < 0 && viewportY + linhas <= 0) [linhas, resto] = [-viewportY, 0];
      if (andou > 0 && viewportY + linhas >= baseY) [linhas, resto] = [baseY - viewportY, 0];
      if (linhas) term.scrollLines(linhas);
      mostraResto();
    };
    /** Stopped: the history settles on the nearer line. */
    const assenta = () => {
      if (Math.abs(resto) >= linha / 2) term.scrollLines(Math.sign(resto));
      resto = 0;
      mostraResto();
    };
    /** The history (or the full-screen program's view, `naRoda`) sliding on from `v` px/ms, slower each frame, until it
     *  stops or the history reaches an end. */
    const desliza = (v: number, naRoda: boolean) => {
      let antes = performance.now();
      const quadro = (agora: number) => {
        // Real time, so the slide goes as far on a slow screen as on a fast one.
        const dt = agora - antes;
        antes = agora;
        if (naRoda) rodaPx(v * dt);
        else rolaPx(v * dt);
        v *= Math.pow(ATRITO, dt);
        const { viewportY, baseY } = term.buffer.active;
        const parou = Math.abs(v) < 0.02 || (!naRoda && ((v < 0 && viewportY <= 0) || (v > 0 && viewportY >= baseY)));
        inercia = parou ? 0 : requestAnimationFrame(quadro);
        if (parou) assenta();
      };
      inercia = requestAnimationFrame(quadro);
    };
    const distancia = (e: TouchEvent) =>
      Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);
    const comeca = (e: TouchEvent) => {
      // The bar over the chosen text is its buttons' alone.
      if ((e.target as Element).closest?.(".copy-mode-toolbar")) {
        dedo = null;
        return;
      }
      toques++;
      paraAInercia();
      confereASegura(e, true);
      dedo = e.touches.length === 1
        ? {
            x: e.touches[0].clientX, y: e.touches[0].clientY, rolando: false, v: 0, t: e.timeStamp,
            // On the terminal's text itself: what lies over it inside the pane (the compose box, the question's
            // buttons, the search bar) is not the text under it.
            naTela: !!term.element?.contains(e.target as Node),
          }
        : null;
      if (dedo) {
        tecladoNoToque = comOTeclado();
        linha = term.element?.querySelector(".xterm-rows > div")?.getBoundingClientRect().height || 16;
        resto = 0;
        roda = 0;
      }
      largaASegura();
      arrasto = null;
      paraABorda();
      // A finger on a handle of the chosen text takes that end along.
      const alca = dedo && inCopyMode(naCopia) ? (e.target as Element).closest?.<HTMLElement>(".copy-mode-handle") : null;
      const longe = alca && dedo ? grabHandle(naCopia, alca.dataset.end === "start" ? "start" : "end", dedo.x, dedo.y) : null;
      if (dedo && longe) {
        arrasto = { x: dedo.x, y: dedo.y, ...longe };
        setEstadoDaCopia(copyModeStatus(naCopia));
        return;
      }
      if (dedo?.naTela) {
        const { x, y } = dedo;
        segura = window.setTimeout(() => segurou(x, y), SEGURAR_MS);
      }
      if (e.touches.length !== 2) return;
      const [a, b] = [e.touches[0], e.touches[1]];
      const fonte = term.options.fontSize ?? 13;
      pinca = { distancia: distancia(e), x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2, fonte, pede: fonte };
      e.stopPropagation();
    };
    const move = (e: TouchEvent) => {
      if (dedo && e.touches.length === 1) {
        confereASegura(e, Math.hypot(dedo.x - e.touches[0].clientX, dedo.y - e.touches[0].clientY) >= 8);
      }
      // The mode ended under the held finger (Android's back, a new size): the finger rolls again, from where it is.
      if (arrasto && !inCopyMode(naCopia)) {
        arrasto = null;
        desfazASegura = null;
        paraABorda();
        if (dedo && e.touches.length === 1) {
          dedo = { ...dedo, x: e.touches[0].clientX, y: e.touches[0].clientY, rolando: false, v: 0, t: e.timeStamp };
        }
      }
      if (arrasto && e.touches.length === 1) {
        // Choosing: the finger takes the cursor along, and the history stays put.
        e.preventDefault();
        const { clientX, clientY } = e.touches[0];
        arrasto = { ...arrasto, x: clientX, y: clientY };
        naBorda(dragTo(naCopia, clientX - arrasto.dx, clientY - arrasto.dy));
        setEstadoDaCopia(copyModeStatus(naCopia));
        return;
      }
      if (dedo && e.touches.length === 1) {
        const { clientX, clientY } = e.touches[0];
        const dy = dedo.y - clientY;
        // A finger that moved is not held: it rolls, or it was a tap.
        if (segura && Math.hypot(dedo.x - clientX, dy) >= 8) {
          clearTimeout(segura);
          segura = 0;
        }
        // A touch that hardly moves stays a tap.
        if (!dedo.rolando && Math.abs(dy) < 8) return;
        e.preventDefault();
        // The finger's speed, smoothed over the last moves: what the history slides on with when it leaves.
        const v = dy / Math.max(1, e.timeStamp - dedo.t);
        dedo = { ...dedo, x: clientX, y: clientY, rolando: true, v: dedo.rolando ? 0.7 * v + 0.3 * dedo.v : v, t: e.timeStamp };
        if (term.buffer.active.type !== "normal") {
          rodaEm = { x: clientX, y: clientY };
          rodaPx(dy);
        } else rolaPx(dy);
        return;
      }
      if (!pinca || e.touches.length !== 2) return;
      e.preventDefault();
      e.stopPropagation();
      pinca.pede = fontePincada(pinca.fonte, pinca.distancia, distancia(e));
      passoDaPinca ||= window.setTimeout(aplicaPinca, PINCA_MS);
    };
    // A tap on a path the tab printed, of a file or folder that is there on the computer, opens its sheet (as one of
    // the conversation's files): asked of the computer's keep, so it opens a moment after the tap. A long press is not
    // a tap, and an answer that comes after another touch, or late, is not opened: the person has moved on.
    const tocouNoCaminho = (x: number, y: number) => {
      const vez = toques;
      const desde = performance.now();
      const tela = term.element?.querySelector<HTMLElement>(".xterm-screen");
      if (!tela || term.cols === 0 || term.rows === 0) return;
      const caixaDaTela = tela.getBoundingClientRect();
      // While the rows flow, the cell is where the text is drawn, not where the grid would have it.
      const sob = reflui || semADela ? mapaDaGrade(term)?.at(x, y) : null;
      const coluna = sob ? sob.col : Math.floor(((x - caixaDaTela.left) / caixaDaTela.width) * term.cols);
      const linhaDaTela = sob ? sob.row : Math.floor(((y - caixaDaTela.top) / caixaDaTela.height) * term.rows);
      if (coluna < 0 || coluna >= term.cols || linhaDaTela < 0 || linhaDaTela >= term.rows) return;
      const buffer = term.buffer.active;
      const linha = buffer.viewportY + linhaDaTela;
      // An `[Image #N]` of Claude Code's is the conversation's picture of that number: nothing else is meant by a tap
      // on it, so the person is told it is on its way, however long that takes, and when it is not there.
      const imagem = imagemTocada(buffer, linha, coluna);
      if (imagem !== null) avisaPorUmTempo(`Buscando a imagem ${imagem}…`);
      const pedido = imagem !== null
        ? arquivoDaImagem(computador, workspace, aba, imagem)
        : caminhoTocado(computador, buffer, term.cols, linha, coluna, pastaDaAba.current);
      void pedido.then(
        (achado) => {
          if (fechada || toques !== vez) return;
          if (!achado) {
            if (imagem !== null) avisaPorUmTempo(`Não achei a imagem ${imagem} nesta conversa.`);
            return;
          }
          if (imagem === null && performance.now() - desde > ESPERA_DO_CAMINHO) return;
          window.dispatchEvent(new CustomEvent(ABRIR_CAMINHO, { detail: { computador, workspace, aba, ...achado } }));
        },
        (e) => {
          if (imagem !== null && !fechada && toques === vez) avisaPorUmTempo(e);
        },
      );
    };
    const termina = (e: TouchEvent) => {
      // Let go before the hold's time, by the release's own time, after the timer showed the hold: a tap.
      confereASegura(e, true);
      largaASegura();
      if (arrasto) {
        // The stretch stays chosen, for Copiar or the mode's keys.
        if (e.touches.length === 0) {
          arrasto = null;
          paraABorda();
          dedo = null;
          letGo(naCopia);
        }
        return;
      }
      const solto = e.changedTouches[0];
      if (dedo?.naTela && !dedo.rolando && e.touches.length === 0 && e.changedTouches.length === 1 && e.timeStamp - dedo.t < 500 &&
          Math.hypot(solto.clientX - dedo.x, solto.clientY - dedo.y) < 10) {
        if (inCopyMode(naCopia)) {
          // A tap leaves text a finger chose; with the mode's keys, it puts their cursor there. Not xterm.js's: its
          // mouse would bring the keyboard.
          e.preventDefault();
          if (peloToque) largaOToque();
          else {
            placeCursor(naCopia, dedo.x, dedo.y);
            setEstadoDaCopia(copyModeStatus(naCopia));
          }
        } else {
          tocouNoCaminho(dedo.x, dedo.y);
          // A tap on a question or a window of the AI's, with something written in the box: what is typed next is its.
          if (comCaixa && (lePergunta() || leCaixa(term, programaDaAba.current) === null)) {
            direto = "janela";
            decideACaixa();
          }
        }
      }
      if (dedo?.rolando && e.touches.length === 0) {
        const naRoda = term.buffer.active.type !== "normal";
        if (Math.abs(dedo.v) > 0.2) desliza(Math.max(-VELOCIDADE_MAX, Math.min(VELOCIDADE_MAX, dedo.v)), naRoda);
        else if (!naRoda) assenta();
      }
      if (e.touches.length === 0) dedo = null;
      if (!pinca || e.touches.length >= 2) return;
      aplicaPinca();
      const { pede, fonte } = pinca;
      pinca = null;
      if (pede !== fonte) guardaFonteDaAba(chave, pede);
    };
    const el = caixa.current!;
    el.addEventListener("touchstart", comeca, { capture: true, passive: true });
    el.addEventListener("touchmove", move, { capture: true, passive: false });
    el.addEventListener("touchend", termina, { capture: true });
    el.addEventListener("touchcancel", termina, { capture: true });
    // A long press is also Android's context menu, which xterm.js answers by putting its field under the finger and
    // selecting it with the screen's word put in it: the keyboard came up, and Android's own selection of the field over
    // copy mode's (segurou). With text being typed, the menu is Android's, over that text (Chromium's long press may take
    // the focus before it comes: chosen again here).
    const semMenu = (e: Event) => {
      e.stopPropagation();
      if (digitando() && e instanceof MouseEvent) escolheODigitado(e.clientX, e.clientY);
      else e.preventDefault();
    };
    el.addEventListener("contextmenu", semMenu, { capture: true });
    if (mostrando.current && comFoco.current) term.focus();

    return () => {
      paraAInercia();
      clearTimeout(passoDaPinca);
      for (const r of [relogioDaCaixa, relogioDaDela, relogioDasFileiras]) clearTimeout(r);
      cancelAnimationFrame(rodaQuadro);
      largaASegura();
      paraABorda();
      fechada = true;
      terminal.current = null;
      acoes.current = null;
      mudouVisibilidade.current = null;
      esqueceSobreposta(sobreposta);
      observador.disconnect();
      redesenhadas.disconnect();
      claro.removeEventListener("change", mudouOTema);
      window.removeEventListener(MUDOU, mudouAAparencia);
      window.removeEventListener(BUSCAR_NO_PAINEL, abreABusca);
      window.removeEventListener(MODO_DE_COPIA, abreACopiaPelaPaleta);
      window.removeEventListener(POR_NA_ABA, poe);
      naoRecebeCaminhos();
      naoOuveORascunho();
      if (inCopyMode(naCopia)) endCopyMode(naCopia);
      vistaDaCopia.current = null;
      document.removeEventListener("visibilitychange", reajusta);
      pane.removeEventListener("touchstart", tocado);
      el.removeEventListener("touchstart", comeca, { capture: true });
      el.removeEventListener("touchmove", move, { capture: true });
      el.removeEventListener("touchend", termina, { capture: true });
      el.removeEventListener("contextmenu", semMenu, { capture: true });
      for (const t of EVENTOS_DO_MOUSE) term.element?.removeEventListener(t, levaOMouse, { capture: true });
      refazOFluxo.current = null;
      el.removeEventListener("touchcancel", termina, { capture: true });
      aberta?.fecha();
      term.dispose();
      miniaturas.apagaTodas();
      if (protegida) void protege(term, false).catch(() => {});
    };
  }, [computador, workspace, aba, tipografia]);
  useEffect(() => mudouVisibilidade.current?.(), [visivel]);
  // The box came under the keys: the keyboard that was the tab's is its.
  useLayoutEffect(() => {
    if (naCaixa && document.activeElement && document.activeElement === terminal.current?.textarea) campoDaCaixa(chave)?.focus();
  }, [naCaixa, focado]);
  // A line asked for with the tab already on the screen: shown now; else when its screen comes (above).
  useEffect(() => {
    if (!revelar || revelar.id === jaRevelada.current || !pintou.current || !terminal.current) return;
    jaRevelada.current = revelar.id;
    mostraLinha(terminal.current, revelar);
    revelou?.(revelar.id);
  }, [revelar?.id]);

  // The keyboard goes with the focus, from one pane of the tab to another; what was open over a pane that lost it
  // (the search bar, the compose box, the text to copy, the copy mode) closes as back would close it, its history
  // entry too, so that no later back puts the keyboard here behind the pane that has it.
  useEffect(() => {
    if (focado && mostrando.current) terminal.current?.focus();
    const temAlgoAberto = busca !== null || compondo || copiando !== null || estadoDaCopia !== null;
    if (!focado && temSobreposta() && temAlgoAberto) history.back();
  }, [focado]);

  // The search bar's field takes the keyboard as it opens (the autofocus attribute works once a page, not each time).
  const campoDaBusca = useRef<HTMLInputElement>(null);
  const comBusca = focado && busca !== null;
  useLayoutEffect(() => {
    if (comBusca) campoDaBusca.current?.focus();
  }, [comBusca]);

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
    <div class={focado ? "aba" : "aba sem-foco"}>
      {aviso && <div class={aviso.fim ? "aviso fim" : "aviso"}>{aviso.texto}</div>}
      {focado && busca && (
        // Over the terminal: Enter or ↓ the next match up the history, ↑ the one before; back closes it.
        <form
          class="busca-no-painel"
          role="search"
          onSubmit={(e) => {
            e.preventDefault();
            if (busca.texto) setBusca({ ...busca, achou: acoes.current?.procura(busca.texto, 1) ?? false });
          }}
        >
          <input
            ref={campoDaBusca}
            value={busca.texto}
            aria-label="Buscar neste painel"
            placeholder="Buscar neste painel"
            autocomplete="off"
            autocapitalize="off"
            spellcheck={false}
            enterkeyhint="search"
            onInput={(e) => {
              const texto = (e.target as HTMLInputElement).value;
              const achou = texto ? (acoes.current?.procura(texto, 1, true) ?? false) : null;
              if (!texto) acoes.current?.largaBusca();
              setBusca({ texto, achou });
            }}
          />
          <span class="detalhe" role="status">{busca.achou === false ? "nada" : ""}</span>
          <button type="button" aria-label="Anterior" disabled={!busca.texto}
            onClick={() => setBusca({ ...busca, achou: acoes.current?.procura(busca.texto, -1) ?? false })}>
            ↑
          </button>
          <button type="submit" aria-label="Seguinte" disabled={!busca.texto}>
            ↓
          </button>
          <button type="button" aria-label="Fechar a busca" onClick={() => history.back()}>
            ×
          </button>
        </form>
      )}
      <div class="terminal" ref={caixa} />
      {focado && pergunta && (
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
      {focado && !pergunta && responde && (
        // The tab wrote its questions in a message (perguntasEscritas.ts): their options as buttons, in the sheet.
        <div class="pergunta" onMouseDown={(e) => e.preventDefault()}>
          <button type="button" tabIndex={-1} class="opcao atual" aria-haspopup="dialog"
            onClick={() => {
              // The keyboard's room goes to the options.
              (document.activeElement as HTMLElement | null)?.blur();
              responde();
            }}>
            Responder
          </button>
        </div>
      )}
      {focado && estadoDaCopia !== null && !copiaPeloToque && (
        // Copy mode's keys, where the keys bar is: the vim keys the mode reads, as buttons.
        <div class="teclas teclas-da-copia" role="toolbar" aria-label={`Modo de cópia: ${estadoDaCopia}`}
          onMouseDown={(e) => e.preventDefault()}>
          <span class="estado-da-copia" role="status">{estadoDaCopia}</span>
          {TECLAS_DA_COPIA.map(([rotulo, teclas, nome]) => (
            <button key={rotulo} type="button" class="tecla" tabIndex={-1} aria-label={nome}
              onClick={() => {
                const v = vistaDaCopia.current;
                if (!v) return;
                for (const k of keysOf(teclas)) pressCopyKey(v, k);
                if (inCopyMode(v)) setEstadoDaCopia(copyModeStatus(v));
              }}>
              {rotulo}
            </button>
          ))}
        </div>
      )}
      {focado && !compondo && <Envios chave={chave} computador={computador} />}
      {focado && (estadoDaCopia === null || copiaPeloToque) && (
        <BarraDeTeclas
          anexa={naCaixa ? undefined : () => void anexaArquivos(chave, computador, doSeletor, true)}
          // An AI's tab has its box under the keys, always (pedido de 16/12/2026): no Compor there.
          teclas={ia ? teclas.filter((t) => t.tipo !== "acao" || t.acao !== "compor") : teclas}
          mods={mods}
          aperta={(t) => acoes.current?.aperta(t)}
          seta={(s) => acoes.current?.seta(s)}
        />
      )}
      {focado && naCaixa && (
        <CaixaFixa
          chave={chave}
          computador={computador}
          envia={async (texto, insiste) =>
            acoes.current ? acoes.current.enviaNaIa(texto, insiste) : { motivo: "A aba ainda abre: a mensagem continua aqui." }}
          enter={() => acoes.current?.aperta({ tipo: "texto", rotulo: "Enviar", dados: "\r" })}
          direto={(tecla) => acoes.current?.direto(tecla) ?? false}
          comModificador={(letra) => acoes.current?.comModificador(letra) ?? false}
        />
      )}
      {focado && compondo && (
        <CaixaDeComposicao
          chave={chave}
          computador={computador}
          nomeDoComputador={nomeDoComputador}
          colagem={() => acoes.current?.colagem() ?? false}
          envia={(texto) => {
            acoes.current?.envia(texto);
            history.back();
          }}
        />
      )}
      {focado && copiando !== null && (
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
