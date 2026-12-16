// The compose box over a tab (docs/android.md, "Caixa de composição"): a prompt written with all of Android's keyboard
// (suggestions, voice, emoji, which the terminal turns off), and files of the phone sent to the computer as `keep cp`
// sends them, each one's path put in the text. Enviar pastes the text into the tab and presses Enter. And the files
// sent from the keys bar's clip, whose path goes straight into the tab, with what is said of them (`Envios`). In a tab
// with the Claude or the Codex, the same text in a box that stays under the keys (`CaixaFixa`), as WhatsApp's: a field
// of Android's own, so choosing in it, its handles, Selecionar tudo and writing over what is chosen are Android's.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { type Escolhido, enviaArquivo, escolheArquivos, tiraFoto } from "./api";
import { AviaoIcon, ClipeIcon } from "./barra";
import {
  type Arquivo, aEnviar, comCaminho, linhaALinha, muda, nomeNoComputador, ouve, ouveTodos, rascunho, todosOsArquivos,
} from "./composicao";

/** The box's text field over each tab, while the box is open there: where the path of a file that arrives goes. */
const campos = new Map<string, HTMLTextAreaElement>();
/** The tabs on the screen: each types the path of a file sent from its keys bar, or says it cannot now. */
const abas = new Map<string, (caminho: string) => boolean>();
/** `f` is the tab `chave`'s; the function to take it back. */
export function recebeCaminhos(chave: string, f: (caminho: string) => boolean): () => void {
  abas.set(chave, f);
  return () => {
    if (abas.get(chave) === f) abas.delete(chave);
  };
}
let proximo = 1;

/** What other apps shared with Keep ("Compartilhar"), copied and waiting for a tab's compose box: main.tsx asks the
 *  app for them, and the box offers them. */
let recebidos: Escolhido[] = [];
/** Why the last share could not all be read: said where the waiting files are said. */
let naoLido: string | null = null;
const quemOuve = new Set<() => void>();
export function recebe(novos: Escolhido[], erro: string | null = null) {
  recebidos = [...recebidos, ...novos];
  naoLido = erro;
  quemOuve.forEach((f) => f());
}
export const quantosRecebidos = () => recebidos.length;
export const recebidoNaoLido = () => naoLido;
/** Told when the files shared with Keep change; the function to stop being told. */
export function ouveRecebidos(f: () => void): () => void {
  quemOuve.add(f);
  return () => quemOuve.delete(f);
}
/** What could not be read of the last share, read by the person; with `tudo`, the files that wait too. */
function largaRecebidos(tudo: boolean) {
  naoLido = null;
  if (tudo) recebidos = [];
  quemOuve.forEach((f) => f());
}
export const recebidosParaAnexar = async () => {
  const r = recebidos;
  recebidos = [];
  quemOuve.forEach((f) => f());
  return r;
};

/** Files to attach to the tab `chave`: chosen with Android's picker, one or several. */
export const doSeletor = () => escolheArquivos();
/** A photo taken now with the camera. */
export const daCamera = () => tiraFoto().then((f) => [f]);

/** Files (from `de`: the picker, the camera, or what another app shared) sent one by one to the computer of the tab
 *  `chave`. Each one's path goes in the text that tab keeps when it arrives (the box may have been written in, closed
 *  or opened again meanwhile): where the cursor is, with the box open; at the end, with it closed. `naAba` (from the
 *  tab, not the box): typed into the tab instead, when the box is not open and the tab takes it. */
export async function anexa(
  chave: string,
  computador: string,
  de: () => Promise<Escolhido[]> = doSeletor,
  naAba = false,
): Promise<void> {
  const escolhidos = await de().catch((e) => {
    // Going back from the picker or the camera is no failure.
    if (!String(e).includes("cancelado")) {
      const id = proximo++;
      muda(chave, (r) => ({ ...r, arquivos: [...r.arquivos, { id, nome: "", estado: "falhou", motivo: String(e) }] }));
    }
    return [] as Escolhido[];
  });
  for (const escolhido of escolhidos) await enviaUm(chave, computador, escolhido, naAba);
}

const tira = (chave: string, id: number) =>
  muda(chave, (r) => ({ ...r, arquivos: r.arquivos.filter((a) => a.id !== id) }));

