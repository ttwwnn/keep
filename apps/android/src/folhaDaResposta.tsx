// A question of the Claude or the Codex answered from the list, or from its notification, without opening the tab
// (docs/android.md, "Responder sem abrir a aba"): the tab's screen as the palette's picture shows it
// (previaDaAba.tsx), and the question's options as buttons, read on that very picture, so that what is approved is
// what is seen; chosen as the buttons over the keys bar choose them (pergunta.ts, escolhe): one arrow at a time, each
// only once the screen shows the pointer moved, and Enter only with the pointer on the option. Nothing attaches to
// the tab, which would make it this phone's size: the screen is the daemon's picture of it, and the keys go by
// `keep enviar` there, which enters the tab at its own size.
//
// A tab that only declared that it waits (`keep estado --nivel bloqueado`, the general tab's questions written in a
// message) has no question on its screen: the sheet shows the questions of the Claude's last message, with their
// options as buttons and nothing of the text around them (perguntasEscritas.ts; pedido de 23/12/2026); without one, what
// it said it waits for and the message, whole. With one question, the tap answers;
// with more, Enviar sends what was chosen. The text box of a tab with an AI (compor.tsx) takes any other answer. A
// command left in it for the person (comando.ts) is a button: it runs in a tab of its own, which opens, and the
// waiting tab is told where to follow it.

import { useEffect, useRef, useState } from "preact/hooks";
import * as api from "./api";
import { avisoDoComando, comandosParaRodar } from "./comando";
import { CaixaFixa, type Recusa } from "./compor";
import { comNumero } from "./estado";
import { type Declarada, type Pergunta, Vista, declaradaLida, escolhe, faltaAltura, perguntaNaTela } from "./pergunta";
import { ehPergunta, partesDaMensagem, perguntasSemOpcoes, respostaDe } from "./perguntasEscritas";
import { useRetrato } from "./previaDaAba";

/** How often the screen is read again while the sheet is up: answered on the computer, the question goes from the
 *  sheet too, and another one comes. */
const RELEITURA_MS = 2000;
/** The picture's text: larger than the palette's, it is what is approved. */
const FONTE = 11;

/** The keys `keep enviar` takes for those `escolhe` sends: its arrows by name, and the Enter. */
const tecla = (t: string) => (t === "\r" ? "enter" : t);
const seta = (s: "A" | "B") => (s === "B" ? "baixo" : "cima");

