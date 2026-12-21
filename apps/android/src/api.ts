// What the page asks the app (src-tauri/src/lib.rs), and what a tab sends back.

import { Channel, invoke } from "@tauri-apps/api/core";
import type { CoreAnswer } from "@keep/ui/core";

export type { CoreAnswer };

export interface Computador {
  /** The fingerprint of its host key: what it is known by. */
  id: string;
  nome: string;
  /** The name it gave itself, if the person calls it another one on this phone. */
  nome_de_la: string | null;
  usuario: string;
  enderecos: string[];
  porta: number;
  impressao: string;
  /** Whether it logs in with a password (its sshd takes no key), kept on this device sealed by the Keystore. */
  senha: boolean;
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
  /** Which side of it the pane was split off; null for a tab, and from an older `keep` (drawn to the right). */
  direcao: "direita" | "abaixo" | null;
  /** What it said about itself (`keep estado`): parado, trabalhando, bloqueado or concluido; empty when it said nothing. */
  nivel: string;
  estado_texto: string;
  /** Where the turn of the Claude or Codex in it stands: trabalhando, esperando, parado or desconhecido. */
  ia: string | null;
  /** Which AI the computer's core found in it, `claude` or `codex`: what the Mac names the program by, the process
   *  being called after its version (`2.1.345`). Null with none. */
  programa: string | null;
  /** The work its turn left running, as the Claude there counts it ("1 shell", "2 monitors"): at work, but not its
   *  turn. Empty from a `keep` of before it. */
  segundo_plano: string[];
  /** The Claude's permission mode while its turn runs, as the Mac reads it off its box: `plan`, `acceptEdits`,
   *  `bypass` or `auto`, the colour of its turn there. Null in the manual mode and from a `keep` of before it. */
  modo: string | null;
  clientes: number;
  /** A pane over its tab, or put away as a capsule; null in the split. */
  flutua: Flutua | null;
  /** The person paused it (`keep pausar`): nothing runs in it until resumed. Absent from a `keep` of before it. */
  pausada?: boolean;
  /** Its turn ended while the phone was not showing it, until opened here: the Mac's lime (estado.ts, marcaNaoVistas). */
  naoVista?: boolean;
}

export interface Flutua {
  modo: "mostrado" | "guardado";
  /** Left, top, width and height, in ten-thousandths of the tab. */
  quadro: [number, number, number, number];
}

export interface Workspace {
  /** Its name there: what every command finds it by. */
  nome: string;
  /** The name the app there shows for it, when one was given (`keep workspace renomear`). */
  dado: string | null;
  /** Root of this workspace's general tab, as named by `keep geral`. */
  geral: number | null;
  abas: Aba[];
}

/** A computer's list, in the order of the app's sidebar there, and when its daemon started: its tab numbers are that
 *  daemon's. */
export interface Lista {
  workspaces: Workspace[];
  inicio: number;
  /** Whether that order is the Mac app's, the one its memory's queue opens by, which `moveWorkspace` changes. */
  ordemDoApp: boolean;
  /** The uses of a kept password waiting on the person there, oldest first (folhaDaSenha.tsx). */
  senhas: PedidoDeSenha[];
}

/** A use of a kept password the AI asked there (`keep ia senha usar`): the tab it is for (none: a program outside the
 *  tabs), the password's name and the very command that will run with it. */
export interface PedidoDeSenha {
  /** The computer's, random and of one use. */
  id: string;
  workspace: string | null;
  aba: number | null;
  senha: string;
  comando: string;
}
/** The answers to one, as the computer's window gives them. */
export type DecisaoDeSenha = "uma" | "15min" | "negar";
/** The person's answer on this phone, signed with this device's key over the request as the computer lists it now;
 *  rejected when it was answered already (here or there) or ran out of time. The password never comes here. */
export const decideSenha = (id: string, pedido: string, decisao: DecisaoDeSenha) =>
  invoke<void>("decide_senha", { id, pedido, decisao });

export const computadores = () => invoke<Computador[]>("computadores");
export const leCodigo = (texto: string) => invoke<Codigo>("le_codigo", { texto });
/** Pairs by the code; `senha` for a computer whose sshd takes only a password, which a try without it says
 *  (`soSenha`). */
