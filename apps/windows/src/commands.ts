// What the palette can run: a closed list, as the macOS app's `Command` is —
// the set of things worth typing three letters to reach, not a scrape of a
// menu that nests and repeats itself. They are the Mac's, in its three groups,
// but the cursor's effect, which xterm.js has no way to draw
// (docs/paridade-windows.md); the settings, full screen, the drop-down window
// and pasting an image only Windows has.
//
// A command is its spec (what it is called, where it is listed, how it is
// drawn) and a binding (what runs). Its key is the person's to change
// (atalhos.ts): the default is the one atalhos.cases.json gives it, the one in
// force atalhosStore's. The specs are here. The window binds what it can do
// itself in palette/bindings.ts, as defaults. What belongs to another part of
// the app is bound by that part, with `registerCommand` — which wins over a
// default, early or late — and shows dim in the list until it is:
//
//   toggleVerticalTabs   the tabs' side-bar-only layout
//   newWindow            a second window (windowSync.ts)
//   quickWindow          the drop-down terminal (quick/main.ts); the Mac's is a menu item, and this has no menu
//   removeWorkspace      take a workspace off this window's list
//
// The two commands that open a list — the themes and the fonts — do not run
// anything from the palette: the card shows the list itself, in place of its
// own (ui/Picker.tsx), the same ones the settings open (ui/ThemePicker.tsx,
// ui/FontPicker.tsx).

import type { GlyphName } from "./palette/glyphs";
import { quickChord } from "./quick/chord";

export type CommandId =
  | "toggleSidebar"
  | "toggleVerticalTabs"
  | "splitRight"
  | "splitDown"
  | "toggleFloat"
  | "minimizeFloat"
  | "copyMode"
  | "closePane"
  | "newWindow"
  | "focusBack"
  | "focusForward"
  | "settings"
  | "fullscreen"
  | "quickWindow"
  | "newTab"
  | "newWorkspace"
  | "closeTab"
  | "reopenClosedTab"
  | "insertPath"
  | "toggleNotifications"
  | "removeWorkspace"
  | "killWorkspace"
  | "pasteImage"
  | "chooseTheme"
  | "chooseFont"
  | "fontBigger"
  | "fontSmaller"
  | "fontReset"
  | "clearTheme";

/** Where a command is listed, and a name the query matches it by. */
export type CommandGroup = "janela" | "workspace" | "aparência";

/** A list the palette shows in place of its own. */
export type CatalogId = "themes" | "fonts";

export interface CommandSpec {
  id: CommandId;
  title: string;
  group: CommandGroup;
  icon: GlyphName;
  /** The chord of the one whose key the system holds (the drop-down window's, chosen in the settings), as the keys it is drawn with: asked each time the list is drawn. */
  chord?: () => readonly string[];
  /** Said in red, because these do not undo. */
  destructive?: boolean;
  /** Choosing it opens this list rather than doing something. */
  opens?: CatalogId;
}

