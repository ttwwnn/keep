// The paths a tab prints, tappable (docs/android.md, "Caminhos tocáveis"): the words around a tap spelled every way
// they may have been meant (@keep/ui/paths, the reader of the computer's apps), and the computer asked which of them
// is there (`keep caminhos`). Only what is there is a link: the words around it are not, for nothing.

import type { IBuffer } from "@xterm/xterm";
import { around, indexAt, reachesEdge } from "@keep/ui/lines";
import { flatten, foldersNear, tokenAt, type Flavor, type Where } from "@keep/ui/paths";
import { addressesIn } from "@keep/ui/urls";
import * as api from "./api";

/** The home of each computer, asked once a run of the app; asked again after a failure. */
const casas = new Map<string, Promise<string>>();
function casaDe(id: string): Promise<string> {
  let casa = casas.get(id);
  if (!casa) {
    casa = api.caminhos(id, []).then((r) => r.casa);
    casas.set(id, casa);
    casa.catch(() => casas.delete(id));
  }
  return casa;
}

/** Windows' paths for a home on a drive or a share; POSIX's otherwise. */
export const sabor = (casa: string): Flavor => (/^(?:[A-Za-z]:[\\/]|\\\\)/.test(casa) ? "windows" : "posix");

/**
 * The file or folder of the computer `id` under a tap at `coluna` of buffer line `y` (both from 0), in a tab whose
 * shell is in `pasta` there (empty when unknown): null when the tap is on none that is there, or on a web address
 * (the terminal's own links open those).
 */
export async function caminhoTocado(
  id: string,
  buffer: IBuffer,
  cols: number,
  y: number,
  coluna: number,
  pasta: string,
): Promise<{ caminho: string; pasta: boolean } | null> {
  const { lines, row } = around(buffer, y);
  const index = indexAt(lines[row], y + 1, coluna);
  if (index < 0) return null;
  const textos = lines.map((l) => l.text);
  const emEndereco = addressesIn(textos, row, (i) => reachesEdge(lines[i], cols)).some((hit) =>
    hit.pieces.some((p) => p.line === row && index >= p.start && index < p.end),
  );
  if (emEndereco) return null;
  // A word that is no path, on either kind of computer, asks the computer nothing: most taps on a terminal only bring
  // the keyboard up, and each question is a command run there.
  const pareceCaminho = (flavor: Flavor) => {
    const qualquer: Where = { flavor, cwd: pasta || "/", home: "/" };
    return tokenAt(textos, row, index, qualquer, foldersNear(buffer, y, qualquer)) !== undefined;
  };
  if (!pareceCaminho("posix") && !pareceCaminho("windows")) return null;
  const casa = await casaDe(id);
  const onde: Where = { flavor: sabor(casa), cwd: pasta, home: casa };
  const palavra = tokenAt(textos, row, index, onde, foldersNear(buffer, y, onde));
  if (!palavra) return null;
  const grafias = flatten(palavra).map((f) => f.path);
  if (grafias.length === 0) return null;
  const { achados } = await api.caminhos(id, grafias);
  return achados.find((a) => a !== null) ?? null;
}
