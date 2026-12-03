import { signal } from "@preact/signals";
// Keep's two themes, as the terminal and as the chrome around it.
//
// The chrome has no colours of its own (DESIGN.md): its ground is the
// terminal's background, a step further back for the sidebar, and its inks
// are white (or black) at three strengths. Colour is left to state.

import type { ISearchDecorationOptions } from "@xterm/addon-search";
import type { ITheme } from "@xterm/xterm";
import { contrast, isDark, mix, parseHex, rgba, scale, toHex, type Rgb } from "./color";
import { themeColors, themeFor, type ThemeColors } from "./themes";

export type Appearance = "auto" | "light" | "dark";

export interface Palette {
  dark: boolean;
  /** The terminal's background, and the strip's. */
  ground: string;
  /** The sidebar while the window is in use: a step further back. */
  recessed: string;
  /** The sidebar while the window is not in use (dark: the Finder's lighter tone). */
  recessedIdle: string;
  /** The cards': the ground a step further back still, a little translucent over the blur. */
  overlay: string;
  terminal: ITheme;
  /** How a search marks its matches in the terminal, legible on this ground. */
  search: ISearchDecorationOptions;
}

/** The amber of a hit in the lists, which a search in the terminal wears too. */
const HIT: Rgb = [255, 214, 10];

/**
 * How a search marks its matches on `ground`, for text in `ink`: the amber
 * mixed in as far as the text still reads on it — a highlight, not a block —
 * so a light ground gets a pale yellow and a dark one a dark amber, where a
 * fixed colour would suit only one of them. The match in front also has a
 * border.
 */
function searchOn(ground: Rgb, ink: Rgb): ISearchDecorationOptions {
  const reads = (most: number, ratio: number): string => {
    for (let share = most; share > 0.1; share -= 0.02) {
      const colour = mix(ground, HIT, share);
      if (contrast(ink, colour) >= ratio) return toHex(colour);
    }
    return toHex(mix(ground, HIT, 0.1));
  };
  return {
    matchBackground: reads(0.4, 4.5),
    activeMatchBackground: reads(0.7, 3),
    activeMatchBorder: "#ff9f0a",
    matchOverviewRuler: "#888888",
    activeMatchColorOverviewRuler: "#ffaa00",
  };
}

/**
 * What the window wears around a terminal's ground, from the ground alone
 * (the macOS app's KeepWindow.recessed and PickerView.deepened): dark or
 * light by how much light it gives off, the sidebar a step further back, the
 * cards a little further, the hue always the ground's own.
 */
function around(terminal: ITheme & { background: string; foreground: string }): Palette {
  const ground = parseHex(terminal.background) ?? [0, 0, 0];
  const dark = isDark(ground);
  // The cards take their step by the ground's brightness, as the macOS picker does, not by its luminance.
  const deep = Math.max(...ground) >= 128 ? 0.94 : 0.78;
  return {
    dark,
    ground: terminal.background,
    // Dark: the Finder's sidebar, measured (pedido de 12/11/2026): #131313 in use, #2d2d2d not.
    recessed: dark ? "#131313" : toHex(scale(ground, 0.955)),
    recessedIdle: dark ? "#2d2d2d" : toHex(scale(ground, 0.955)),
    overlay: rgba(scale(ground, deep), dark ? 0.86 : 0.9),
    terminal,
    search: searchOn(ground, parseHex(terminal.foreground) ?? [255, 255, 255]),
  };
}

/**
 * Keep Escuro: #242626 and the letter #fafafa (the picture of 12/11/2026); with Claude Code's dark-ansi theme, its
 * secondary text (white) is #fafafa too, and the background of the person's messages (brightBlack) is #a3e635 (lime green; the letter on it turns dark through `minimumContrastRatio`, terminals.ts).
 */
/** The person's messages in Keep Escuro (Claude Code's dark-ansi brightBlack). */
export const LIME_GREEN = "#a3e635";

/**
 * A theme's background as `rrggbb` (an alpha after it left out), or null when it is not a hex colour: from it the app
 * works out the ground Codex gives the person's messages and puts them on colour 8 (keep-proto `ground`).
 */
export function groundOf(background: string | undefined): string | null {
  const match = /^#([0-9a-f]{6})/i.exec(background ?? "");
  return match ? match[1].toLowerCase() : null;
}

