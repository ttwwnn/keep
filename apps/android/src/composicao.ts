// The compose box over a tab (compor.tsx): what a file of the phone is called on the computer, where its path goes in
// the text being written, what of the text is sent, and what is kept for each tab.

import { guarda } from "./preferencias";

/** The name a file goes by on the computer: when it was sent, to the second, before what it was called (the core
 *  keeps only plain characters of it, nucleo/src/envio.rs). */
export function nomeNoComputador(nome: string, agora: Date): string {
  const d = (n: number) => String(n).padStart(2, "0");
  const dia = `${agora.getFullYear()}${d(agora.getMonth() + 1)}${d(agora.getDate())}`;
  return `${dia}-${d(agora.getHours())}${d(agora.getMinutes())}${d(agora.getSeconds())}-${nome}`;
}

/** The text with `caminho` where the cursor was (over what was chosen, if anything), a space apart from the words
 *  around it, and where the cursor goes: after it, ready for the next word. */
export function comCaminho(texto: string, inicio: number, fim: number, caminho: string): { texto: string; cursor: number } {
  const antes = texto.slice(0, inicio);
  const depois = texto.slice(fim);
  const inserido = `${antes === "" || /\s$/.test(antes) ? "" : " "}${caminho}${/^\s/.test(depois) ? "" : " "}`;
  return { texto: antes + inserido + depois, cursor: antes.length + inserido.length };
}

/** Whether Enviar would run the text line by line: the program in the tab takes no paste whole (it did not turn on
 *  bracketed paste, as sh and dash do not), so each line goes as an Enter of its own and runs at once. */
export function linhaALinha(texto: string, colagem: boolean): boolean {
  return !colagem && texto.includes("\n");
}

/** What the box sends: the text without the blank at its end (the Enter after it is the box's own). */
export function aEnviar(texto: string): string {
  return texto.replace(/\s+$/, "");
}

/** A file of the phone sent, or being sent, to the tab's computer. */
export interface Arquivo {
  id: number;
  nome: string;
  estado: "enviando" | "enviado" | "falhou";
  motivo?: string;
}

/** What the box over a tab holds: the text being written and the files sent with it. */
export interface Rascunho {
  texto: string;
  arquivos: Arquivo[];
}

const VAZIO: Rascunho = { texto: "", arquivos: [] };
/** Where the texts being written are kept on the phone, the last ones changed at the end: the app closed, or killed by
 *  Android, opens with them. */
const RASCUNHOS = "keep.rascunhos";
const QUANTOS = 50;
let lidos: Map<string, Rascunho> | null = null;
/** Read at the first use, not at import: the page puts the file's preferences in place before it draws. */
function guardados(): Map<string, Rascunho> {
  if (lidos) return lidos;
  lidos = new Map();
  try {
    const salvos: unknown = JSON.parse(globalThis.localStorage?.getItem(RASCUNHOS) ?? "[]");
    for (const [chave, texto] of Array.isArray(salvos) ? salvos : []) {
      if (typeof chave === "string" && typeof texto === "string") lidos.set(chave, { texto, arquivos: [] });
    }
  } catch {}
  return lidos;
}
const ouvintes = new Map<string, Set<() => void>>();
const ouvintesDeTodos = new Set<() => void>();

/** What is kept for the tab `chave`: the box closes and opens again over it, and a file being sent finishes going with
 *  the box open or not; the text, also with the app closed. */
export function rascunho(chave: string): Rascunho {
  return guardados().get(chave) ?? VAZIO;
}

export function muda(chave: string, f: (r: Rascunho) => Rascunho): void {
  const antes = rascunho(chave).texto;
  const novo = f(rascunho(chave));
  const todos = guardados();
  todos.delete(chave);
  if (novo.texto !== "" || novo.arquivos.length > 0) todos.set(chave, novo);
  if (novo.texto !== antes) {
    const textos = [...todos].filter(([, r]) => r.texto !== "").map(([c, r]) => [c, r.texto]);
    if (globalThis.localStorage) guarda(RASCUNHOS, textos.length > 0 ? JSON.stringify(textos.slice(-QUANTOS)) : null);
  }
  for (const o of [...(ouvintes.get(chave) ?? []), ...ouvintesDeTodos]) o();
}

/** Every tab's files, each with the tab it is for. */
export function todosOsArquivos(): { chave: string; arquivo: Arquivo }[] {
  return [...guardados()].flatMap(([chave, r]) => r.arquivos.map((arquivo) => ({ chave, arquivo })));
}

/** `o` called on every change to any tab's; what it returns stops that. */
export function ouveTodos(o: () => void): () => void {
  ouvintesDeTodos.add(o);
  return () => void ouvintesDeTodos.delete(o);
}

/** `o` called on every change to the tab's; what it returns stops that. */
export function ouve(chave: string, o: () => void): () => void {
  const deles = ouvintes.get(chave) ?? new Set<() => void>();
  ouvintes.set(chave, deles);
  deles.add(o);
  return () => {
    deles.delete(o);
    if (deles.size === 0) ouvintes.delete(chave);
  };
}
