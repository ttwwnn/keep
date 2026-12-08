// What can be clicked in a terminal's text: web addresses, and the files and
// folders it names.
//
// The macOS app's terminal does the same (Model/LinkOpener.swift): a click on
// an address, or on a path that exists, opens it, and a right-click offers
// "Abrir link" and "Copiar link" on an address, "Abrir", "Mostrar no Finder"
// and "Copiar caminho" on a path. Ctrl takes the place of ⌘. A path is only a
// link when the file system says it is there, so the words around it are not
// underlined for nothing.

import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { IBuffer, IDisposable, ILink, Terminal } from "@xterm/xterm";
import { around, indexAt, rangeOf, reachesEdge as reachesEdgeOf, type Logical } from "@keep/ui/lines";
import * as api from "./api";
import {
  flatten,
  FOLDER_REACH,
  foldersNamed,
  pathTokens,
  runsWhenOpened,
  tokenAt,
  type Candidate,
  type Flavor,
  type PathToken,
  type Where,
} from "./paths";
import type { MenuItem } from "./ui/common";
import { addressesIn, filePath, isOpenable } from "./urls";

export interface LinkEnv {
  flavor: Flavor;
  /** ⌘ takes the place of Ctrl: the app developed on a Mac. */
  mac: boolean;
  /** Where the pane's program works; empty when unknown. */
  cwd(): string;
  home(): string;
  /** Other folders a bare file name may be in: those of the files of the pane's Codex conversation. */
  folders?(): string[];
  /** A quiet line for the person. */
  say(message: string): void;
}

/** How long a second click has to follow the first to make a double one (Windows' default). */
const DOUBLE_CLICK_MS = 500;
/** How far a press may move and still be a click. */
const CLICK_SLOP = 4;

// ---------------------------------------------------------------- the screen as lines (@keep/ui/lines)

/** The folders the rows within `FOLDER_REACH` of buffer line `y` name, where a bare file name on it may be. */
function foldersNear(buffer: IBuffer, y: number, where: Where): string[] {
  const rows: string[] = [];
  const first = Math.max(0, y - FOLDER_REACH);
  for (let i = first; i <= y + FOLDER_REACH; i++) {
    const line = buffer.getLine(i);
    if (!line) break;
    rows.push(line.translateToString(true));
  }
  return foldersNamed(rows, y - first, where);
}

// ---------------------------------------------------------------- opening

const fileManager = (mac: boolean) => (mac ? "Finder" : "Explorer");

const nameOf = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/**
 * Open what a click found. A folder opens in the file manager. A file opens
 * with what the system opens it with — unless that would run it, which a click
 * on text that a program printed is not the way to ask for: those are shown
 * in the file manager instead.
 */
export async function openFound(path: string, dir: boolean, env: LinkEnv): Promise<void> {
  try {
    if (!dir && runsWhenOpened(path)) {
      await api.revealPath(path);
      env.say(`${nameOf(path)} não é aberto por um clique: foi mostrado no ${fileManager(env.mac)}.`);
    } else {
      await api.openPath(path);
    }
  } catch (error) {
    env.say(`Não foi possível abrir ${nameOf(path)}: ${String(error)}`);
  }
}

async function openAddress(url: string, env: LinkEnv): Promise<void> {
  const local = filePath(url, env.flavor);
  if (/^file:/i.test(url)) {
    if (local === undefined) {
      env.say("Esse endereço de arquivo não é daqui.");
      return;
    }
    const [hit] = await api.findPaths([[local]]).catch(() => [null]);
    if (!hit) env.say(`${nameOf(local)} não foi encontrado.`);
    else await openFound(hit.path, hit.dir, env);
    return;
  }
  try {
    await api.openUrl(url);
  } catch (error) {
    env.say(`Não foi possível abrir ${url}: ${String(error)}`);
  }
}

// ---------------------------------------------------------------- asking the file system

interface Cached {
  at: number;
  hits: (api.PathHit | null)[];
}

const TTL_MS = 2500;
const cache = new Map<string, Cached>();