export const parear = (texto: string, senha?: string) => invoke<Computador>("parear", { texto, senha });
/** Another password for a computer paired by its password, once the one kept is refused: kept only if it logs in. */
export const novaSenha = (id: string, senha: string) => invoke<Computador>("nova_senha", { id, senha });

/** The core's errors about a password, known by their words (nucleo/src/lib.rs, `Erro::SoSenha`,
 *  `Erro::SenhaRecusada` and `Erro::SenhaPerdida`). */
export const SO_SENHA = "só aceita senha";
export const SENHA_RECUSADA = "recusou a senha";
export const SENHA_PERDIDA = "não abriu a senha guardada";
export const soSenha = (e: unknown) => String(e).includes(SO_SENHA);
export const senhaRecusada = (e: unknown) => String(e).includes(SENHA_RECUSADA);
export const senhaPerdida = (e: unknown) => String(e).includes(SENHA_PERDIDA);
/** The name this phone shows the computer by; empty, its own again. */
export const renomeia = (id: string, nome: string) => invoke<Computador>("renomeia", { id, nome });
export const esquecer = (id: string) => invoke<void>("esquecer", { id });
/** The workspaces and tabs there, with what each one is doing (`keep ls --json` there). */
export const abas = (id: string) => invoke<Lista>("abas", { id });

// What is done there, by the Keep of that computer (docs/android.md, "Trabalho nas abas"): a method of its API, the
// input checked there against the method's schema; an error says what went wrong, or that it needs updating.

export type Direcao = "direita" | "abaixo";
/** Where a tab or pane goes: another workspace, beside another pane of its own, or out to a tab of its own. */
export type Destino = { para: string } | { junto: number; direcao: Direcao } | { solta: true };

const chama = <T>(id: string, metodo: string, entrada: Record<string, unknown>) =>
  invoke<T>("chama", { id, metodo, entrada });

/** A new tab in `workspace` (made when there is none by that name), in `pasta` (else the home there). */
export const novaAba = (id: string, workspace: string, pasta?: string, nome?: string) =>
  chama<{ workspace: string; aba: number }>(id, "aba.nova", {
    workspace,
    ...(pasta ? { pasta } : {}),
    ...(nome ? { nome } : {}),
  });
/** The tab's name in the apps there (a pane names its tab); empty gives back its program's title. */
export const renomeiaAba = (id: string, workspace: string, aba: number, nome: string) =>
  chama<unknown>(id, "aba.renomear", { workspace, aba, nome });
/** A new pane beside `aba`, in the folder it works in: its number. */
export const divide = (id: string, workspace: string, aba: number, direcao: Direcao) =>
  chama<{ aba: number }>(id, "dividir", { workspace, aba, direcao });
/** Where the tab is now, and its number there (another workspace gives it another). */
export const moveAba = (id: string, workspace: string, aba: number, destino: Destino) =>
  chama<{ workspace: string; aba: number }>(id, "aba.mover", { workspace, aba, ...destino });
/** Closed as the apps close one: for a minute, `reabre` brings it back. The numbers closed, with its panes. */
export const fechaAba = (id: string, workspace: string, aba: number) =>
  chama<{ fechadas: number[] }>(id, "aba.fechar", { workspace, aba });
/** The name the apps there show for the workspace; empty gives back its own. */
export const renomeiaWorkspace = (id: string, workspace: string, nome: string) =>
  chama<unknown>(id, "workspace.renomear", { workspace, nome });
/** The workspace right before `antes` in the Mac app's sidebar there, or last (null): the order the memory's queue
 *  opens by. */
export const moveWorkspace = (id: string, workspace: string, antes: string | null) =>
  chama<{ ordem: string[] }>(id, "workspace.mover", antes === null ? { workspace } : { workspace, antes });
