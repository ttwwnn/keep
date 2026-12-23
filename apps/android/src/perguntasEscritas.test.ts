import { expect, it } from "vitest";
import { ehPergunta, partesDaMensagem, perguntasSemOpcoes, respostaDe } from "./perguntasEscritas";

const MENSAGEM = `A entrega saiu.

- **Antes:** era assim.
- **Agora:** é assim.

**Pendências com você**

1. **Cabo:** ligue o cabo na tomada.
2. **Cor do botão:** posso trocar? A imagem é \`/tmp/a.png\`.
   - **Sim (recomendado):** troco hoje,
     com cópia antes.
   - **Não:** fica como está.
3. **Onde ligar:** em qual tela?
   - **Só na primeira (recomendada):** é a mais usada.
   - **Em todas:** de uma vez.

Imagem: /tmp/a.png`;

it("as perguntas com opções da última mensagem viram botões, e o resto dela segue por inteiro, na ordem", () => {
  const partes = partesDaMensagem(MENSAGEM);
  expect(partes.map((p) => (ehPergunta(p) ? p.numero : p.texto))).toEqual([
    "A entrega saiu.\n\n- Antes: era assim.\n- Agora: é assim.\n\nPendências com você\n\n1. Cabo: ligue o cabo na tomada.", 2, 3, "Imagem: /tmp/a.png",
  ]);
  expect(partes[1]).toEqual({ numero: 2, titulo: "Cor do botão", texto: "posso trocar? A imagem é /tmp/a.png.", opcoes: [
    { nome: "Sim", recomendada: true, efeito: "troco hoje, com cópia antes." },
    { nome: "Não", recomendada: false, efeito: "fica como está." },
  ] });
});

it("a única pergunta, sem número, leva o parágrafo sobre as opções; a lista de um relatório não é pergunta", () => {
  const partes = partesDaMensagem("Pronto.\n\nPosso publicar agora?\n\n- **Publicar (recomendado):** vai ao ar.\n- **Esperar:** fica para amanhã.");
  expect(partes).toMatchObject([{ texto: "Pronto." }, { numero: null, titulo: "", texto: "Posso publicar agora?", opcoes: [{ nome: "Publicar" }, { nome: "Esperar" }] }]);
  expect(partesDaMensagem("1. **Um:** feito.\n   - **A:** x\n   - **B:** y").some(ehPergunta)).toBe(false);
  expect(respostaDe(partes, { 1: 0 }, "")).toBe("Publicar");
});

it("a resposta diz a pergunta de cada opção tocada, e leva o que se escreveu", () => {
  const partes = partesDaMensagem(MENSAGEM);
  expect(respostaDe(partes, { 1: 0, 2: 1 }, "")).toBe("Pergunta 2, Cor do botão: Sim\nPergunta 3, Onde ligar: Em todas");
  expect(respostaDe(partes, { 2: 0 }, "com calma")).toBe("Pergunta 3, Onde ligar: Só na primeira\ncom calma");
  expect(respostaDe(partes, {}, "só isto")).toBe("só isto");
});

it("do texto em volta, só a pergunta numerada sem opções fica com as outras", () => {
  expect(perguntasSemOpcoes("Feito:\n1. Cabo: ligado.\n2. Nome: como se chama\n   o arquivo?\n\nIsso basta?")).toEqual([
    "2. Nome: como se chama\n   o arquivo?",
  ]);
});