/** Ask which of each group of spellings exists, remembering the answer for a moment: hovering a line again costs nothing. */
async function exists(groups: string[][]): Promise<(api.PathHit | null)[]> {
  if (groups.length === 0) return [];
  const key = JSON.stringify(groups);
  const known = cache.get(key);
  if (known && Date.now() - known.at < TTL_MS) return known.hits;
  const hits = await api.findPaths(groups).catch(() => groups.map(() => null));
  if (cache.size > 200) cache.clear();
  cache.set(key, { at: Date.now(), hits });
  return hits;
}

interface Found {
  token: PathToken;
  candidate: Candidate;
  path: string;
  dir: boolean;
}

async function resolveTokens(tokens: PathToken[]): Promise<Found[]> {
  const flat = tokens.map(flatten);
  const hits = await exists(flat.map((list) => list.map((f) => f.path)));
  const found: Found[] = [];
  tokens.forEach((token, i) => {
    const hit = hits[i];
    if (hit) found.push({ token, candidate: flat[i][hit.index].candidate, path: hit.path, dir: hit.dir });
  });
  return found;
}

// ---------------------------------------------------------------- the links

/** The window's focus, to tell a click that only brought the window forward. */
let windowFocusedAt = 0;

if (typeof window !== "undefined") window.addEventListener("focus", () => (windowFocusedAt = Date.now()));

export interface Links extends IDisposable {
  /** Items for the menu of a right-click on an address or a path; none where there is none. */
  menu(event: MouseEvent): Promise<(MenuItem | "separator")[]>;
  /** A link the program drew behind its text (OSC 8) was clicked. */
  activateDrawn(event: MouseEvent, url: string): void;
}

/**
 * Link the terminal's addresses and paths. Either opens on a plain click that
 * is nothing else — one press, not dragged, not the first of two, in a pane
 * that already had the keyboard — and on Ctrl-click at once.
 */
