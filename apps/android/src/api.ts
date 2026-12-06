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
  titulo: string;
  comando: string;
  pasta: string;
  ocupada: boolean;
  acabou: boolean;
  /** The tab this one is a pane of. */
  painel_de: number | null;
  estado: number;
  estado_texto: string;
  clientes: number;
}

export interface Workspace {
  nome: string;
  abas: Aba[];
}

export const computadores = () => invoke<Computador[]>("computadores");
export const leCodigo = (texto: string) => invoke<Codigo>("le_codigo", { texto });
export const parear = (texto: string) => invoke<Computador>("parear", { texto });
export const esquecer = (id: string) => invoke<void>("esquecer", { id });
export const lista = (id: string) => invoke<Workspace[]>("lista", { id });
export const redeMudou = () => invoke<void>("rede_mudou");
export const escaneia = () => invoke<string>("escaneia");
export const protege = (sim: boolean) => invoke<void>("protege", { sim });
/** Android's clipboard: what is copied is marked sensitive, so the system's preview does not show it. */
export const copia = (texto: string) => invoke<void>("copia", { texto });
export const cola = () => invoke<string>("cola");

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