async function enviaUm(chave: string, computador: string, escolhido: Escolhido, naAba: boolean): Promise<void> {
  const id = proximo++;
  const marca = (mudanca: Partial<Arquivo>) =>
    muda(chave, (r) => ({ ...r, arquivos: r.arquivos.map((a) => (a.id === id ? { ...a, ...mudanca } : a)) }));

  muda(chave, (r) => ({ ...r, arquivos: [...r.arquivos, { id, nome: escolhido.nome, estado: "enviando" }] }));
  let caminho: string;
  try {
    caminho = await enviaArquivo(computador, escolhido.caminho, nomeNoComputador(escolhido.nome, new Date()));
  } catch (e) {
    marca({ estado: "falhou", motivo: String(e) });
    return;
  }
  const campo = campos.get(chave);
  if (naAba && !campo && abas.get(chave)?.(caminho)) return tira(chave, id);
  const texto = rascunho(chave).texto;
  const naFixa = campo?.dataset.fixa !== undefined;
  const r = campo
    ? comCaminho(texto, campo.selectionStart, campo.selectionEnd, caminho)
    : comCaminho(texto, texto.length, texto.length, caminho);
  muda(chave, (x) => ({
    ...x,
    texto: r.texto,
    // In the box that stays, the path in sight says it: nothing more to say over the keys.
    arquivos: naFixa
      ? x.arquivos.filter((a) => a.id !== id)
      : x.arquivos.map((a) => (a.id === id ? { ...a, estado: "enviado" } : a)),
  }));
  if (campo) {
    requestAnimationFrame(() => {
      campo.focus();
      campo.setSelectionRange(r.cursor, r.cursor);
    });
  }
}

/** What is said of a file on its way to the computer. `deOutra`: the workspace of the tab it is for, when it is not the
 *  one on the screen. */
function ItemEnviado({ chave, arquivo: a, deOutra, children }: {
  chave: string;
  arquivo: Arquivo;
  deOutra?: string;
  children: string;
}) {
  return (
    <li class={a.estado}>
      <span class="nome">{a.nome || "Arquivo"}</span>
      <span class="detalhe">
        {a.estado === "falhou" ? `não foi${deOutra ? ` para ${deOutra}` : ""}: ${a.motivo}` : children}
      </span>
      {a.estado !== "enviando" && (
        <button class="tira" aria-label={`Tirar ${a.nome || "o aviso"}`} onClick={() => tira(chave, a.id)}>
          ×
        </button>
      )}
    </li>
  );
}

/** The files of the phone on their way to the computer, the ones that did not go and why, and the ones another app
 *  shared, which wait for a tab: over the keys bar of the tab `chave`, or on a screen with no tab. One that did not go
 *  is said wherever the person went meanwhile. */
export function Envios({ chave, computador }: { chave?: string; computador?: string }) {
  const [, redesenha] = useState(0);
  useEffect(() => {
    const muda = () => redesenha((n) => n + 1);
    const paradas = [ouveTodos(muda), ouveRecebidos(muda)];
    return () => paradas.forEach((p) => p());
  }, []);
  const arquivos = todosOsArquivos().filter((x) => x.chave === chave || x.arquivo.estado === "falhou");
  const n = quantosRecebidos();
  const naoLidoAqui = recebidoNaoLido();
  if (arquivos.length === 0 && n === 0 && !naoLidoAqui) return null;
  return (
    <ul class={chave ? "envios sobre-as-teclas" : "envios na-lista"} aria-live="polite" onMouseDown={(e) => e.preventDefault()}>
      {arquivos.map((x) => (
        <ItemEnviado key={x.arquivo.id} {...x} deOutra={x.chave === chave ? undefined : x.chave.split("\n")[1]}>
          {x.arquivo.estado === "enviando" ? "enviando…" : "no computador; o caminho está na caixa de texto"}
        </ItemEnviado>
      ))}
      {naoLidoAqui && (
        <li class="falhou">
          <span class="detalhe">Do que foi compartilhado, {naoLidoAqui}.</span>
          <button class="tira" aria-label="Tirar o aviso" onClick={() => largaRecebidos(false)}>
            ×
          </button>
        </li>
      )}
      {n > 0 && (
        <li>
          <span class="detalhe">
            {n === 1 ? "Um arquivo compartilhado" : `${n} arquivos compartilhados`}
            {chave ? "" : ": abra a aba para onde vai e toque em Anexar"}
          </span>
          {chave && computador && (
            <button class="anexa" onClick={() => void anexa(chave, computador, recebidosParaAnexar, true)}>
              Anexar
            </button>
          )}
          <button class="tira" aria-label="Descartar o compartilhado" onClick={() => largaRecebidos(true)}>
            ×
          </button>
        </li>
      )}
    </ul>
  );
}

/** `texto` put in the box over the tab `chave` where its cursor is, over what is chosen there, as a paste; false with no
 *  box open there. */
export function poeNaCaixa(chave: string, texto: string): boolean {
  const campo = campos.get(chave);
  if (!campo) return false;
  const { selectionStart: de, selectionEnd: ate } = campo;
  muda(chave, (r) => ({ ...r, texto: r.texto.slice(0, de) + texto + r.texto.slice(ate) }));
  requestAnimationFrame(() => {
    campo.focus();
    campo.setSelectionRange(de + texto.length, de + texto.length);
  });
  return true;
}

/** The box that stays, over the tab `chave`, if it is there. */
export const campoDaCaixa = (chave: string) => campos.get(chave) ?? null;

/** Why a text did not go from the box that stays, and whether a second tap sends it all the same. */
export interface Recusa {
  motivo: string;
  insiste?: boolean;
}

