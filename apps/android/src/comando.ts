// The commands a tab left for the person to run, as the Claude Code writes them for its own box: a line «! comando»,
// alone, bare, in a code block or in backticks. In the sheet that answers (folhaDaResposta.tsx) each one is a button
// that runs it in a tab of its own, where the person types what it asks (a password) and nothing goes by the AI:
// copied from the phone, the line broken by the screen came pasted with a piece twice (pedido de 18/12/2026).

const LINHA = /^\s*(?:[-*]\s+)?(`?)!\s+(.+?)\1\s*$/;

/** The message's commands, in order and each once; a line ending in «\» goes on in the next. */
export function comandosParaRodar(mensagem: string): string[] {
  const achados: string[] = [];
  const linhas = mensagem.split("\n");
  for (let i = 0; i < linhas.length; i++) {
    const m = LINHA.exec(linhas[i]);
    if (!m) continue;
    let comando = m[2].trim();
    while (comando.endsWith("\\") && i + 1 < linhas.length) comando = `${comando.slice(0, -1).trimEnd()} ${linhas[++i].trim()}`;
    if (!achados.includes(comando)) achados.push(comando);
  }
  return achados;
}

/** What the waiting tab is told when the command goes to tab `aba` of `workspace`. */
export const avisoDoComando = (workspace: string, aba: number) =>
  `Rodei o comando numa aba à parte, a ${aba} deste workspace, e digito lá o que ele pedir. Acompanhe com ` +
  `«keep ver "${workspace}" ${aba}» até ele terminar, confira o resultado e feche essa aba.`;