export function installLinks(term: Terminal, host: HTMLElement, env: LinkEnv): Links {
  const where = (): Where => ({ flavor: env.flavor, cwd: env.cwd(), home: env.home() });
  const ctrl = (e: MouseEvent) => (env.mac ? e.metaKey : e.ctrlKey) && !e.shiftKey && !e.altKey;

  let down: { x: number; y: number; at: number; focused: boolean } | undefined;
  let pending: ReturnType<typeof setTimeout> | undefined;
  // Seen before the terminal's own handler takes the focus.
  const onDown = (e: MouseEvent) => {
    clearTimeout(pending);
    down = {
      x: e.clientX,
      y: e.clientY,
      at: Date.now(),
      focused: document.hasFocus() && document.activeElement === term.textarea && Date.now() - windowFocusedAt > 500,
    };
  };
  host.addEventListener("mousedown", onDown, true);

  /** What a click does with a link: open it at once on Ctrl-click, or after the double-click interval on a plain one. */
  const activate = (e: MouseEvent, open: () => void) => {
    if (e.button !== 0) return;
    if (ctrl(e)) {
      open();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.shiftKey || e.altKey || e.detail !== 1) return;
    if (!down?.focused || term.hasSelection() || Math.hypot(e.clientX - down.x, e.clientY - down.y) >= CLICK_SLOP) return;
    const pressed = down.at;
    clearTimeout(pending);
    // A double click selects the word: wait the interval out, and a press in it cancels.
    pending = setTimeout(() => {
      if (down?.at === pressed) open();
    }, DOUBLE_CLICK_MS);
  };

  /** Whether a row reaches the edge, give or take the margin a program keeps there (Claude Code keeps two columns). */
  const reachesEdge = (line: Logical) => reachesEdgeOf(line, term.cols);

  const provider = term.registerLinkProvider({
    provideLinks(y, callback) {
      const buffer = term.buffer.active;
      const { lines, row } = around(buffer, y - 1);
      if (lines[row].text === "") return callback(undefined);
      const texts = lines.map((l) => l.text);

      const links: ILink[] = [];
      for (const hit of addressesIn(texts, row, (i) => reachesEdge(lines[i]))) {
        links.push({
          range: rangeOf(lines, hit.pieces),
          text: hit.url,
          decorations: { underline: true, pointerCursor: true },
          activate: (e) => activate(e, () => void openAddress(hit.url, env)),
        });
      }

      const here = where();
      const tokens = pathTokens(texts, row, here, [...foldersNear(buffer, y - 1, here), ...(env.folders?.() ?? [])]);
      if (tokens.length === 0) return callback(links.length > 0 ? links : undefined);
      void resolveTokens(tokens).then((found) => {
        for (const f of found) {
          links.push({
            range: rangeOf(lines, f.candidate.pieces),
            text: f.path,
            decorations: { underline: true, pointerCursor: true },
            activate: (e) => activate(e, () => void openFound(f.path, f.dir, env)),
          });
        }
        // Where two cover the same cells the first stays: an address wins over a path in it.
        links.sort((a, b) => a.range.start.y - b.range.start.y || a.range.start.x - b.range.start.x);
        const kept: ILink[] = [];
        for (const link of links) {
          const last = kept[kept.length - 1];
          const clash = last && (link.range.start.y < last.range.end.y || (link.range.start.y === last.range.end.y && link.range.start.x <= last.range.end.x));
          if (!clash) kept.push(link);
        }
        callback(kept.length > 0 ? kept : undefined);
      });
    },
  });

  /** The cell under a mouse event, as a buffer line from 0 and a column from 0. */
  const cellAt = (e: MouseEvent): { y: number; column: number } | undefined => {
    const screen = term.element?.querySelector<HTMLElement>(".xterm-screen");
    if (!screen || term.cols === 0 || term.rows === 0) return undefined;
    const box = screen.getBoundingClientRect();
    const column = Math.floor(((e.clientX - box.left) / box.width) * term.cols);
    const row = Math.floor(((e.clientY - box.top) / box.height) * term.rows);
    if (column < 0 || column >= term.cols || row < 0 || row >= term.rows) return undefined;
    return { y: term.buffer.active.viewportY + row, column };
  };

  return {
    async menu(event) {
      const at = cellAt(event);
      if (!at) return [];
      const { lines, row } = around(term.buffer.active, at.y);
      const index = indexAt(lines[row], at.y + 1, at.column);
      if (index < 0) return [];
      const texts = lines.map((l) => l.text);
      // On an address: open it, or copy it.
      const address = addressesIn(texts, row, (i) => reachesEdge(lines[i])).find((hit) =>
        hit.pieces.some((p) => p.line === row && index >= p.start && index < p.end),
      );
      if (address) {
        return [
          { label: "Abrir link", action: () => void openAddress(address.url, env) },
          { label: "Copiar link", action: () => void writeText(address.url).catch(() => navigator.clipboard?.writeText(address.url)) },
        ];
      }
      const here = where();
      const token = tokenAt(texts, row, index, here, [...foldersNear(term.buffer.active, at.y, here), ...(env.folders?.() ?? [])]);
      if (!token) return [];
      const [found] = await resolveTokens([token]);
      if (!found) return [];
      const { path, dir } = found;
      return [
        { label: "Abrir", action: () => void openFound(path, dir, env) },
        { label: `Mostrar no ${fileManager(env.mac)}`, action: () => void api.revealPath(path).catch((e) => env.say(`Não foi possível mostrar: ${String(e)}`)) },
        { label: "Copiar o caminho", action: () => void writeText(path).catch(() => navigator.clipboard?.writeText(path)) },
      ];
    },
    activateDrawn(event, url) {
      // A program can put any address behind its text: a plain click opens only the kinds a person means to open.
      activate(event, () => {
        if (ctrl(event) || isOpenable(url)) void openAddress(url, env);
      });
    },
    dispose() {
      clearTimeout(pending);
      host.removeEventListener("mousedown", onDown, true);
      provider.dispose();
    },
  };
}
