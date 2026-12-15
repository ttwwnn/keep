// A question of the Claude or the Codex answered from the list, or from its notification, without opening the tab
// (docs/android.md, "Responder sem abrir a aba"): the tab's screen as the palette's picture shows it
// (previaDaAba.tsx), and the question's options as buttons, read on that very picture, so that what is approved is
// what is seen; chosen as the buttons over the keys bar choose them (pergunta.ts, escolhe): one arrow at a time, each
// only once the screen shows the pointer moved, and Enter only with the pointer on the option. Nothing attaches to
// the tab, which would make it this phone's size: the screen is the daemon's picture of it, and the keys go by
// `keep enviar` there, which enters the tab at its own size.
//
// A tab that only declared that it waits (`keep estado --nivel bloqueado`, the general tab's questions written in a
// message) has no question on its screen: the sheet shows what it said it waits for and the Claude's last message,
// whole, and takes the answer in the text box of a tab with an AI (compor.tsx), with the same draft as the tab's.

import { useEffect, useRef, useState } from "preact/hooks";
import * as api from "./api";
import { CaixaFixa, type Recusa } from "./compor";
import { comNumero } from "./estado";
import { type Declarada, type Pergunta, Vista, declaradaLida, escolhe, perguntaNaTela } from "./pergunta";
import { useRetrato } from "./previaDaAba";

/** How often the screen is read again while the sheet is up: answered on the computer, the question goes from the
 *  sheet too, and another one comes. */
const RELEITURA_MS = 2000;
/** The picture's text: larger than the palette's, it is what is approved. */
const FONTE = 11;

/** The keys `keep enviar` takes for those `escolhe` sends: its arrows by name, and the Enter. */
const tecla = (t: string) => (t === "\r" ? "enter" : t);
const seta = (s: "A" | "B") => (s === "B" ? "baixo" : "cima");

export function FolhaDaResposta({ computador, workspace, aba, nome, geral, abre, fecha }: {
  computador: string;
  workspace: string;
  aba: number;
  /** The tab's name, as the list shows it. */
  nome: string;
  /** The workspace's general tab: its name goes without the number. */
  geral: boolean;
  /** Opens the tab itself, for what the sheet cannot answer. */
  abre: () => void;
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
  // A question on the screen comes first: it is what the tab takes now.
  const espera = pergunta === null ? declarada : null;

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
            <p class="titulo-da-pergunta">{espera.texto}</p>
            {/* With no name of its own: a name there is read by TalkBack in place of the message. */}
            {espera.mensagem && <div class="mensagem-da-espera">{espera.mensagem}</div>}
            {espera.recusa && <p class="detalhe" role="status">{espera.recusa}</p>}
            {(espera.mensagem || !espera.recusa) && (
              <CaixaFixa chave={`${computador}\n${workspace}\n${aba}`} computador={computador} envia={envia} enter={() => {}}
                direto={() => false} comModificador={() => false} />
            )}
          </>
        )}
        {pergunta === null && !espera && !respondendo && (
          <p class="detalhe" role="status">Nenhuma pergunta com opções na tela desta aba agora.</p>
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