export function FolhaDaResposta({ computador, workspace, aba, nome, geral, abre, abreAba, fecha }: {
  computador: string;
  workspace: string;
  aba: number;
  /** The tab's name, as the list shows it. */
  nome: string;
  /** The workspace's general tab: its name goes without the number. */
  geral: boolean;
  /** Opens the tab itself, for what the sheet cannot answer. */
  abre: () => void;
  /** Opens another tab of the workspace: where a command runs. */
  abreAba: (aba: number) => void;
  fecha: () => void;
}) {
  const { quadro, tela, desenha } = useRetrato(FONTE);
  // Undefined while the first reading comes; null when the screen has no question with options.
  const [pergunta, setPergunta] = useState<Pergunta | null | undefined>(undefined);
  const [declarada, setDeclarada] = useState<Declarada | null>(null);
  // The screen's text, for who reads it with TalkBack: the picture is only a picture.
  const [texto, setTexto] = useState("");
  const [erroDeLeitura, setErroDeLeitura] = useState<string | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [respondendo, setRespondendo] = useState(false);
  // The options tapped in the message's questions, and of which message: another one starts with none.
  const [escolhas, setEscolhas] = useState<{ de: string | null; quais: Record<number, number> }>({ de: null, quais: {} });
  const ocupada = useRef(false);
  const vista = useRef(new Vista());

  /** The question on the screen now, read on the picture drawn of it. */
  const le = async (): Promise<Pergunta | null> => {
    const previa = await api.previa(computador, workspace, aba);
    const linhas = await desenha(previa);
    if (linhas === null) throw new Error("a folha fechou");
    setTexto(linhas.map((l) => l.trimEnd()).filter(Boolean).join("\n"));
    return perguntaNaTela(linhas, [], previa.colunas);
  };
  /** Shows the question read: true when it is another one than the buttons showed. */
  const mostra = (p: Pergunta | null) => {
    const outra = vista.current.muda(p, performance.now());
    setPergunta(p);
    setErroDeLeitura(null);
    return outra;
  };

  useEffect(() => {
    let vivo = true;
    const releia = () => {
      if (ocupada.current) return;
      le().then(
        async (p) => {
          // Asked only without a question on the screen. A `keep` there of before it has no answer: the picture alone.
          const lida = p === null ? await api.espera(computador, workspace, aba).catch(() => null) : null;
          if (!vivo || ocupada.current) return;
          setDeclarada((antes) => declaradaLida(antes, lida));
          mostra(p);
        },
        (e) => vivo && setErroDeLeitura(String(e)),
      );
    };
    releia();
    const t = window.setInterval(releia, RELEITURA_MS);
    return () => {
      vivo = false;
      clearInterval(t);
    };
  }, [computador, workspace, aba]);

  const responde = async (n: number) => {
    const quando = performance.now();
    if (ocupada.current) return;
    ocupada.current = true;
    setRespondendo(true);
    setAviso(null);
    let foi = false;
    let calado = false;
    try {
      // Read again first: the buttons are up to a reading old, and the screen may show another question by now,
      // which a tap meant for the one before does not answer.
      const p = await le();
      if (p !== null && !mostra(p)) {
        // Drawn a moment ago (the second tap of a double tap, meant for what was there before), or answered: no.
        if (!vista.current.responde(p, n, quando)) calado = true;
        else {
          foi = await escolhe(p, n, le, (t) => api.teclas(computador, workspace, aba, [tecla(t)]).then(() => true, () => false), seta);
          if (foi) vista.current.respondeu();
        }
      } else if (p === null) mostra(p);
    } catch {
      foi = false;
    }
    if (foi) return fecha();
    ocupada.current = false;
    setRespondendo(false);
    if (calado) return;
    setAviso("A pergunta mudou na tela, ou a tecla não chegou: confira e responda de novo.");
    le().then(mostra, () => {});
  };

  const envia = async (texto: string): Promise<Recusa | null> => {
    if (!declarada || declarada.recusa) return { motivo: declarada?.recusa ?? "Esta aba não espera resposta." };
    ocupada.current = true;
    try {
      await api.respondeEspera(computador, workspace, aba, declarada.desde, texto);
    } catch (e) {
      ocupada.current = false;
      return { motivo: `Não enviei: ${e instanceof Error ? e.message : String(e)}. A mensagem continua aqui.` };
    }
    fecha();
    return null;
  };
  /** `comando` run in a new tab of the workspace, opened for what it asks; the waiting tab told where it runs. */
  const roda = async (comando: string) => {
    if (ocupada.current) return;
    ocupada.current = true;
    setRespondendo(true);
    setAviso(null);
    try {
      const nova = await api.novaAba(computador, workspace, undefined, "Comando");
      await api.digita(computador, workspace, nova.aba, comando);
      // Answered already, the tab is not told: the command runs all the same.
      if (declarada && !declarada.recusa) {
        await api.respondeEspera(computador, workspace, aba, declarada.desde, avisoDoComando(workspace, nova.aba)).catch(() => {});
      }
      abreAba(nova.aba);
    } catch (e) {
      ocupada.current = false;
      setRespondendo(false);
      setAviso(`Não rodei o comando: ${e instanceof Error ? e.message : String(e)}.`);
    }
  };
  // A question on the screen comes first: it is what the tab takes now.
  const espera = pergunta === null ? declarada : null;
  const partes = partesDaMensagem(espera?.mensagem ?? "");
  const comandos = comandosParaRodar(espera?.mensagem ?? "");
  const quais = escolhas.de === espera?.mensagem ? escolhas.quais : {};
  const quantas = partes.filter(ehPergunta).length;
  const umaSo = quantas === 1 && !partes.some((p) => !ehPergunta(p) && perguntasSemOpcoes(p.texto).length > 0);
  const escolheEscrita = (parte: number, opcao: number) => {
    if (!umaSo) {
      const { [parte]: antes, ...outras } = quais;
      return setEscolhas({ de: espera!.mensagem, quais: antes === opcao ? outras : { ...outras, [parte]: opcao } });
    }
    if (ocupada.current) return;
    setRespondendo(true);
    setAviso(null);
    void envia(respostaDe(partes, { [parte]: opcao }, "")).then((r) => {
      setRespondendo(false);
      if (r) setAviso(r.motivo);
    });
  };

  return (
    <>
      <div class="folha-fundo" aria-hidden="true" onClick={respondendo ? undefined : fecha} />
      <section class="folha resposta" role="dialog" aria-modal="true" aria-labelledby="folha-titulo">
        <h2 id="folha-titulo">{comNumero(aba, nome, geral)}</h2>
        <div class={pergunta === undefined || espera?.mensagem ? "paleta-previa fora" : "paleta-previa"} ref={quadro} role="img"
          aria-label={texto || "A tela da aba"}>
          <div class="paleta-tela" ref={tela} />
        </div>
        {pergunta === undefined && !erroDeLeitura && <p class="detalhe" role="status">Lendo a tela da aba…</p>}
        {espera && (
          <>
            {quantas === 0 && <p class="titulo-da-pergunta">{espera.texto}</p>}
            {/* With no name of its own: a name there is read by TalkBack in place of the message. */}
            {espera.mensagem && (
              <div class="mensagem-da-espera">
                {partes.map((p, i) => (ehPergunta(p) ? (
                  <div key={i} class="pergunta-da-folha" role="group" aria-label={p.titulo || p.texto}>
                    {p.titulo && <p class="titulo-da-pergunta">{p.numero === null ? "" : `${p.numero}. `}{p.titulo}</p>}
                    {p.texto && <p>{p.titulo || p.numero === null ? "" : `${p.numero}. `}{p.texto}</p>}
                    {p.opcoes.map((o, n) => (
                      <button key={n} type="button" class={quais[i] === n ? "opcao atual" : "opcao"} aria-pressed={umaSo ? undefined : quais[i] === n}
                        disabled={respondendo || !!espera.recusa} onClick={() => escolheEscrita(i, n)}>
                        {o.nome}{o.recomendada && " (recomendado)"}
                        {o.efeito && <span class="detalhe">{o.efeito}</span>}
                      </button>
                    ))}
                  </div>
                ) : (quantas === 0 ? [p.texto] : perguntasSemOpcoes(p.texto)).map((t, n) => <p key={`${i}.${n}`}>{t}</p>)))}
              </div>
            )}
            {comandos.map((c) => (
              <div key={c} class="comando-da-espera" role="group" aria-label="Comando para você rodar">
                <code>{c}</code>
                <button type="button" class="principal" disabled={respondendo} onClick={() => void roda(c)}>
                  Rodar no terminal
                  <span class="detalhe">Abre numa aba à parte; o que ele pedir, como a senha, você digita lá.</span>
                </button>
              </div>
            ))}
            {espera.recusa && <p class="detalhe" role="status">{espera.recusa}</p>}
            {(espera.mensagem || !espera.recusa) && (
              // A draft of its own: the tab's may be what is in the AI's box (composicao.ts, `espelha`).
              <CaixaFixa chave={`${computador}\n${workspace}\n${aba}\nresposta`} computador={computador} enter={() => {}}
                envia={(texto) => envia(respostaDe(partes, quais, texto))} pronta={Object.keys(quais).length > 0}
                direto={() => false} comModificador={() => false} />
            )}
          </>
        )}
        {pergunta === null && !espera && !respondendo && (
          <p class="detalhe" role="status">
            {faltaAltura(texto.split("\n"))
              ? "A tela desta aba está baixa demais para as opções. Toque em Abrir a aba para vê-las."
              : "Nenhuma pergunta com opções na tela desta aba agora."}
          </p>
        )}
        {pergunta && (
          <div class="pergunta-da-folha" role="group" aria-label={pergunta.titulo || "Pergunta da aba"}>
            {pergunta.titulo && <p class="titulo-da-pergunta">{pergunta.titulo}</p>}
            {pergunta.opcoes.map((o, n) => (
              <button key={n} type="button" class={n === pergunta.ponteiro ? "opcao atual" : "opcao"} disabled={respondendo}
                onClick={() => void responde(n)}>
                {o.texto}
              </button>
            ))}
          </div>
        )}
        {respondendo && <p class="detalhe" role="status">Respondendo…</p>}
        {(aviso ?? erroDeLeitura) && <p class="erro" role="alert">{aviso ?? erroDeLeitura}</p>}
        <ul class="acoes-da-folha">
          <li>
            <button disabled={respondendo} onClick={abre}>Abrir a aba</button>
          </li>
        </ul>
      </section>
    </>
  );
}
