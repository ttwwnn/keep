// What the sheet of a conversation's files (arquivos.tsx) says of each file, and how its path goes into a tab.

import type { ArquivoDaConversa } from "./api";

/** A path as a POSIX shell takes it, typed into a tab: as it is when nothing in it means anything to the shell, else
 *  in single quotes (a quote in it closed, escaped and opened again). */
export function aspasDoShell(caminho: string): string {
  if (/^[\p{L}\p{N}@%+=:,./_-]+$/u.test(caminho)) return caminho;
  return `'${caminho.replace(/'/g, "'\\''")}'`;
}

/** The file's name as the computer has it: its name and, when it has one, its type. */
export const nomeInteiro = (a: ArquivoDaConversa) => (a.tipo ? `${a.nome}.${a.tipo}` : a.nome);

/** A size people read: bytes up to a thousand, then KB, MB, GB with one decimal under ten. */
export function tamanhoLegivel(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  const unidades = ["KB", "MB", "GB", "TB"];
  let v = bytes / 1000;
  let u = 0;
  while (v >= 1000 && u < unidades.length - 1) {
    v /= 1000;
    u++;
  }
  return `${v < 10 ? v.toFixed(1).replace(".", ",") : Math.round(v)} ${unidades[u]}`;
}

/** When it changed, as a list says it: the time today, the day and month this year, else the date. */
export function quandoMudou(ms: number, agora: Date): string {
  const d = new Date(ms);
  const doisDigitos = (n: number) => String(n).padStart(2, "0");
  if (d.toDateString() === agora.toDateString()) return `${doisDigitos(d.getHours())}:${doisDigitos(d.getMinutes())}`;
  if (d.getFullYear() === agora.getFullYear()) return `${doisDigitos(d.getDate())}/${doisDigitos(d.getMonth() + 1)}`;
  return `${doisDigitos(d.getDate())}/${doisDigitos(d.getMonth() + 1)}/${d.getFullYear()}`;
}