/** Every tab of the workspace closed as `fechaAba` closes one: `reabre` brings them all back. */
export const fechaWorkspace = (id: string, workspace: string) => invoke<void>("fecha_workspace", { id, workspace });
/** A file of a conversation, on the computer. */
export interface ArquivoDaConversa {
  caminho: string;
  nome: string;
  /** The extension, lower case; empty without one. */
  tipo: string;
  modificadoMs: number;
  tamanho: number;
  pasta: boolean;
}
/** The files of the Claude Code conversation in a tab there (`keep aba arquivos`); `conversa` null without one. */
export interface ArquivosDaConversa {
  conversa: { transcricao: string; sessao: string } | null;
  enviados: ArquivoDaConversa[];
  feitos: ArquivoDaConversa[];
  downloads: ArquivoDaConversa[];
  downloadsNegado: boolean;
}
export const arquivos = (id: string, workspace: string, aba: number) =>
  chama<ArquivosDaConversa>(id, "aba.arquivos", { workspace, aba });
/** Which of the paths given are on the computer (`keep caminhos`), in their order: a file's or folder's, or null; and
 *  the home there, for the `~` of one. */
export interface CaminhosDeLa {
  casa: string;
  achados: ({ caminho: string; pasta: boolean } | null)[];
}
export const caminhos = (id: string, lista: string[]) => chama<CaminhosDeLa>(id, "caminhos", { caminhos: lista });
/** The folders zoxide knows on the computer (`keep pastas`), the most visited first; none without zoxide there. */
export const pastas = (id: string) => chama<{ pastas: string[] }>(id, "pastas", {}).then((r) => r.pastas);
/** A tab's screen there with its colours (the sequences its daemon repaints a terminal with), on the grid it is held
 *  on: the palette's picture of it. */
export interface Previa {
  colunas: number;
  linhas: number;
  texto: string;
}
export const previa = (id: string, workspace: string, aba: number) => invoke<Previa>("previa", { id, workspace, aba });
/** Keys pressed in a tab there, by name (`keep enviar`: "enter", "baixo", "cima"…), which enters the tab at its own
 *  size: no attach of this phone's. */
export const teclas = (id: string, workspace: string, aba: number, nomes: string[]) =>
  chama<{ ok: true }>(id, "enviar", { workspace, aba, sequencia: nomes.map((tecla) => ({ tecla })) });

/** `texto` typed in a tab there, then Enter: a command in a shell. */
export const digita = (id: string, workspace: string, aba: number, texto: string) =>
  chama<{ ok: true }>(id, "enviar", { workspace, aba, sequencia: [{ texto }, { tecla: "enter" }] });

/** The tabs closed last there, still held, back where they were; null when there are none. */
export const reabre = (id: string) => invoke<{ workspace: string; abas: number[] } | null>("reabre", { id });
/** A line of a tab there with what was searched, as the computer's apps search all tabs. */
export interface Achado {
  workspace: string;
  aba: number;
  /** Counted from the oldest line of the tab's history, of `total`: the distance from the newest is what counts. */
  linha: number;
  total: number;
  texto: string;
  /** Where the match is in `texto`, in UTF-16 units (JavaScript's). */
  inicio: number;
  tamanho: number;
}
/** `texto` in every tab there, its screen and history, up to `limite` lines. */
export const busca = (id: string, texto: string, limite = 100) => invoke<Achado[]>("busca", { id, texto, limite });

/** A pane over its tab, put away as a capsule, or back in the split (`nao`), in the frame it had. */
export const flutua = (id: string, workspace: string, aba: number, modo: Flutua["modo"] | "nao", quadro?: Flutua["quadro"]) =>
  invoke<void>("flutua", { id, workspace, aba, modo, quadro: quadro ?? null });
export const redeMudou = () => invoke<void>("rede_mudou");
export const escaneia = () => invoke<string>("escaneia");
/** The window kept out of captures (FLAG_SECURE, one switch for it) while any part asks for it: the pairing code, a
 *  password prompt on a tab, a sheet's password field. `dono` is the part: one giving it up leaves the others'. */
const protecoes = new Set<object>();
export function protege(dono: object, sim: boolean): Promise<void> {
  const antes = protecoes.size > 0;
  if (sim) protecoes.add(dono);
  else protecoes.delete(dono);
  const agora = protecoes.size > 0;
  return antes === agora ? Promise.resolve() : invoke<void>("protege", { sim: agora });
}

