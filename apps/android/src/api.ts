// What the page asks the app (src-tauri/src/lib.rs), and what a tab sends back.

import { Channel, invoke } from "@tauri-apps/api/core";

export interface Computador {
  /** The fingerprint of its host key: what it is known by. */
  id: string;
  nome: string;
  usuario: string;
  enderecos: string[];
  porta: number;
  impressao: string;
}

export interface Codigo {
  computador: Computador;
  /** When the code stops working, in unix seconds. */
  vence: number;
}

export interface Aba {
  id: number;
  /** What the app there calls it: the name given to it, else its title, else what runs in it. */
  titulo: string;
  comando: string;
  pasta: string;
  ocupada: boolean;
  acabou: boolean;
  /** The tab this one is a pane of. */
  painel_de: number | null;
  /** What it said about itself (`keep estado`): parado, trabalhando, bloqueado or concluido; empty when it said nothing. */
  nivel: string;
  estado_texto: string;
  /** Where the turn of the Claude or Codex in it stands: trabalhando, esperando, parado or desconhecido. */
  ia: string | null;
  clientes: number;
}

export interface Workspace {
  nome: string;
  /** Root of this workspace's general tab, as named by `keep geral`. */
  geral: number | null;
  abas: Aba[];
}

export const computadores = () => invoke<Computador[]>("computadores");
export const leCodigo = (texto: string) => invoke<Codigo>("le_codigo", { texto });
export const parear = (texto: string) => invoke<Computador>("parear", { texto });
export const esquecer = (id: string) => invoke<void>("esquecer", { id });
/** The workspaces and tabs there, with what each one is doing (`keep ls --json` there). */
export const abas = (id: string) => invoke<Workspace[]>("abas", { id });
export const redeMudou = () => invoke<void>("rede_mudou");
export const escaneia = () => invoke<string>("escaneia");
export const protege = (sim: boolean) => invoke<void>("protege", { sim });
/** Android's clipboard: what is copied is marked sensitive, so the system's preview does not show it. */
export const copia = (texto: string) => invoke<void>("copia", { texto });
export const cola = () => invoke<string>("cola");

/** Android's permission to notify, asked where Android asks it (13 and later): whether it is given. */
export const pedeAvisos = () => invoke<boolean>("pede_avisos");
/** The notifications of the tabs on or off: on, a foreground service keeps the app watching out of sight. */
export const vigia = (liga: boolean) => invoke<void>("vigia", { liga });

/** The tab on the screen, or none: while the app is in front, news of it is no news. */
export const vendo = (v: { id: string; workspace: string; aba: number } | null) => invoke<void>("vendo", v ?? {});

/** The tab a tapped notification opens. */
export interface Abertura {
  /** The computer's fingerprint. */
  computador: string;
  workspace: string;
  aba: number;
  nome: string;
}
/** The tab of the notification that started the app, or of one tapped before the page was there; once. */
export const abertura = () => invoke<Abertura | null>("abertura");

/** A file chosen with Android's picker, copied into the app's cache until it is sent. */
export interface Escolhido {
  caminho: string;
  nome: string;
  tamanho: number;
}
/** Android's picker; rejected ("cancelado") when the person goes back. */
export const escolheArquivo = () => invoke<Escolhido>("escolhe_arquivo");
/** The chosen file sent to the computer as `keep cp` sends one: its path there. */
export const enviaArquivo = (id: string, caminho: string, nome: string) =>
  invoke<string>("envia_arquivo", { id, caminho, nome });

export type EventoAba =
  | { tipo: "anexada"; aba: number }
  | { tipo: "tela"; dados: Uint8Array }
  | { tipo: "saida"; dados: Uint8Array }
  | { tipo: "caiu"; motivo: string }
  | { tipo: "acabou" }
  | { tipo: "erro"; motivo: string };

/** One message of a tab: a byte saying what it is, then the rest (lib.rs, `mod tipo`). */
export function decodifica(mensagem: ArrayBuffer | Uint8Array | number[]): EventoAba | null {
  const b =
    mensagem instanceof Uint8Array ? mensagem : Array.isArray(mensagem) ? Uint8Array.from(mensagem) : new Uint8Array(mensagem);
  if (b.length === 0) return null;
  const corpo = b.subarray(1);
  const texto = () => new TextDecoder().decode(corpo);
  switch (b[0]) {
    case 1:
      return corpo.length < 4 ? null : { tipo: "anexada", aba: new DataView(corpo.buffer, corpo.byteOffset, 4).getUint32(0) };
    case 2:
      return { tipo: "tela", dados: corpo };
    case 3:
      return { tipo: "saida", dados: corpo };
    case 4:
      return { tipo: "caiu", motivo: texto() };
    case 5:
      return { tipo: "acabou" };
    case 6:
      return { tipo: "erro", motivo: texto() };
    default:
      return null;
  }
}

/** A tab on the screen. */
export interface Anexada {
  escreve(dados: Uint8Array): void;
  /** 0×0 while the app is out of sight: the tab is not shrunk for nobody. */
  tamanho(cols: number, rows: number): void;
  fecha(): void;
}

export async function anexa(
  computador: string,
  workspace: string,
  aba: number,
  cols: number,
  rows: number,
  aoEvento: (e: EventoAba) => void,
): Promise<Anexada> {
  const eventos = new Channel<ArrayBuffer>();
  eventos.onmessage = (m) => {
    const e = decodifica(m as ArrayBuffer);
    if (e) aoEvento(e);
  };
  const n = await invoke<number>("anexa", { id: computador, workspace, aba, cols, rows, eventos });
  return {
    escreve: (dados) => void invoke("escreve", { aba: n, dados: Array.from(dados) }),
    tamanho: (c, r) => void invoke("tamanho", { aba: n, cols: c, rows: r }),
    fecha: () => void invoke("fecha", { aba: n }),
  };
}
