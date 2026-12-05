// The window's keyboard, by the conventions of Windows Terminal and Chrome.
//
// Matched on `code` — the key's place on the keyboard — rather than on the
// character it types, so a chord works the same on an ABNT2 layout as on a
// US one, and a dead key never stands in the way of one.
//
// These are the defaults. The chords that are a palette command's (`COMMAND_OF`)
// give way to the key the person gave that command (atalhos.ts, input.ts).

import type { CommandId } from "./commands";
import { layoutBase } from "./kittyKeys";

export type Action =
  | { kind: "newTab" }
  | { kind: "reopenTab" }
  | { kind: "newWorkspace" }
  | { kind: "newWindow" }
  | { kind: "nextTab" }
  | { kind: "previousTab" }
  | { kind: "goToTab"; index: number }
  | { kind: "lastTab" }
  | { kind: "picker" }
  | { kind: "palette" }
  | { kind: "searchAll" }
  | { kind: "findInTab" }
  | { kind: "findOnScreen" }
  | { kind: "zoomIn" }
  | { kind: "zoomOut" }
  | { kind: "zoomReset" }
  | { kind: "splitRight" }
  | { kind: "splitDown" }
  | { kind: "rename" }
  | { kind: "copy" }
  | { kind: "paste" }
  | { kind: "pasteImage" }
  | { kind: "nextWorkspace" }
  | { kind: "previousWorkspace" }
  | { kind: "toggleSidebar" }
  | { kind: "selectAll" }
  | { kind: "clearScreen" }
  | { kind: "fullscreen" }
  | { kind: "settings" }
  | { kind: "focusPane"; direction: PaneWay }
  | { kind: "resizePane"; direction: PaneWay }
  | { kind: "toggleFloat" }
  | { kind: "minimizeFloat" }
  | { kind: "copyMode" }
  | { kind: "focusBack" }
  | { kind: "focusForward" }
  | { kind: "insertPath" };

/** What a key does at the window: one of these chords, or the command the person gave the key (atalhos.ts `chordFor`). */
export type Chord = Action | { kind: "command"; id: CommandId };

/** The palette's command each of these chords is: given another key, or none, the command no longer answers to it. */
export const COMMAND_OF: Readonly<Partial<Record<Action["kind"], CommandId>>> = {
  toggleSidebar: "toggleSidebar",
  splitRight: "splitRight",
  splitDown: "splitDown",
  toggleFloat: "toggleFloat",
  minimizeFloat: "minimizeFloat",
  copyMode: "copyMode",
  newWindow: "newWindow",
  focusBack: "focusBack",
  focusForward: "focusForward",
  insertPath: "insertPath",
  settings: "settings",
  fullscreen: "fullscreen",
  newTab: "newTab",
  newWorkspace: "newWorkspace",
  reopenTab: "reopenClosedTab",
  pasteImage: "pasteImage",
  zoomIn: "fontBigger",
  zoomOut: "fontSmaller",
};

/** The way an arrow points between panes. */
export type PaneWay = "left" | "right" | "up" | "down";

