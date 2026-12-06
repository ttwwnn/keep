// The compose box over a tab (docs/android.md, "Caixa de composição"): a prompt written with all of Android's keyboard
// (suggestions, voice, emoji, which the terminal turns off), and files of the phone sent to the computer as `keep cp`
// sends them, each one's path put in the text. Enviar pastes the text into the tab and presses Enter.

import { useEffect, useRef, useState } from "preact/hooks";
import { enviaArquivo, escolheArquivo } from "./api";
import { aEnviar, comCaminho, nomeNoComputador } from "./composicao";

interface Arquivo {
  id: number;
  nome: string;
  estado: "enviando" | "enviado" | "falhou";
  motivo?: string;
}

interface Props {
  computador: string;
  nomeDoComputador: string;
  /** What was being written when the box last closed over this tab. */
  rascunho: string;
  guarda: (texto: string) => void;
  envia: (texto: string) => void;
}

export function CaixaDeComposicao({ computador, nomeDoComputador, rascunho, guarda, envia }: Props) {
  const [texto, setTexto] = useState(rascunho);
  const [arquivos, setArquivos] = useState<Arquivo[]>([]);
  const campo = useRef<HTMLTextAreaElement>(null);
  const proximo = useRef(1);

  useEffect(() => {
    const t = campo.current;
    if (!t) return;
    t.focus();
    t.setSelectionRange(t.value.length, t.value.length);
  }, []);

  const muda = (novo: string) => {
    setTexto(novo);
    guarda(novo);
  };
  const marca = (id: number, mudanca: Partial<Arquivo>) =>
    setArquivos((a) => a.map((x) => (x.id === id ? { ...x, ...mudanca } : x)));

  async function anexa() {
    const id = proximo.current++;
    const escolhido = await escolheArquivo().catch((e) => {
      // Going back from the picker is no failure.
      if (!String(e).includes("cancelado")) setArquivos((a) => [...a, { id, nome: "", estado: "falhou", motivo: String(e) }]);
      return null;
    });
    if (!escolhido) return;
    setArquivos((a) => [...a, { id, nome: escolhido.nome, estado: "enviando" }]);
    try {
      const caminho = await enviaArquivo(computador, escolhido.caminho, nomeNoComputador(escolhido.nome, new Date()));
      marca(id, { estado: "enviado" });
      // Where the cursor is now: the person may have gone on writing while it went.
      const t = campo.current;
      const atual = t?.value ?? texto;
      const r = comCaminho(atual, t?.selectionStart ?? atual.length, t?.selectionEnd ?? atual.length, caminho);
      muda(r.texto);
      requestAnimationFrame(() => {
        t?.focus();
        t?.setSelectionRange(r.cursor, r.cursor);
      });
    } catch (e) {
      marca(id, { estado: "falhou", motivo: String(e) });
    }
  }

  const enviando = arquivos.some((a) => a.estado === "enviando");
  const pronto = aEnviar(texto);

  return (
    <div class="compor">
      <textarea
        ref={campo}
        value={texto}
        onInput={(e) => muda(e.currentTarget.value)}
        placeholder={`O que mandar para a aba em ${nomeDoComputador}`}
        aria-label="Texto para a aba"
      />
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
                  onClick={() => setArquivos((x) => x.filter((y) => y.id !== a.id))}
                >
                  ×
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      <div class="acoes">
        <button onClick={() => void anexa()}>Anexar arquivo</button>
        <button
          class="principal"
          disabled={pronto === "" || enviando}
          onClick={() => {
            envia(pronto);
            guarda("");
          }}
        >
          Enviar
        </button>
        <button onClick={() => history.back()}>Fechar</button>
      </div>
    </div>
  );
}
