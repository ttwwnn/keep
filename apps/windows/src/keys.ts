// The window's keyboard, by the conventions of Windows Terminal and Chrome.
//
// Matched on `code` — the key's place on the keyboard — rather than on the
// character it types, so a chord works the same on an ABNT2 layout as on a
// US one, and a dead key never stands in the way of one.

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
  | { kind: "copyMode" };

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
}

/**
 * The window's own chord, if this is one. `mac` takes ⌘ where Windows takes
 * Ctrl — the app is built for Windows and only developed on a Mac.
 *
 * Nothing closes a tab from the keyboard: on the Mac the person turned ⌘W
 * off, and a tab holds work that a slipped finger should not end.
 */
export function shortcut(ev: KeyLike, mac = false): Action | null {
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
      return ev.code === "KeyP" ? { kind: "palette" } : ev.code === "KeyN" ? { kind: "newWindow" } : null;
    }
    // The pane in front floats over its tab, or goes back to the split (the Mac's ⌥⌘↩).
    if (ev.code === "Enter" || ev.code === "NumpadEnter") return { kind: "toggleFloat" };
    if (ev.code === "PageDown") return { kind: "nextWorkspace" };
    if (ev.code === "PageUp") return { kind: "previousWorkspace" };
    if (ev.code === "KeyF") return { kind: "findOnScreen" };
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
