// The keys bar over the keyboard (docs/android.md): the keys as the person wrote them, what each one sends, Ctrl and
// Alt held for the next key, and the arrows as the terminal asks for them (its cursor-keys mode).

export type Seta = "A" | "B" | "C" | "D";

/** A key of the bar: what it shows and what it does. */
export type Tecla =
  | { tipo: "texto"; rotulo: string; dados: string }
  | { tipo: "seta"; rotulo: string; seta: Seta }
  | { tipo: "mod"; rotulo: string; mod: "ctrl" | "alt" }
  | { tipo: "joystick"; rotulo: string }
  | { tipo: "acao"; rotulo: string; acao: "colar" | "copiar" | "compor" | "buscar" | "selecao" };

/** The bar a phone starts with. */
export const PADRAO = "Esc Tab Ctrl Alt ← ↑ ↓ → | ~ / Joy Colar Copiar Compor";
/** The one it started with until 0.3.326, which a phone may have kept as it was. */
const DE_ANTES = "Compor Esc Tab Ctrl Alt ← ↑ ↓ → | ~ / Joy Colar Copiar";

const NOMEADAS: Record<string, Tecla> = {
  esc: { tipo: "texto", rotulo: "Esc", dados: "\x1b" },
  tab: { tipo: "texto", rotulo: "Tab", dados: "\t" },
  ctrl: { tipo: "mod", rotulo: "Ctrl", mod: "ctrl" },
  alt: { tipo: "mod", rotulo: "Alt", mod: "alt" },
  "←": { tipo: "seta", rotulo: "←", seta: "D" },
  "↑": { tipo: "seta", rotulo: "↑", seta: "A" },
  "↓": { tipo: "seta", rotulo: "↓", seta: "B" },
  "→": { tipo: "seta", rotulo: "→", seta: "C" },
  home: { tipo: "texto", rotulo: "Home", dados: "\x1b[H" },
  end: { tipo: "texto", rotulo: "End", dados: "\x1b[F" },
  pgup: { tipo: "texto", rotulo: "PgUp", dados: "\x1b[5~" },
  pgdn: { tipo: "texto", rotulo: "PgDn", dados: "\x1b[6~" },
  del: { tipo: "texto", rotulo: "Del", dados: "\x1b[3~" },
  // xterm's function keys: F1 to F4 as SS3, the others by number.
  ...Object.fromEntries(
    ["OP", "OQ", "OR", "OS", "[15~", "[17~", "[18~", "[19~", "[20~", "[21~", "[23~", "[24~"].map((sufixo, i) => [
      `f${i + 1}`,
      { tipo: "texto", rotulo: `F${i + 1}`, dados: `\x1b${sufixo}` },
    ]),
  ),
  joy: { tipo: "joystick", rotulo: "✥" },
  colar: { tipo: "acao", rotulo: "Colar", acao: "colar" },
  copiar: { tipo: "acao", rotulo: "Copiar", acao: "copiar" },
  compor: { tipo: "acao", rotulo: "Compor", acao: "compor" },
  buscar: { tipo: "acao", rotulo: "Buscar", acao: "buscar" },
  // Copy mode: the cursor and the selection by touch and by the mode's own keys.
  selecao: { tipo: "acao", rotulo: "Seleção", acao: "selecao" },
  "seleção": { tipo: "acao", rotulo: "Seleção", acao: "selecao" },
};

/** The bar from what the person wrote: names (any case) for the keys above, anything else typed as it is. */
export function lidas(texto: string): Tecla[] {
  return texto
    .split(/\s+/)
    .filter((p) => p !== "")
    .map((p) => NOMEADAS[p.toLowerCase()] ?? { tipo: "texto", rotulo: p, dados: p });
}

/** An arrow: `ESC [ x`, or `ESC O x` in the terminal's application cursor mode; with Ctrl or Alt, xterm's
 *  `ESC [ 1 ; m x`. */
export function seta(s: Seta, aplicacao: boolean, ctrl = false, alt = false): string {
  const m = 1 + (alt ? 2 : 0) + (ctrl ? 4 : 0);
  if (m > 1) return `\x1b[1;${m}${s}`;
  return aplicacao ? `\x1bO${s}` : `\x1b[${s}`;
}

/** What was typed, with the Ctrl and Alt the bar holds: Ctrl makes a letter (and `@[\]^_`, space and `?`) its
 *  control character, Alt puts an ESC before. Ctrl over anything else leaves it as it was. */
export function comModificadores(dados: string, ctrl: boolean, alt: boolean): string {
  let saida = dados;
  if (ctrl && [...dados].length === 1) {
    const c = dados.toUpperCase().charCodeAt(0);
    if (c >= 0x40 && c <= 0x5f) saida = String.fromCharCode(c & 0x1f);
    else if (dados === " ") saida = "\0";
    else if (dados === "?") saida = "\x7f";
  }
  return alt ? `\x1b${saida}` : saida;
}

/** Where the bar's keys are kept on the phone, and the font size the fingers pinched. */
export const GUARDADAS = "keep.teclas";
export const FONTE = "keep.fonte";
export const FONTE_MIN = 8;
export const FONTE_MAX = 32;

export function guardadas(): string {
  const g = localStorage.getItem(GUARDADAS);
  return g === null || g === DE_ANTES ? PADRAO : g;
}

/** The font that fits the computer's grid of a tab, `grade`, to the phone, which at `fonte` fits `cabe` (columns by
 *  lines): as small as its lines need to be whole; for a taller screen, not below FONTE_MIN. */
export function fonteNaGrade(fonte: number, cabe: [number, number], grade: [number, number]): number {
  const largura = (fonte * cabe[0]) / grade[0];
  const altura = Math.max(FONTE_MIN, Math.floor((fonte * cabe[1]) / grade[1]));
  // In tenths, down: a hair too wide would be a screen that scrolls to the side.
  return Math.max(1, Math.floor(Math.min(fonte, largura, altura) * 10) / 10);
}

/** What xterm.js sends by itself to a program that asked for it, not what is typed: the focus leaving and coming back
 *  (`?1004`) and the mouse (`?1000` to `?1003`) in the SGR and URXVT encodings; the X10 one goes by onBinary. */
export const ehAviso = (dados: string) => /^\x1b\[(?:[IO]|<?\d+;\d+;\d+[Mm])$/.test(dados);

/** A mouse report with no cell (`\x1b[<64;NaN;NaNM`): xterm.js counts it from the style of a screen that is no longer on
 *  the page. The Claude Code took its tail for typed text, and "aN;NaNM" stood in its box (pedido de 16/12/2026). */
export const ehMouseSemLugar = (dados: string) => /^\x1b\[<?\d+;(?:NaN;.*|.*;NaN)[Mm]$/.test(dados);

/** The font a pinch gives: the size it started at times how far the fingers went, within 8 and 32. */
export function fontePincada(inicio: number, distanciaInicio: number, distancia: number): number {
  if (distanciaInicio <= 0) return inicio;
  return Math.min(FONTE_MAX, Math.max(FONTE_MIN, Math.round((inicio * distancia) / distanciaInicio)));
}
