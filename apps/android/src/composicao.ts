// The compose box over a tab (compor.tsx): what a file of the phone is called on the computer, where its path goes in
// the text being written, and what of the text is sent.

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

/** What the box sends: the text without the blank at its end (the Enter after it is the box's own). */
export function aEnviar(texto: string): string {
  return texto.replace(/\s+$/, "");
}
