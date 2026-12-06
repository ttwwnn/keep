// The compose box over a tab (docs/android.md, "Caixa de composição"): a prompt written with all of Android's keyboard
// (suggestions, voice, emoji, which the terminal turns off), and files of the phone sent to the computer as `keep cp`
// sends them, each one's path put in the text. Enviar pastes the text into the tab and presses Enter.

import { useEffect, useRef, useState } from "preact/hooks";
import { enviaArquivo, escolheArquivo } from "./api";
import { type Arquivo, aEnviar, comCaminho, linhaALinha, muda, nomeNoComputador, ouve, rascunho } from "./composicao";

/** The box's text field over each tab, while the box is open there: where the path of a file that arrives goes. */
const campos = new Map<string, HTMLTextAreaElement>();
let proximo = 1;

/** A file chosen with Android's picker, sent to the computer of the tab `chave`. Its path goes in the text that tab
 *  keeps when it arrives (the box may have been written in, closed or opened again meanwhile): where the cursor is,
 *  with the box open; at the end, with it closed. */
export async function anexa(chave: string, computador: string): Promise<void> {
  const id = proximo++;
  const marca = (mudanca: Partial<Arquivo>) =>
    muda(chave, (r) => ({ ...r, arquivos: r.arquivos.map((a) => (a.id === id ? { ...a, ...mudanca } : a)) }));
  const escolhido = await escolheArquivo().catch((e) => {
    // Going back from the picker is no failure.
    if (!String(e).includes("cancelado")) {
      muda(chave, (r) => ({ ...r, arquivos: [...r.arquivos, { id, nome: "", estado: "falhou", motivo: String(e) }] }));
    }
    return null;
  });
  if (!escolhido) return;
  muda(chave, (r) => ({ ...r, arquivos: [...r.arquivos, { id, nome: escolhido.nome, estado: "enviando" }] }));
  let caminho: string;
  try {
    caminho = await enviaArquivo(computador, escolhido.caminho, nomeNoComputador(escolhido.nome, new Date()));
  } catch (e) {
    marca({ estado: "falhou", motivo: String(e) });
    return;
  }
  const campo = campos.get(chave);
  const texto = rascunho(chave).texto;
  const r = campo
    ? comCaminho(texto, campo.selectionStart, campo.selectionEnd, caminho)
    : comCaminho(texto, texto.length, texto.length, caminho);
  muda(chave, (x) => ({
    texto: r.texto,
    arquivos: x.arquivos.map((a) => (a.id === id ? { ...a, estado: "enviado" } : a)),
  }));
  if (campo) {
    requestAnimationFrame(() => {
      campo.focus();
      campo.setSelectionRange(r.cursor, r.cursor);
    });
  }
}

interface Props {
  /** The tab the box is over: what is written in it is kept under this. */
  chave: string;
  computador: string;
  nomeDoComputador: string;
  /** Whether the program in the tab takes a paste whole (bracketed paste). */
  colagem: () => boolean;
  envia: (texto: string) => void;
}

export function CaixaDeComposicao({ chave, computador, nomeDoComputador, colagem, envia }: Props) {
  const [, redesenha] = useState(0);
  // Enviar was tapped once over a text that would run line by line: the second tap sends it.
  const [confirmando, setConfirmando] = useState(false);
  useEffect(() => ouve(chave, () => redesenha((n) => n + 1)), [chave]);
  const { texto, arquivos } = rascunho(chave);
  const campo = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    const t = campo.current;
    if (!t) return;
    campos.set(chave, t);
    t.focus();
    t.setSelectionRange(t.value.length, t.value.length);
    return () => {
      if (campos.get(chave) === t) campos.delete(chave);
    };
  }, [chave]);

  const enviando = arquivos.some((a) => a.estado === "enviando");
  const pronto = aEnviar(texto);

  return (
    <div class="compor">
      <textarea
        ref={campo}
        value={texto}
        onInput={(e) => {
          const novo = e.currentTarget.value;
          muda(chave, (r) => ({ ...r, texto: novo }));
          setConfirmando(false);
        }}
        placeholder={`O que mandar para a aba em ${nomeDoComputador}`}
        aria-label="Texto para a aba"
      />
      {confirmando && (
        <p class="linhas" role="alert">
          O programa da aba não recebe colagem: cada linha vai como um Enter e roda na hora. Junte as linhas, ou envie
          assim mesmo.
        </p>
      )}
      {arquivos.length > 0 && (
        <ul class="arquivos" aria-live="polite">
          {arquivos.map((a) => (
            <li key={a.id} class={a.estado}>
              <span class="nome">{a.nome || "Arquivo"}</span>
              <span class="detalhe">
                {a.estado === "enviando"
                  ? `enviando para ${nomeDoComputador}…`
                  : a.estado === "enviado"
                    ? `em ${nomeDoComputador}; o caminho está no texto`
                    : `não foi: ${a.motivo}`}
              </span>
              {a.estado === "falhou" && (
                <button
                  class="tira"
                  aria-label={`Tirar ${a.nome || "o aviso"}`}
                  onClick={() => muda(chave, (r) => ({ ...r, arquivos: r.arquivos.filter((y) => y.id !== a.id) }))}
                >
                  ×
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      <div class="acoes">
        <button onClick={() => void anexa(chave, computador)}>Anexar arquivo</button>
        <button
          class="principal"
          disabled={pronto === "" || enviando}
          onClick={() => {
            if (!confirmando && linhaALinha(pronto, colagem())) {
              setConfirmando(true);
              return;
            }
            envia(pronto);
            muda(chave, () => ({ texto: "", arquivos: [] }));
          }}
        >
          {confirmando ? "Enviar assim mesmo" : "Enviar"}
        </button>
        <button onClick={() => history.back()}>Fechar</button>
      </div>
    </div>
  );
}