/** A question to the core there about the AI (`keep ia senha|email …`), `entrada` (a password) on its input. */
export const ia = (id: string, args: string[], entrada?: string) => invoke<CoreAnswer>("ia", { id, args, entrada: entrada ?? null });
/** The wait a tab declared there (`keep geral espera`): what it said it waits on the person for (`keep estado --nivel
 *  bloqueado`) and since when, null when it waits for nothing or was answered; the Claude's last message in it, whole;
 *  and what keeps an answer from going now. */
export interface Espera {
  espera: { texto: string; desde: number } | null;
  mensagem: string | null;
  impede: string | null;
}
const geral = async (id: string, args: string[]): Promise<CoreAnswer> => {
  const r = await ia(id, ["geral", ...args]);
  if (r.ok !== true) throw new Error(typeof r.erro === "string" ? r.erro : "o Keep de lá não respondeu");
  return r;
};
export const espera = (id: string, workspace: string, aba: number) =>
  geral(id, ["espera", "--workspace", workspace, "--aba", String(aba)]) as Promise<CoreAnswer & Espera>;
/** `texto` sent in the tab's conversation as the answer to the wait declared at `desde`, and to no other. */
export const respondeEspera = (id: string, workspace: string, aba: number, desde: number, texto: string) =>
  geral(id, ["responder", "--workspace", workspace, "--aba", String(aba), "--espera", String(desde), "--texto", texto]);
/** This device's key's fingerprint, as a computer it is paired with lists it. */
export const impressaoDoAparelho = () => invoke<string>("impressao_do_aparelho");
/** Android's clipboard: what is copied is marked sensitive, so the system's preview does not show it. */
export const copia = (texto: string) => invoke<void>("copia", { texto });
/** What it holds: text, or the images copied, as files to send. */
export const cola = () => invoke<{ texto: string; arquivos: Escolhido[] }>("cola");

/** Android's permission to notify, asked where Android asks it (13 and later): whether it is given. */
export const pedeAvisos = () => invoke<boolean>("pede_avisos");
/** The notifications of the tabs on or off: on, a foreground service keeps the app watching out of sight. */
export const vigia = (liga: boolean) => invoke<void>("vigia", { liga });
/** Whether the fixed notification of the notices shows: Android may raise its channel, born off. */
export const avisoFixo = () => invoke<boolean>("aviso_fixo");

/** The control of this phone by a paired computer (ControleServico.kt), as Android has it now. */
export interface Controle {
  /** Android 11 or later: the control exists. */
  disponivel: boolean;
  /** Turned on by the person in Android's accessibility settings. */
  ligado: boolean;
  /** Listening now, at the Tailscale address. */
  aberto: boolean;
  /** Why it is closed. */
  motivo?: string;
  endereco?: string;
  /** The network it is open on, in words. */
  rede?: string;
  /** This phone has a key, which the computer `computador` has too. */
  chave: boolean;
  computador?: string;
  nomeDoComputador?: string;
  /** The person's private Wi-Fi networks, where it may open. */
  privados: string[];
  emWifi: boolean;
  /** The name of the Wi-Fi the phone is on, when Android tells it. */
  wifi?: string;
  /** The precise location allowed, and the phone's location on: Android tells the Wi-Fi's name only so. */
  localizacao: boolean;
  localizacaoLigada: boolean;
  /** The app's notifications allowed: without its notification, it does not open. */
  avisos: boolean;
  /** This phone's Tailscale address, while Tailscale is on. */
  tailscale?: string;
}
export const controle = () => invoke<Controle>("controle");
/** Android's permission to the precise location, for the Wi-Fi's name: whether it is given. */
export const pedeLocalizacao = () => invoke<boolean>("pede_localizacao");
/** A page of Android's settings: the control's service, the location, or this app's. */
export const abreAjustes = (qual: "acessibilidade" | "localizacao" | "app" | "avisoFixo") => invoke<void>("abre_ajustes", { qual });
/** The control off: whether it was on. */
export const desligaControle = () => invoke<boolean>("desliga_controle");
export const privadosDoControle = (privados: string[]) => invoke<void>("privados_do_controle", { privados });
/** A new key, kept by the computer `id` first and then by this phone: the computer that had one loses the control. */
export const ligaControle = (id: string) => invoke<void>("liga_controle", { id });