const KEEP_ESCURO: Palette = around({
  background: "#242626",
  foreground: "#fafafa",
  cursor: "#ffffff",
  cursorAccent: "#242626",
  selectionBackground: "rgba(255, 255, 255, 0.26)",
  black: "#1d1f21",
  red: "#cc6666",
  green: "#b5bd68",
  yellow: "#f0c674",
  blue: "#81a2be",
  magenta: "#b294bb",
  cyan: "#8abeb7",
  white: "#fafafa",
  brightBlack: LIME_GREEN,
  brightRed: "#d54e53",
  brightGreen: "#b9ca4a",
  brightYellow: "#e7c547",
  brightBlue: "#7aa6da",
  brightMagenta: "#c397d8",
  brightCyan: "#70c0b1",
  brightWhite: "#fafafa",
});

/**
 * Keep Claro: a white ground, as Claude Code's light theme assumes, and
 * GitHub Light's palette, made to read on white (its "yellow" is a dark
 * brown on purpose).
 */
const KEEP_CLARO: Palette = around({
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
});

const ANSI_NAMES = [
  "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
  "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightMagenta", "brightCyan", "brightWhite",
] as const;

const worn = new WeakMap<ThemeColors, Palette>();

/**
 * A Ghostty theme as the terminal and as the window around it. The same
 * theme gives the same palette object, so what follows a palette is not
 * redone when nothing about it changed.
 */
export function paletteOf(colors: ThemeColors): Palette {
  const known = worn.get(colors);
  if (known) return known;
  const terminal = {
    background: colors.background,
    foreground: colors.foreground,
    cursor: colors.cursor ?? colors.foreground,
    cursorAccent: colors.cursorText ?? colors.background,
    // A theme that names no selection gets the cells swapped, as Ghostty draws one.
    selectionBackground: colors.selectionBackground ?? colors.foreground,
    selectionForeground: colors.selectionForeground ?? (colors.selectionBackground ? undefined : colors.background),
    ...Object.fromEntries(ANSI_NAMES.map((name, slot) => [name, colors.ansi[slot]])),
  };
  const palette = around(terminal);
  worn.set(colors, palette);
  return palette;
}

const systemDark = () =>
  typeof window !== "undefined" && window.matchMedia?.("(prefers-color-scheme: dark)").matches === true;

/**
 * The palette of an appearance and of the theme chosen, if one: the theme's
 * own when the catalogue has it, else Keep's dark or light.
 */
export function resolvePalette(appearance: Appearance, choice = ""): Palette {
  const dark = appearance === "dark" || (appearance === "auto" && systemDark());
  const name = themeFor(choice, dark);
  const colors = name ? themeColors(name) : undefined;
  if (colors) return paletteOf(colors);
  return dark ? KEEP_ESCURO : KEEP_CLARO;
}

/** Follow the system while the appearance is automatic. */
export function onSystemAppearanceChange(callback: () => void): () => void {
  const query = window.matchMedia?.("(prefers-color-scheme: dark)");
  if (!query) return () => {};
  query.addEventListener("change", callback);
  return () => query.removeEventListener("change", callback);
}