/** In the order the palette lists them: the Mac's, group by group, then what only Windows has. */
export const COMMANDS: readonly CommandSpec[] = [
  { id: "toggleSidebar", title: "Alternar a barra lateral", group: "janela", icon: "sidebar" },
  { id: "toggleVerticalTabs", title: "Alternar abas verticais", group: "janela", icon: "verticalTabs" },
  { id: "splitRight", title: "Dividir à direita", group: "janela", icon: "splitRight" },
  { id: "splitDown", title: "Dividir abaixo", group: "janela", icon: "splitDown" },
  { id: "toggleFloat", title: "Flutuar este painel, ou devolvê-lo à divisão", group: "janela", icon: "float" },
  { id: "minimizeFloat", title: "Guardar o painel flutuante, ou mostrá-lo de novo", group: "janela", icon: "floatAway" },
  { id: "copyMode", title: "Modo de cópia: selecionar pelo teclado", group: "janela", icon: "copyMode" },
  // Nothing closes a pane or a tab from the keyboard by default (keys.ts).
  { id: "closePane", title: "Fechar este painel", group: "janela", icon: "closePane", destructive: true },
  { id: "newWindow", title: "Nova janela", group: "janela", icon: "newWindow" },
  // Where the keyboard was before, and after: the window's focus history (focusHistory.ts).
  { id: "focusBack", title: "Voltar ao painel, aba ou workspace de antes", group: "janela", icon: "back" },
  { id: "focusForward", title: "Avançar ao painel, aba ou workspace de depois", group: "janela", icon: "forward" },
  { id: "settings", title: "Configurações", group: "janela", icon: "settings" },
  { id: "toggleNotifications", title: "Ligar ou desligar as notificações", group: "janela", icon: "bell" },
  { id: "fullscreen", title: "Tela cheia", group: "janela", icon: "fullscreen" },
  { id: "quickWindow", title: "Janela rápida", group: "janela", icon: "quickWindow", chord: quickChord },

  { id: "newTab", title: "Nova aba", group: "workspace", icon: "newTab" },
  { id: "newWorkspace", title: "Novo workspace…", group: "workspace", icon: "folderPlus" },
  { id: "closeTab", title: "Fechar esta aba", group: "workspace", icon: "close", destructive: true },
  { id: "reopenClosedTab", title: "Reabrir a aba fechada", group: "workspace", icon: "undo" },
  // Paths typed where the cursor is, picked from the disk; in a tab of another computer, asked for (input.ts).
  { id: "insertPath", title: "Inserir um caminho…", group: "workspace", icon: "insertPath" },
  { id: "removeWorkspace", title: "Remover este workspace da janela", group: "workspace", icon: "hide", destructive: true },
  { id: "killWorkspace", title: "Encerrar este workspace", group: "workspace", icon: "kill", destructive: true },
  { id: "pasteImage", title: "Colar imagem", group: "workspace", icon: "image" },

  { id: "chooseTheme", title: "Mudar o tema…", group: "aparência", icon: "theme", opens: "themes" },
  { id: "chooseFont", title: "Mudar a fonte…", group: "aparência", icon: "font", opens: "fonts" },
  // The zoom's steps, as Ctrl+= and Ctrl+- are. Resetting the size has no key
  // by default: it puts the face back as well, which Ctrl+0 does not.
  { id: "fontBigger", title: "Texto maior", group: "aparência", icon: "fontBigger" },
  { id: "fontSmaller", title: "Texto menor", group: "aparência", icon: "fontSmaller" },
  { id: "fontReset", title: "Redefinir o tamanho do texto", group: "aparência", icon: "reset" },
  { id: "clearTheme", title: "Usar o tema do Keep", group: "aparência", icon: "undo" },
];

export function commandSpec(id: CommandId): CommandSpec {
  const spec = COMMANDS.find((c) => c.id === id);
  if (!spec) throw new Error(`comando desconhecido: ${id}`);
  return spec;
}

export interface CommandBinding {
  run(): void;
  /** Whether it can run now; a binding without it always can. Read where the list is drawn, so it may follow signals. */
  enabled?(): boolean;
}

const bindings = new Map<CommandId, CommandBinding>();

/** Bind a command; binding one again replaces what was bound, which is how another part of the app takes over a default. */
export function registerCommand(id: CommandId, binding: CommandBinding): void {
  bindings.set(id, binding);
}

/**
 * Bind a command only if nothing is bound yet: what the window does of itself
 * (palette/bindings.ts), which never takes a command back from the part of the
 * app that owns it — however early in the start that part bound it.
 */
export function registerDefault(id: CommandId, binding: CommandBinding): void {
  if (!bindings.has(id)) bindings.set(id, binding);
}

/** Whether a command has something to run now. Dim in the palette, and never chosen, when not. */
export function isEnabled(id: CommandId): boolean {
  // One that opens a list has nothing bound: the palette shows the list itself.
  if (commandSpec(id).opens) return true;
  const binding = bindings.get(id);
  return binding !== undefined && (binding.enabled?.() ?? true);
}

/** Run a command if it can be; whether it did. */
export function runCommand(id: CommandId): boolean {
  const binding = bindings.get(id);
  if (!binding || !isEnabled(id)) return false;
  binding.run();
  return true;
}