/** The tab on the screen, or none: while the app is in front, news of it is no news. */
export const vendo = (v: { id: string; workspace: string; aba: number } | null) => invoke<void>("vendo", v ?? {});

/** The tab a tapped notification opens, or whose question its "Responder" answers without opening it. */
export interface Abertura {
  /** The computer's fingerprint. */
  computador: string;
  workspace: string;
  aba: number;
  /** The notification's "Responder": the question's sheet over the list, not the tab. */
  responder?: boolean;
  /** A use of a password's notification (`workspace` and `aba` then say nothing): the request, and the answer tapped
   *  on it, or none when the notification itself was. */
  pedido?: string;
  decisao?: DecisaoDeSenha;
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
export const escolheArquivos = () => invoke<Escolhido[]>("escolhe_arquivos");
/** A photo taken now with the phone's camera app. */
export const tiraFoto = () => invoke<Escolhido>("tira_foto");
/** What other apps shared with Keep since the page last asked (`keep-compartilha` says there is more). */
export const compartilhados = () => invoke<{ arquivos: Escolhido[]; erro: string | null }>("compartilhados");
/** A file of the computer `id` (one of a conversation's) brought to the phone as `nome`: its path here. */
export const baixaArquivo = (id: string, caminho: string, nome: string) => invoke<string>("baixa_arquivo", { id, caminho, nome });
/** A picture of the computer `id` brought to the phone: its bytes, for the sheet to show. */
export const trazImagem = (id: string, caminho: string, nome: string) => invoke<ArrayBuffer>("traz_imagem", { id, caminho, nome });
/** A file brought from a computer opened by the app the person picks (`ver`), or shared with one. */
export const entregaArquivo = (caminho: string, ver: boolean) => invoke<void>("entrega_arquivo", { caminho, ver });
/** An address of the web opened in the phone's browser. */
/** The app's version and the newest published, null when this is it; with `baixa`, that one goes to Android's installer. */
export const atualiza = (baixa: boolean) => invoke<{ atual: string; nova: string | null }>("atualiza", { baixa });

export const abreLink = (url: string) => invoke<void>("abre_link", { url });
/** A one-use code to pair another device with a computer (`keep host parear --pela-janela` there) and its QR: `lado`
 *  by `lado` modules, row by row, `1` dark. */
export interface CodigoNovo {
  codigo: string;
  impressao: string;
  /** Until when it is good, in Unix seconds. */
  vence: number;
  lado: number;
  modulos: string;
}
/** How the wait for the other device ended: it took the code, or the code is no longer good (why). */
export interface FimDoPareamento {
  aceito: boolean;
  erro: string | null;
}
/** A new code for another device, the one shown before given up first; `fim` hears once how its wait ended, unless
 *  it is given up here. */
export function parearOutro(id: string, fim: (f: FimDoPareamento) => void) {
  const canal = new Channel<FimDoPareamento>();
  canal.onmessage = fim;
  return invoke<CodigoNovo>("parear_outro", { id, fim: canal });
}
/** The launcher's shortcuts (a long press on Keep's icon): these tabs, the last opened first, each straight to it. */
export const atalhosDoIcone = (abas: { computador: string; workspace: string; aba: number; nome: string }[]) =>
  invoke<void>("atalhos_do_icone", { abas });
/** The code shown given up: gone there once this resolves. */
export const parearOutroPara = () => invoke<void>("parear_outro_para");
/** The chosen file sent to the computer as `keep cp` sends one: its path there. */
export const enviaArquivo = (id: string, caminho: string, nome: string) =>
  invoke<string>("envia_arquivo", { id, caminho, nome });

export type EventoAba =
  | { tipo: "anexada"; aba: number }
  /** The size the screen is drawn at from now on: the computer's, while it looks at the tab too; 0×0 for the phone's own. */
  | { tipo: "grade"; cols: number; rows: number }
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
    case 7: {
      if (corpo.length < 4) return null;
      const d = new DataView(corpo.buffer, corpo.byteOffset, 4);
      return { tipo: "grade", cols: d.getUint16(0), rows: d.getUint16(2) };
    }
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