/** The chrome's colours as CSS variables on the document. */
export function applyPalette(palette: Palette): void {
  const root = document.documentElement;
  const ink = palette.dark ? "255, 255, 255" : "0, 0, 0";
  root.dataset.theme = palette.dark ? "dark" : "light";
  root.style.colorScheme = palette.dark ? "dark" : "light";
  const vars: Record<string, string> = {
    "--ground": palette.ground,
    "--recessed-key": palette.recessed,
    "--recessed-idle": palette.recessedIdle,
    // The sidebar's inks, as the macOS app draws them (Palette in
    // WorkspaceSidebar.swift), which the footers and the menus share.
    "--ink": `rgba(${ink}, ${palette.dark ? 0.96 : 0.92})`,
    "--ink-resting": `rgba(${ink}, ${palette.dark ? 0.6 : 0.75})`,
    "--ink-faint": `rgba(${ink}, ${palette.dark ? 0.38 : 0.55})`,
    // The row at the top (TabStripView.swift): the tab's text, its dim and
    // hover inks, its fill, hover fill and edge, the glass a chosen tab
    // wears, and the ground the round controls stand on.
    "--chrome-text": `rgba(${ink}, ${palette.dark ? 0.92 : 0.85})`,
    "--chrome-dim": `rgba(${ink}, 0.45)`,
    "--chrome-hover": `rgba(${ink}, ${palette.dark ? 0.72 : 0.66})`,
    "--tab-fill": `rgba(${ink}, ${palette.dark ? 0.22 : 0.14})`,
    "--tab-hover": `rgba(${ink}, ${palette.dark ? 0.05 : 0.035})`,
    "--tab-edge": `rgba(${ink}, ${palette.dark ? 0.16 : 0.1})`,
    "--control-fill": `rgba(${ink}, ${palette.dark ? 0.09 : 0.06})`,
    "--control-hover": `rgba(${ink}, ${palette.dark ? 0.22 : 0.12})`,
    "--chrome-off": `rgba(${ink}, 0.09)`,
    "--ink-rgb": ink,
    "--edge-attention": palette.dark ? "#ffffff" : "rgb(40, 30, 20)",
    "--attention-fill": palette.dark ? "rgb(255, 120, 20)" : "rgb(255, 106, 0)",
    "--wash": `rgba(${ink}, ${palette.dark ? 0.09 : 0.07})`,
    "--wash-strong": `rgba(${ink}, ${palette.dark ? 0.14 : 0.11})`,
    "--rule": `rgba(${ink}, 0.08)`,
    // The thin rim of a side panel's card (the sidebar, the files panel), as the Finder draws its sidebar on
    // macOS 26 (FloatingPanelBackdrop in SidebarHost.swift): white 8% on a dark ground, black 7% on a light one.
    "--panel-rim": palette.dark ? "rgba(255, 255, 255, 0.08)" : "rgba(0, 0, 0, 0.07)",
    // The card of the picker: the terminal's ground, a step further back (x0.78
    // dark, x0.94 light), a little translucent over the blur.
    "--overlay": palette.overlay,
    "--card-select": palette.dark ? "rgba(255, 255, 255, 0.2)" : "rgba(0, 0, 0, 0.1)",
    "--shadow": "0 18px 48px rgba(0, 0, 0, 0.62)",
    // DESIGN.md's state dots, in OKLCH: attached, busy, idle.
    // A step darker on a light ground, as the macOS app lowers them.
    "--dot-attached": palette.dark ? "oklch(0.76 0.14 150)" : "oklch(0.54 0.14 150)",
    "--dot-busy": palette.dark ? "oklch(0.82 0.15 85)" : "oklch(0.60 0.15 85)",
    "--dot-idle": palette.dark ? "oklch(0.70 0.05 250)" : "oklch(0.48 0.05 250)",
    // The mark of a tab at work: Claude Code's orange, Codex's blue-green.
    "--mark-claude": palette.dark ? "oklch(0.72 0.15 48)" : "oklch(0.50 0.15 48)",
    "--mark-codex": palette.dark ? "oklch(0.78 0.11 200)" : "oklch(0.56 0.11 200)",
    "--danger": palette.dark ? "#ff453a" : "#ff3b30",
    // The usage footer's: amber from 75%, red from 90% (the usage panel's
    // thresholds), and the attached green for the account a tab is on — a
    // step darker on a light ground, as the macOS footer's are.
    "--attention": palette.dark ? "oklch(0.82 0.15 85)" : "oklch(0.60 0.15 85)",
    "--critical": palette.dark ? "oklch(0.70 0.19 27)" : "oklch(0.48 0.19 27)",
    "--live": palette.dark ? "oklch(0.76 0.14 150)" : "oklch(0.54 0.14 150)",
  };
  for (const [name, value] of Object.entries(vars)) root.style.setProperty(name, value);
  document.body.style.background = palette.ground;
}

export function defaultFontFamily(platform: string): string {
  if (platform === "windows") return "'Cascadia Mono', 'Cascadia Code', Consolas, monospace";
  if (platform === "macos") return "Menlo, monospace";
  return "'DejaVu Sans Mono', 'Liberation Mono', monospace";
}

/**
 * The terminal's text at 100%: 13 points, Ghostty's own default, a quarter
 * up — what the macOS app calls 100% (GhosttyApp.textBoost).
 */
export const DEFAULT_FONT_SIZE = 16.25;

/** Whether the window is out of use: the sidebar's tone and its states' hues follow it. */
export const windowIdle = signal(false);

/**
 * The five hues the sidebar's states wear while the window is out of use, on a
 * dark ground (the macOS app's `Palette.Resting`; the dots and marks take
 * them from styles.css, the titles and the badge from `tabLook`).
 */
export const RESTING = {
  red: "#a14944",
  orange: "#a1762c",
  yellow: "#a1922c",
  green: "#40924c",
  blue: "#2c69a1",
  // The Finder's sidebar at rest, over #2d2d2d (17/11/2026): an item's name, a heading or what is secondary, the
  // selected item's pill and its name.
  text: "#919191",
  faint: "#6e6e6e",
  selection: "#222222",
  selectedText: "#195699",
} as const;

/** The sidebar in the Finder's two tones: the darker while the window is in use, the lighter while it is not. */
export function watchWindowFocus(): void {
  const set = () => {
    windowIdle.value = !document.hasFocus();
    document.documentElement.classList.toggle("window-idle", windowIdle.value);
  };
  window.addEventListener("focus", set);
  window.addEventListener("blur", set);
  set();
}
