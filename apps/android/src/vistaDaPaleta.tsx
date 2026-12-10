// The palette on the screen (docs/android.md, "Paleta e busca"): what can be done, the tabs to go to and the folders to open one
// in, found by what is typed (paleta.ts), with the screen of the tab it would go to (previaDaAba.tsx); and, asked
// for, every tab's screen and history searched by the daemon of the computer, each line found a way to the place it
// is in. Over everything; back closes it.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import * as api from "./api";
import type { Achado } from "./api";
import { comNumero } from "./estado";
import { type Item, filtra } from "./paleta";
import { PreviaDaAba } from "./previaDaAba";

/** What was chosen: an item of the list, or a line found in a tab (`onde`, its workspace). */
export type Escolha = Item | { tipo: "achado"; achado: Achado; onde: string; rotulo: string; geral: boolean };

/** How long the typing rests before the computer is asked. */
const ESPERA_BUSCA_MS = 300;

export function Paleta({ computador, modo, itens, nomeDaAba, escolhe, fecha }: {
  computador: string;
  /** The list, or the search in all tabs. */
  modo: "tudo" | "busca";
  itens: Item[];
  /** How a found line's tab is called, its workspace, and whether it is the workspace's general tab. */
  nomeDaAba: (workspace: string, aba: number) => { onde: string; rotulo: string; geral: boolean };
  escolhe: (e: Escolha) => void;
  fecha: () => void;
}) {
  const [texto, setTexto] = useState("");
  const [em, setEm] = useState(0);
  const [achados, setAchados] = useState<Achado[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const campo = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => campo.current?.focus(), [modo]);

  // The search in all tabs asks once the typing rests, and only the newest question's answer stands.
  useEffect(() => {
    if (modo !== "busca") return;
    setErro(null);
    // What came for the text before is not this text's: nothing to choose until the computer answers.
    setAchados(null);
    if (!texto.trim()) return;
    let vivo = true;
    const t = window.setTimeout(() => {
      api.busca(computador, texto).then(
        (a) => vivo && (setAchados(a), setEm(0)),
        (e) => vivo && setErro(String(e)),
      );
    }, ESPERA_BUSCA_MS);
    return () => {
      vivo = false;
      clearTimeout(t);
    };
  }, [modo, texto, computador]);

  const lista: Escolha[] =
    modo === "busca"
      ? (achados ?? []).map((achado) => ({ tipo: "achado", achado, ...nomeDaAba(achado.workspace, achado.aba) }))
      : filtra(itens, texto);
  const atual = Math.min(em, Math.max(0, lista.length - 1));
  const naVez = lista[atual];

  const teclas = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setEm((n) => Math.max(0, Math.min(lista.length - 1, n + (e.key === "ArrowDown" ? 1 : -1))));
    } else if (e.key === "Enter" && lista[atual]) {
      e.preventDefault();
      escolhe(lista[atual]);
    }
  };

  return (
    <>
      <div class="paleta-fundo" aria-hidden="true" onClick={fecha} />
      <section class="paleta" role="dialog" aria-modal="true" aria-label={modo === "busca" ? "Buscar em todas as abas" : "Paleta"}>
        <input
          ref={campo}
          value={texto}
          role="combobox"
          aria-expanded="true"
          aria-controls="paleta-lista"
          aria-activedescendant={lista[atual] ? `paleta-${atual}` : undefined}
          placeholder={modo === "busca" ? "Buscar em todas as abas" : "Comando, aba ou pasta"}
          autocomplete="off"
          autocapitalize="off"
          spellcheck={false}
          enterkeyhint="go"
          onInput={(e) => {
            setTexto((e.target as HTMLInputElement).value);
            setEm(0);
            // In the same frame as the key: an Enter right after it finds nothing of the text before.
            if (modo === "busca") setAchados(null);
          }}
          onKeyDown={teclas}
        />
        {erro && <p class="erro" role="alert">{erro}</p>}
        {modo === "busca" && achados?.length === 0 && <p class="detalhe" role="status">Nada em nenhuma aba.</p>}
        {modo === "busca" && achados === null && texto.trim() && !erro && (
          <p class="detalhe" role="status">Buscando em todas as abas…</p>
        )}
        {naVez?.tipo === "aba" && <PreviaDaAba computador={computador} workspace={naVez.workspace} aba={naVez.aba} />}
        <ul class="paleta-lista" id="paleta-lista" role="listbox">
          {lista.map((item, n) => (
            <li key={chave(item, n)} id={`paleta-${n}`} role="option" aria-selected={n === atual}>
              <button class={n === atual ? "item-da-paleta atual" : "item-da-paleta"} tabIndex={-1} onClick={() => escolhe(item)}>
                <span class="nome">
                  {item.tipo === "aba"
                    ? comNumero(item.aba, item.rotulo, item.geral)
                    : item.tipo === "achado"
                      ? `${item.onde} · ${comNumero(item.achado.aba, item.rotulo, item.geral)}`
                      : item.rotulo}
                </span>
                {item.tipo === "achado" ? (
                  <span class="detalhe linha-achada">
                    {item.achado.texto.slice(0, item.achado.inicio)}
                    <mark>{item.achado.texto.slice(item.achado.inicio, item.achado.inicio + item.achado.tamanho)}</mark>
                    {item.achado.texto.slice(item.achado.inicio + item.achado.tamanho)}
                  </span>
                ) : (
                  item.tipo !== "comando" && <span class="detalhe">{item.detalhe}</span>
                )}
              </button>
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}

const chave = (e: Escolha, n: number) =>
  e.tipo === "comando"
    ? e.comando
    : e.tipo === "aba"
      ? `${e.workspace}\u001f${e.aba}`
      : e.tipo === "pasta"
        ? `pasta\u001f${e.pasta}`
        : `${e.achado.workspace}\u001f${e.achado.aba}\u001f${e.achado.linha}\u001f${n}`;
