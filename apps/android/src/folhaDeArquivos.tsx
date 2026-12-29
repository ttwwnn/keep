// The files of the Claude Code or Codex conversation in a tab (docs/android.md, "Arquivos da conversa"): read on the
// computer by its own Keep (`keep aba arquivos`, the reader of the computer's apps' panel), the ones the conversation
// made for the person first, then the ones the person sent it, then the computer's Downloads. A file's path goes into
// the tab, as a drop of it on the computer's terminal does, or onto the phone's clipboard.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import * as api from "./api";
import type { ArquivoDaConversa, ArquivosDaConversa } from "./api";
import { nomeInteiro, quandoMudou, tamanhoLegivel, tipoDaImagem } from "./arquivos";

/** How many of the computer's Downloads are listed: the newest. */
const DOWNLOADS_MAX = 20;

export function FolhaDeArquivos({ computador, nomeDoComputador, workspace, aba, nomeDaAba, poeNaAba, copiou, fecha, inicial }: {
  computador: string;
  nomeDoComputador: string;
  workspace: string;
  aba: number;
  nomeDaAba: string;
  /** The path into the tab on the screen, as typed (the sheet closes first). */
  poeNaAba: (caminho: string) => void;
  copiou: (texto: string) => void;
  fecha: () => void;
  /** Open on this one (a path tapped in the tab); Voltar goes to the conversation's list. */
  inicial?: ArquivoDaConversa;
}) {
  const [lidos, setLidos] = useState<ArquivosDaConversa | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [escolhido, setEscolhido] = useState<ArquivoDaConversa | null>(inicial ?? null);
  const folha = useRef<HTMLElement>(null);
  const [trazendo, setTrazendo] = useState(false);
  // The file brought from the computer to the phone, then opened by the app the person picks or shared with one.
  const entrega = async (a: ArquivoDaConversa, ver: boolean) => {
    setTrazendo(true);
    setErro(null);
    try {
      const aqui = await api.baixaArquivo(computador, a.caminho, nomeInteiro(a));
      await api.entregaArquivo(aqui, ver);
    } catch (e) {
      setErro(String(e));
    } finally {
      setTrazendo(false);
    }
  };
  // A picture chosen is brought from the computer and shown here: in the tab it is a word (`[Image #N]`), at most a small one.
  const [imagem, setImagem] = useState<string | null>(null);
  useEffect(() => {
    const tipo = escolhido && tipoDaImagem(escolhido);
    setImagem(null);
    if (!escolhido || !tipo) return;
    let vale = true;
    let url: string | null = null;
    api.trazImagem(computador, escolhido.caminho, nomeInteiro(escolhido)).then(
      (bytes) => {
        if (!vale) return;
        url = URL.createObjectURL(new Blob([bytes], { type: tipo }));
        setImagem(url);
      },
      (e) => vale && setErro(String(e)),
    );
    return () => {
      vale = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [computador, escolhido?.caminho]);
  const le = () => {
    setErro(null);
    api.arquivos(computador, workspace, aba).then(setLidos, (e) => setErro(String(e)));
  };
  useEffect(le, [computador, workspace, aba]);
  useLayoutEffect(() => {
    folha.current?.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
  }, [escolhido, lidos === null]);

  const agora = new Date();
  const lista = (titulo: string, itens: ArquivoDaConversa[], vazio: string) => (
    <section class="arquivos-da-conversa" aria-label={titulo}>
      <h3>{titulo}</h3>
      {itens.length === 0 ? (
        <p class="detalhe">{vazio}</p>
      ) : (
        <ul class="acoes-da-folha">
          {itens.map((a) => (
            <li key={a.caminho}>
              <button class="arquivo" onClick={() => setEscolhido(a)}>
                <span class="nome">{nomeInteiro(a)}</span>
                <span class="detalhe">
                  {a.pasta ? "pasta" : tamanhoLegivel(a.tamanho)} · {quandoMudou(a.modificadoMs, agora)}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );

  return (
    <>
      <div class="folha-fundo" aria-hidden="true" onClick={fecha} />
      <section class="folha" ref={folha} role="dialog" aria-modal="true" aria-labelledby="folha-titulo">
        <h2 id="folha-titulo">{escolhido ? nomeInteiro(escolhido) : "Arquivos da conversa"}</h2>
        <p class="detalhe">
          {escolhido ? escolhido.caminho : `${nomeDaAba} em ${nomeDoComputador}`}
        </p>
        {erro && (
          <p class="erro" role="alert">
            {erro}
          </p>
        )}
        {escolhido &&
          tipoDaImagem(escolhido) &&
          (imagem ? (
            <img class="imagem-da-conversa" src={imagem} alt={nomeInteiro(escolhido)} />
          ) : (
            !erro && (
              <p class="detalhe" role="status">
                Trazendo a imagem de {nomeDoComputador}…
              </p>
            )
          ))}
        {escolhido ? (
          <ul class="acoes-da-folha">
            <li>
              <button onClick={() => poeNaAba(escolhido.caminho)}>Pôr o caminho na aba</button>
            </li>
            <li>
              <button onClick={() => void api.copia(escolhido.caminho).then(() => copiou("Caminho copiado."), (e) => setErro(String(e)))}>
                Copiar o caminho
              </button>
            </li>
            {!escolhido.pasta && (
              <>
                <li>
                  <button disabled={trazendo} onClick={() => void entrega(escolhido, true)}>
                    {trazendo ? "Trazendo do computador…" : "Abrir no celular"}
                  </button>
                </li>
                <li>
                  <button disabled={trazendo} onClick={() => void entrega(escolhido, false)}>
                    Compartilhar
                  </button>
                </li>
              </>
            )}
          </ul>
        ) : lidos === null ? (
          !erro && <p class="detalhe" role="status">Lendo a conversa em {nomeDoComputador}…</p>
        ) : lidos.conversa === null ? (
          <p class="detalhe" role="status">
            Esta aba não tem conversa do Claude Code ou do Codex, ou a IA ainda não respondeu nela (o Codex dá nome à
            conversa depois da primeira resposta).
          </p>
        ) : (
          <>
            {lista("Feitos pela conversa", lidos.feitos, "Nada ainda.")}
            {lista("Enviados à conversa", lidos.enviados, "Nada ainda.")}
            {lista(
              `Downloads de ${nomeDoComputador}`,
              lidos.downloads.slice(0, DOWNLOADS_MAX),
              lidos.downloadsNegado ? "O computador não deixou ler a pasta." : "Vazia.",
            )}
          </>
        )}
        {escolhido ? (
          <button class="fechar-folha" onClick={() => setEscolhido(null)}>
            Voltar
          </button>
        ) : (
          <div class="acoes-do-pe">
            <button onClick={le}>Atualizar</button>
            <button class="fechar-folha" onClick={fecha}>
              Fechar
            </button>
          </div>
        )}
      </section>
    </>
  );
}
