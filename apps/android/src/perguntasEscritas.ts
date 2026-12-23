// The questions a tab wrote in its last message when it declared that it waits (`keep estado --nivel bloqueado`): the
// workspace's general tab asks this way, for a question of the Claude's own on its screen would keep it from the other
// tabs until the person answers (keep_ia::geral tells it how to write them). Read here, each option is a button in the
// sheet that answers (folhaDaResposta.tsx), so nothing has to be written (pedido de 16/12/2026).

export interface OpcaoEscrita {
  nome: string;
  recomendada: boolean;
  /** What choosing it does. */
  efeito: string;
}
export interface PerguntaEscrita {
  /** Its number in the message; null for the only one, written without it. */
  numero: number | null;
  titulo: string;
  texto: string;
  opcoes: OpcaoEscrita[];
}
/** The message, whole and in order: what is only to be read, and the questions with options. */
export type Parte = { texto: string } | PerguntaEscrita;
export const ehPergunta = (p: Parte): p is PerguntaEscrita => "opcoes" in p;
/** The numbered questions without options in a text, which only writing answers. */
export const perguntasSemOpcoes = (texto: string): string[] =>
  (texto.match(/^\d{1,2}[.)]\s.*(?:\n[ \t]+\S.*)*/gm) ?? []).filter((q) => /\?(\s|$)/.test(q));

const RECOMENDADA = /\s*\(recomendad[ao]\)/i;
const semMarcas = (t: string) => t.replace(/\*\*|`/g, "").trim();
/** "**Name:** the rest" (or "Name: the rest") in its two. */
function emDois(t: string): [string, string] {
  const m = /^\*\*(.+?)\*\*:?\s*([\s\S]*)$/.exec(t) ?? /^([^:\n]{1,60}):\s+([\s\S]*)$/.exec(t);
  return m ? [semMarcas(m[1]).replace(/:$/, ""), semMarcas(m[2])] : [semMarcas(t), ""];
}

/** The message's parts. A list is a question's options when one of them says it is the recommended one: the lists of a
 *  report are text. */
export function partesDaMensagem(mensagem: string): Parte[] {
  const partes: Parte[] = [];
  let solto: string[] = [];
  let item: { numero: number | null; cru: string[]; texto: string[]; opcoes: string[] } | null = null;
  const largaOSolto = () => {
    const texto = semMarcas(solto.join("\n"));
    if (texto) partes.push({ texto });
    solto = [];
  };
  const fechaOItem = () => {
    if (!item) return;
    const { numero, cru, texto, opcoes } = item;
    item = null;
    if (opcoes.length < 2 || !opcoes.some((o) => RECOMENDADA.test(o))) return void solto.push(...cru);
    // Without a number, what it asks is the paragraph just over its options.
    if (numero === null) {
      while (solto.at(-1)?.trim() === "") solto.pop();
      while (solto.length > 0 && solto.at(-1)!.trim() !== "") texto.unshift(solto.pop()!);
    }
    largaOSolto();
    const tudo = texto.join("\n").trim();
    const [titulo, resto] = tudo.startsWith("**") ? emDois(tudo) : ["", semMarcas(tudo)];
    partes.push({
      numero, titulo, texto: resto,
      opcoes: opcoes.map((o) => {
        const [nome, efeito] = emDois(o);
        return { nome: nome.replace(RECOMENDADA, ""), recomendada: RECOMENDADA.test(o), efeito: efeito.replace(RECOMENDADA, "") };
      }),
    });
  };
  for (const linha of mensagem.split("\n")) {
    const numerada = /^(\d{1,2})[.)]\s+(.*)$/.exec(linha);
    const marcada = /^(\s*)[-*•]\s+(.*)$/.exec(linha);
    if (numerada) {
      fechaOItem();
      item = { numero: Number(numerada[1]), cru: [linha], texto: [numerada[2]], opcoes: [] };
    } else if (marcada) {
      // Back at the margin after a numbered one: another list.
      if (item && item.numero !== null && marcada[1] === "" && item.cru.at(-1)!.trim() === "") fechaOItem();
      item ??= { numero: null, cru: [], texto: [], opcoes: [] };
      item.cru.push(linha);
      item.opcoes.push(marcada[2]);
    } else if (item && (linha.trim() === "" || /^\s/.test(linha))) {
      item.cru.push(linha);
      if (linha.trim() === "") continue;
      if (item.opcoes.length > 0) item.opcoes[item.opcoes.length - 1] += ` ${linha.trim()}`;
      else item.texto.push(linha.trim());
    } else {
      fechaOItem();
      solto.push(linha);
    }
  }
  fechaOItem();
  largaOSolto();
  return partes;
}

/** What goes to the tab: each chosen option after its question's number and title, and what was written. `escolhas`: the
 *  option chosen in each part that is a question. Never a number first: "❯ 1. …" is how the Claude draws an option. */
export function respostaDe(partes: Parte[], escolhas: Record<number, number>, escrito: string): string {
  const linhas = partes.flatMap((p, i) => {
    const o = ehPergunta(p) ? p.opcoes[escolhas[i]] : undefined;
    if (!o || !ehPergunta(p)) return [];
    const qual = [p.numero === null ? "" : `Pergunta ${p.numero}`, p.titulo].filter(Boolean).join(", ");
    return qual ? `${qual}: ${o.nome}` : o.nome;
  });
  return [...linhas, ...(escrito ? [escrito] : [])].join("\n");
}
