// What the sheet of a conversation's files (arquivos.tsx) says of each file, and how its path goes into a tab.

import type { ArquivoDaConversa, ArquivosDaConversa } from "./api";

/** A path as a POSIX shell takes it, typed into a tab: as it is when nothing in it means anything to the shell, else
 *  in single quotes (a quote in it closed, escaped and opened again). */
export function aspasDoShell(caminho: string): string {
  if (/^[\p{L}\p{N}@%+=:,./_-]+$/u.test(caminho)) return caminho;
  return `'${caminho.replace(/'/g, "'\\''")}'`;
}

/** The file's name as the computer has it: its name and, when it has one, its type. */
export const nomeInteiro = (a: ArquivoDaConversa) => (a.tipo ? `${a.nome}.${a.tipo}` : a.nome);

/** A file or folder of the computer known by its path alone (one tapped in a tab), as the sheet of the conversation's
 *  files shows one: its name and type from the path, as the computer's reader splits them. */
export function arquivoDoCaminho(caminho: string, pasta: boolean): ArquivoDaConversa {
  const nome = caminho.split(/[\\/]/).filter(Boolean).pop() ?? caminho;
  const ponto = pasta ? -1 : nome.lastIndexOf(".");
  return {
    caminho,
    nome: ponto > 0 ? nome.slice(0, ponto) : nome,
    tipo: ponto > 0 ? nome.slice(ponto + 1).toLowerCase() : "",
    modificadoMs: 0,
    tamanho: 0,
    pasta,
  };
}

/** The N of the `[Image #N]` that the character at `indice` of a line falls on, or null. Claude Code shows a picture
 *  sent to it so, with no file behind it. */
export function numeroDaImagem(texto: string, indice: number): number | null {
  for (const m of texto.matchAll(/\[Image #(\d+)\]/g)) {
    if (indice >= m.index && indice < m.index + m[0].length) return Number(m[1]);
  }
  return null;
}

/** The number of the picture Claude Code shows at the character `indice` of a row of the screen, or null. `linha(k)` is
 *  the text `k` rows below that one (above it when negative), null past the screen. Besides a whole `[Image #N]`:
 *  - one broken in two rows at its space, as a phone's width breaks it;
 *  - one shown without a number (`[Image]`, `[Image sent to Claude]`): the nearest `[Image #N]` of the six rows above, as
 *    on the Mac (LinkOpener.unnumberedImage);
 *  - the frame under its label (2.1.354), where a terminal that draws pictures has the picture, and this one a blank. */
export function imagemNaTela(linha: (k: number) => string | null, indice: number): number | null {
  if (indice < 0) return null;
  const texto = (k: number) => linha(k) ?? "";
  const aqui = texto(0);
  const inteira = numeroDaImagem(aqui, indice);
  if (inteira !== null) return inteira;
  const comeco = /\[Image\s*$/;
  const fim = /^\s*#(\d+)\]/;
  const aberta = aqui.match(comeco);
  if (aberta && indice >= aberta.index!) {
    const resto = texto(1).match(fim);
    if (resto) return Number(resto[1]);
  }
  const resto = aqui.match(fim);
  if (resto && indice < resto[0].length && comeco.test(texto(-1))) return Number(resto[1]);
  for (const m of aqui.matchAll(/\[Image(?: [^\]#][^\]]*)?\]/g)) {
    if (indice < m.index || indice >= m.index + m[0].length) continue;
    for (let k = -1; k >= -6; k--) {
      const ultima = [...texto(k).matchAll(/\[Image #(\d+)\]/g)].pop();
      if (ultima) return Number(ultima[1]);
    }
    return null;
  }
  let k = 0;
  while (/^\s*[│╰]/.test(texto(k))) k--;
  const rotulo = /^\s*╭/.test(texto(k)) ? texto(k - 1).match(/^\s*(?:⎿\s*)?\[Image #(\d+)\]\s*$/) : null;
  return rotulo && Number(rotulo[1]);
}

/** The picture a conversation shows as `[Image #N]`, written out by the computer's reader in the conversation's folder
 *  as "Imagem N", or "Imagem N (2)" and on when Claude Code numbered again from 1 (a conversation resumed): the newest,
 *  as the sent come newest first. Null without one. */
export function imagemDaConversa(lidos: ArquivosDaConversa, n: number): ArquivoDaConversa | null {
  const sessao = lidos.conversa?.sessao;
  return (
    lidos.enviados.find(
      (a) => a.caminho.split(/[\\/]/).at(-2) === sessao && (a.nome === `Imagem ${n}` || a.nome.startsWith(`Imagem ${n} (`)),
    ) ?? null
  );
}

/** The types the sheet shows as a picture, as the phone's page draws them. */
const IMAGENS: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", bmp: "image/bmp" };
export const tipoDaImagem = (a: ArquivoDaConversa): string | null => (a.pasta ? null : (IMAGENS[a.tipo] ?? null));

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