const ARROWS: Record<string, PaneWay> = { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" };

export interface KeyLike {
  key: string;
  code: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  /** "AltGraph": Ctrl and Alt held on a layout that has AltGr. */
  getModifierState?(key: string): boolean;
}

/**
 * Whether the key typed a character with AltGr — which Windows sends as Ctrl
 * and Alt —, which is text and no chord: on a German keyboard Ctrl+Alt+] is
 * the ~, on a Spanish one Ctrl+Alt+[ and ] are the [ and ], on the ABNT2
 * Ctrl+Alt+] is the ª. A key with no character of its own on AltGr comes as
 * the one it has with nothing held (the layout's, kittyKeys.ts `layoutBase`),
 * and is the chord. Without the layout, or with Shift on a key that is not a
 * letter (whose shifted character the layout does not say), it is the chord.
 */
export function typedWithAltGr(ev: KeyLike): boolean {
  const base = layoutBase(ev.code);
  if (base === undefined || !ev.getModifierState?.("AltGraph") || [...ev.key].length !== 1) return false;
  if (ev.shiftKey && base.toLowerCase() === base.toUpperCase()) return false;
  return ev.key.toLowerCase() !== base.toLowerCase();
}

/**
 * The window's own chord, if this is one. `mac` takes ⌘ where Windows takes
 * Ctrl — the app is built for Windows and only developed on a Mac.
 *
 * Nothing closes a tab from the keyboard: on the Mac the person turned ⌘W
 * off, and a tab holds work that a slipped finger should not end. A character
 * typed with AltGr is never a chord (`typedWithAltGr`).
 */
export function shortcut(ev: KeyLike, mac = false): Action | null {
  if (!mac && typedWithAltGr(ev)) return null;
  const mod = mac ? ev.metaKey : ev.ctrlKey;
  const otherMod = mac ? ev.ctrlKey : ev.metaKey;
  if (ev.code === "F2" && !mod && !ev.shiftKey && !ev.altKey) return { kind: "rename" };
  if (ev.code === "F11" && !mod && !ev.shiftKey && !ev.altKey && !otherMod) return { kind: "fullscreen" };
  // Between the panes of a tab, as in Windows Terminal: Alt and an arrow go to
  // the pane beside, with Shift they move its divider.
  if (ev.altKey && !ev.ctrlKey && !ev.metaKey && ARROWS[ev.code]) {
    return { kind: ev.shiftKey ? "resizePane" : "focusPane", direction: ARROWS[ev.code] };
  }
  // With Alt and the modifier: the palette (Ctrl+Shift+Alt+P, as the Mac's ⌘⇧P with Alt for the shell's Ctrl+P),
  // a new window (Ctrl+Shift+Alt+N: the Mac's ⇧⌘N, whose Windows chord is taken by the new workspace, with Alt),
  // the find bar on the screen (Ctrl+Alt+F; Ctrl+F is the search of the pane's history),
  // and workspace to workspace: Ctrl+Alt+PageDown / PageUp (Ctrl+Alt+Tab is the system's).
  if (mod && ev.altKey && !otherMod) {
    // Ctrl+Shift+Alt+T brings back the tab closed last (the Mac's ⇧⌘T; Ctrl+Shift+T is the new tab here).
    if (ev.shiftKey) {
      if (ev.code === "KeyT") return { kind: "reopenTab" };
      // The floating pane put away or shown again (the Mac's ⌥⌘M; Ctrl+Alt+M is a character with AltGr on some
      // layouts), and copy mode (the Mac's ⇧⌘C; Ctrl+Shift+C is the copy here).
      if (ev.code === "KeyM") return { kind: "minimizeFloat" };
      if (ev.code === "KeyC") return { kind: "copyMode" };
      // Paths typed where the cursor is, picked from the disk (the Mac's ⌃⌘I).
      if (ev.code === "KeyI") return { kind: "insertPath" };
      return ev.code === "KeyP" ? { kind: "palette" } : ev.code === "KeyN" ? { kind: "newWindow" } : null;
    }
    // The pane in front floats over its tab, or goes back to the split (the Mac's ⌥⌘↩).
    if (ev.code === "Enter" || ev.code === "NumpadEnter") return { kind: "toggleFloat" };
    if (ev.code === "PageDown") return { kind: "nextWorkspace" };
    if (ev.code === "PageUp") return { kind: "previousWorkspace" };
    if (ev.code === "KeyF") return { kind: "findOnScreen" };
    // Back and forth through where the keyboard has been, as a browser through its pages (the Mac's ⌥⌘[ and ⌥⌘]).
    if (ev.code === "BracketLeft") return { kind: "focusBack" };
    if (ev.code === "BracketRight") return { kind: "focusForward" };
    return null;
  }
  if (!mod || ev.altKey || otherMod) return null;
  if (ev.code === "Tab") return ev.shiftKey ? { kind: "previousTab" } : { kind: "nextTab" };
  if (ev.shiftKey) {
    switch (ev.code) {
      case "KeyT":
        return { kind: "newTab" };
      case "KeyN":
        return { kind: "newWorkspace" };
      case "KeyP":
        return { kind: "picker" };
      case "KeyF":
        return { kind: "searchAll" };
      case "KeyD":
        return { kind: "splitRight" };
      case "KeyE":
        return { kind: "splitDown" };
      case "KeyC":
        return { kind: "copy" };
      case "KeyV":
        return { kind: "pasteImage" };
      // The terminal's own Ctrl+B, Ctrl+A and Ctrl+L are the shell's, so these take Shift.
      case "KeyB":
        return { kind: "toggleSidebar" };
      case "KeyA":
        return { kind: "selectAll" };
      case "KeyL":
        return { kind: "clearScreen" };
      // Shift with = types +: Ctrl+Shift+= is Ctrl++.
      case "Equal":
        return { kind: "zoomIn" };
    }
    return null;
  }
  switch (ev.code) {
    case "Equal":
    case "NumpadAdd":
      return { kind: "zoomIn" };
    case "Minus":
    case "NumpadSubtract":
      return { kind: "zoomOut" };
    case "Digit0":
    case "Numpad0":
      return { kind: "zoomReset" };
    case "KeyF":
      return { kind: "findInTab" };
    case "Comma":
      return { kind: "settings" };
    case "KeyV":
      return { kind: "paste" };
  }
  const digit = /^(?:Digit|Numpad)([1-9])$/.exec(ev.code);
  if (digit) {
    // Chrome's: the ninth is the last, however many there are.
    const n = Number(digit[1]);
    return n === 9 ? { kind: "lastTab" } : { kind: "goToTab", index: n - 1 };
  }
  return null;
}

/** Shift+Enter: Claude Code reads ESC+CR as a new line rather than as send. */
export const isShiftEnter = (ev: KeyLike) =>
  (ev.code === "Enter" || ev.code === "NumpadEnter") && ev.shiftKey && !ev.ctrlKey && !ev.altKey && !ev.metaKey;

export const SHIFT_ENTER_SEQUENCE = "\x1b\r";

/** Ctrl+C on its own: copy when something is selected, ^C otherwise. */
export const isPlainCopy = (ev: KeyLike, mac = false) =>
  ev.code === "KeyC" && (mac ? ev.metaKey : ev.ctrlKey) && !ev.shiftKey && !ev.altKey;

/** Ctrl+X on its own (⌘X on a Mac): cut when something is selected, ^X otherwise. */
export const isPlainCut = (ev: KeyLike, mac = false) =>
  ev.code === "KeyX" && (mac ? ev.metaKey : ev.ctrlKey) && !ev.shiftKey && !ev.altKey;

/**
 * What a program is sent to read the image on the clipboard: Claude Code
 * answers Alt+V on Windows and Ctrl+V elsewhere. The terminal's own paste
 * is Ctrl+V (⌘V), which is text.
 */
export const imagePasteSequence = (mac = false) => (mac ? "\x16" : "\x1bv");