/** The text box of a tab with the Claude or the Codex, under the keys bar: what is written stays in it, and on the
 *  phone, until Enviar. Enter breaks the line. With nothing written, Enviar is the tab's Enter. What is in the AI's own
 *  box shows here too (composicao.ts, `espelha`). */
export function CaixaFixa({ chave, computador, envia, enter, pronta = false, direto, comModificador }: {
  chave: string;
  computador: string;
  /** Null once it went; else why not, the text staying. */
  envia: (texto: string, insiste: boolean) => Promise<Recusa | null>;
  enter: () => void;
  /** Whether there is something to send with nothing written (the options tapped in the sheet). */
  pronta?: boolean;
  /** "/" or "!" first thing in an empty box: true when the tab takes it, and what comes next, as typed there (the
   *  Claude's list of commands follows each letter). */
  direto: (tecla: string) => boolean;
  /** A letter typed with the bar's Ctrl or Alt lit: true when it went to the tab. */
  comModificador: (letra: string) => boolean;
}) {
  const [, redesenha] = useState(0);
  const [recusa, setRecusa] = useState<Recusa | null>(null);
  const [indo, setIndo] = useState(false);
  useEffect(() => ouve(chave, () => redesenha((n) => n + 1)), [chave]);
  const { texto, arquivos } = rascunho(chave);
  const campo = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const t = campo.current!;
    campos.set(chave, t);
    t.setSelectionRange(t.value.length, t.value.length);
    return () => {
      if (campos.get(chave) === t) campos.delete(chave);
    };
  }, [chave]);
  const pronto = aEnviar(texto);
  const manda = async () => {
    if (pronto === "" && !pronta) return enter();
    setIndo(true);
    const r = await envia(pronto, recusa?.insiste ?? false).catch((e): Recusa => ({ motivo: String(e) }));
    setIndo(false);
    setRecusa(r);
    // What was written meanwhile stays.
    if (!r) muda(chave, (x) => ({ ...x, daIa: undefined, texto: x.texto.startsWith(pronto) ? x.texto.slice(pronto.length).trimStart() : x.texto }));
  };
  return (
    <div class="caixa-fixa">
      {recusa && <p class="linhas" role="alert">{recusa.motivo}</p>}
      <div class="linha-da-caixa">
        <button type="button" tabIndex={-1} class="tecla anexar" aria-label="Anexar arquivo"
          onMouseDown={(e) => e.preventDefault()} onClick={() => void anexa(chave, computador, doSeletor, true)}>
          <ClipeIcon />
        </button>
        <textarea
          ref={campo}
          data-fixa=""
          rows={1}
          value={texto}
          placeholder="Mensagem"
          aria-label="Mensagem para a aba"
          onInput={(e) => {
            const t = e.currentTarget;
            const novo = t.value;
            const fim = t.selectionStart;
            const entrou = novo.length > texto.length ? novo.slice(Math.max(0, fim - (novo.length - texto.length)), fim) : "";
            // Not the text's: the field back as it was, the keyboard's composition with it.
            if (([...entrou].length === 1 && comModificador(entrou)) || (texto === "" && /^[/!]$/.test(novo) && direto(novo))) {
              t.value = texto;
              t.setSelectionRange(fim - entrou.length, fim - entrou.length);
              return;
            }
            muda(chave, (r) => ({ ...r, texto: novo }));
            setRecusa(null);
          }}
        />
        <button type="button" tabIndex={-1} class="tecla enviar" aria-label={recusa?.insiste ? "Enviar assim mesmo" : "Enviar"}
          disabled={indo || arquivos.some((a) => a.estado === "enviando")}
          onMouseDown={(e) => e.preventDefault()} onClick={() => void manda()}>
          <AviaoIcon />
        </button>
      </div>
    </div>
  );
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
  useEffect(() => ouveRecebidos(() => redesenha((n) => n + 1)), []);
  const recebidosAqui = quantosRecebidos();
  const naoLidoAqui = recebidoNaoLido();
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
      {naoLidoAqui && (
        <p class="linhas" role="alert">
          Do que foi compartilhado com o Keep, {naoLidoAqui}.
        </p>
      )}
      {arquivos.length > 0 && (
        <ul class="envios" aria-live="polite">
          {arquivos.map((a) => (
            <ItemEnviado key={a.id} chave={chave} arquivo={a}>
              {a.estado === "enviando" ? `enviando para ${nomeDoComputador}…` : `em ${nomeDoComputador}; o caminho está no texto`}
            </ItemEnviado>
          ))}
        </ul>
      )}
      <div class="acoes">
        <button onClick={() => void anexa(chave, computador)}>Anexar arquivos</button>
        <button onClick={() => void anexa(chave, computador, daCamera)}>Câmera</button>
        {recebidosAqui > 0 && (
          <button onClick={() => void anexa(chave, computador, recebidosParaAnexar)}>
            {recebidosAqui === 1 ? "Anexar o recebido" : `Anexar os ${recebidosAqui} recebidos`}
          </button>
        )}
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
