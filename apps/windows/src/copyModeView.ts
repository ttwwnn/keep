// Copy mode on a terminal of this window: the interface's own (packages/ui/copyModeView.ts), with what the computer
// decides — the copied text on the system's clipboard, and a click or the keyboard going elsewhere leaving the mode.

import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import * as copia from "@keep/ui/copyModeView";
import type { TermView } from "./terminals";

const options: copia.CopyOptions = {
  copy: (text) => writeText(text).catch(() => navigator.clipboard?.writeText(text)),
};

export { copyModeKey, endCopyMode, inCopyMode, readRows } from "@keep/ui/copyModeView";
export const startCopyMode = (view: TermView) => copia.startCopyMode(view, options);
export const toggleCopyMode = (view: TermView) => copia.toggleCopyMode(view, options);
