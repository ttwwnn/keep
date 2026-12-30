// Keep para Android: the paired computers, pairing one, a computer's workspaces and tabs, a tab, and the
// notifications of what happens in the tabs.

import { render, type ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { Frame, SidebarDisclosure, SidebarFrame, SidebarIcon } from "@keep/ui/app";
import { FocusHistory } from "@keep/ui/focusHistory";
import { COMPACT, sidebarMode } from "@keep/ui/layout";
import * as api from "./api";
import type { Aba, Abertura, Codigo, Computador, Workspace } from "./api";
import type { Vistas } from "./estado";
import {
  abaDoAviso, abasDoWorkspace, aceitaResposta, comNumero, corDoNome, detalhe, estadoDaAba, estadoDoWorkspace, marcaNaoVistas, nomeDaPasta, ponto, subDaAba, temPontinho, tinta,
} from "./estado";
import { PAINEIS_NO_APK, type Ordem, antesDe, emArvore, naOrdem, ordemLida, posta, raiz, raizesNaOrdem, umDeCadaVez } from "./operacoes";
import { type Arrastando, type DoArrasto, type Levando, arrastaAba, arrastaWorkspace, dicaDoArrasto } from "./arrasto";
import { VistaDaAba } from "./vista";
import { type Comando, abas as abasDaPaleta, comandos, pastas } from "./paleta";
import { type Escolha, Paleta } from "./vistaDaPaleta";
import { ABRIR_CAMINHO, BUSCAR_NO_PAINEL, MODO_DE_COPIA, POR_NA_ABA, type Revelar } from "./terminal";
import { Envios, recebe } from "./compor";
import { FolhaDeAparelhos } from "./folhaDeAparelhos";
import { FolhaDeArquivos } from "./folhaDeArquivos";
import { FolhaDaResposta } from "./folhaDaResposta";
import { FolhaDaSenha } from "./folhaDaSenha";
import { FolhaDeEmail } from "./folhaDeEmail";
import { FolhaDeSenhas } from "./folhaDeSenhas";
import { arquivoDoCaminho, aspasDoShell } from "./arquivos";
import { abaDesenhada } from "./paineis";
import { pastaDaNova } from "./operacoes";
import { Rodape } from "./rodape";
import { atalhoDe } from "./atalhos";
import { FONTE_MAX, FONTE_MIN, GUARDADAS, PADRAO, guardadas, lidas } from "./teclas";
import { FONTE_PADRAO, MUDOU, escolheTema, filtraTemas, fonteAtual, mudaFonte, nomesDosTemas, pintaOChrome, temaEscolhido } from "./aparencia";
import { FolhaDeTrabalho, type Pedido, Reabrir, type Resultado, rotuloDaAba, rotuloDoWorkspace } from "./trabalho";
import { abreSobreposta, fechaSobreposta, fechaSobrepostaAgora, quantasSaem, temSobreposta, voltaPilha } from "./voltar";
import { carrega, guarda } from "./preferencias";
import { PainelDoControle } from "./controle";
import "./estilo.css";

type Tela =
  | { qual: "inicio" }
  | { qual: "parear" }
  | { qual: "confere"; texto: string; codigo: Codigo }
  | { qual: "computador"; computador: Computador }
  | { qual: "aba"; computador: Computador; workspace: string; aba: Aba; gaveta?: true }
  | { qual: "teclas" }
  | { qual: "aparencia" }
  | { qual: "controle" };

// The phone's network changed (Wi-Fi to mobile data, or back): the open tabs reconnect at once, rather than when
// the old connection's keepalive gives up.
let espera: number | undefined;
const mudouARede = () => {
  clearTimeout(espera);
  espera = window.setTimeout(() => void api.redeMudou().catch(() => {}), 300);
};
window.addEventListener("online", mudouARede);
(navigator as Navigator & { connection?: EventTarget }).connection?.addEventListener("change", mudouARede);

/** Whether the person turned the notifications of the tabs on: they come back on with the app. */
const AVISOS = "keep.avisos";
const avisosLigados = () => localStorage.getItem(AVISOS) === "1";

/** How often a computer's list asks again, while it is on the screen. */
const ATUALIZA_MS = 5000;
const volta = () => history.back();

/** A question to answer without opening its tab, asked for by a notification's "Responder": each its own `id`, and
 *  each sheet opened once, also with the computer's screen made again (another computer's in between). */
interface PedidoDeResposta {
  id: number;
  computador: string;
  workspace: string;
  aba: number;
  nome: string;
}
let pedidosDeResposta = 0;
let pedidoAtendido = 0;

/** A use of a password's notification tapped: its request, and the answer tapped on it (none: the notification itself,
 *  whose sheet asks again). Each its own `id`, each handled once. */
interface SenhaTocada {
  id: number;
  computador: string;
  pedido: string;
  decisao?: api.DecisaoDeSenha;
}
let senhasTocadas = 0;
let senhaAtendida = 0;

function App() {
  // The screens one is in, the last on top: Android's back takes one off (history.back, popstate).
  const [pilha, setPilha] = useState<Tela[]>([{ qual: "inicio" }]);
  const pilhaAgora = useRef(pilha);
  pilhaAgora.current = pilha;
  const trocarAoVoltar = useRef<Tela | null>(null);
  // How many screens the next back takes off at once: those of a tab closed there (`sai`).
  const tirarAoVoltar = useRef(0);
  const tela = pilha[pilha.length - 1];
  const vai = (t: Tela) => {
    history.pushState(null, "");
    setPilha((p) => [...p, t]);
  };
  const troca = (t: Tela) => setPilha((p) => [...p.slice(0, -1), t]);
  useEffect(() => {
    const aoVoltar = () => {
      const tira = tirarAoVoltar.current;
      tirarAoVoltar.current = 0;
      const escolhida = trocarAoVoltar.current;
      trocarAoVoltar.current = null;
      const fechouSobreposta = fechaSobreposta();
      setPilha((p) => (tira > 0 ? p.slice(0, Math.max(1, p.length - tira)) : voltaPilha(p, escolhida, fechouSobreposta)));
    };
    window.addEventListener("popstate", aoVoltar);
    return () => window.removeEventListener("popstate", aoVoltar);
  }, []);

  // The app's colours (background and ink) follow the chosen terminal theme, so the phone matches the computer.
  useEffect(() => {
    void pintaOChrome();
    const aoMudar = () => void pintaOChrome();
    window.addEventListener(MUDOU, aoMudar);
    return () => window.removeEventListener(MUDOU, aoMudar);
  }, []);

  // A tapped notification opens its tab, over whatever is on the screen; back returns to it. Asked for when the page
  // is up (the one that started the app, or one tapped while it loaded), and again at each tap told by an event
  // (AparelhoPlugin.kt).
  const topo = useRef(tela);
  topo.current = tela;
  // Its "Responder" opens the question's sheet over the computer's list (or over a tab of it already on the screen),
  // not the tab.
  const [resposta, setResposta] = useState<PedidoDeResposta | null>(null);
  const [senhaTocada, setSenhaTocada] = useState<SenhaTocada | null>(null);
  useEffect(() => {
    const abre = async (a: Abertura | null) => {
      if (!a) return;
      const computador = (await api.computadores()).find((c) => c.id === a.computador);
      const t = topo.current;
      if (!computador) return;
      if (a.pedido) {
        if (!((t.qual === "computador" || t.qual === "aba") && t.computador.id === computador.id)) vai({ qual: "computador", computador });
        setSenhaTocada({ id: ++senhasTocadas, computador: computador.id, pedido: a.pedido, decisao: a.decisao });
        return;
      }
      if (a.responder) {
        if (!((t.qual === "computador" || t.qual === "aba") && t.computador.id === computador.id)) vai({ qual: "computador", computador });
        setResposta({ id: ++pedidosDeResposta, computador: computador.id, workspace: a.workspace, aba: a.aba, nome: a.nome });
        return;
      }
      if (t.qual === "aba" && t.computador.id === computador.id && t.workspace === a.workspace && t.aba.id === a.aba) return;
      vai({ qual: "aba", computador, workspace: a.workspace, aba: abaDoAviso(a.aba, a.nome) });
    };
    const aoAbrir = () => void api.abertura().then(abre, () => {});
    aoAbrir();
    window.addEventListener("keep-abre", aoAbrir);
    return () => window.removeEventListener("keep-abre", aoAbrir);
  }, []);

  // Files another app shared with Keep ("Compartilhar"): asked for when the page is up and at each share told by an
  // event (AparelhoPlugin.kt), and kept for a tab's compose box.
  useEffect(() => {
    const pega = () =>
      void api.compartilhados().then((r) => (r.arquivos.length > 0 || r.erro) && recebe(r.arquivos, r.erro), () => {});
    pega();
    window.addEventListener("keep-compartilha", pega);
    return () => window.removeEventListener("keep-compartilha", pega);
  }, []);

  // Tabs closed there (`abas`, or the whole workspace): the screens of them on top go, in one back, so that the
  // history and the screens stay one for one.
  const sai = (computador: string, workspace: string, abas: number[] | null) => {
    const n = quantasSaem(pilhaAgora.current, (t) =>
      t.qual === "aba" && t.computador.id === computador && t.workspace === workspace && (abas === null || abas.includes(t.aba.id)));
    if (n === 0) return;
    tirarAoVoltar.current = n;
    history.go(-n);
  };
  // A tab moved to another workspace, under another number: its screens follow it.
  const segue = (computador: string, de: { workspace: string; aba: number }, para: { workspace: string; aba: number }) =>
    setPilha((p) =>
      p.map((t) =>
        t.qual === "aba" && t.computador.id === computador && t.workspace === de.workspace && t.aba.id === de.aba
          ? { ...t, workspace: para.workspace, aba: { ...t.aba, id: para.aba } }
          : t,
      ),
    );

  // Another pane of the tab on the screen takes the keyboard: the screen stays, with it in front. What was open over
  // the pane that had it (the search bar, the compose box) closes first, as back closes it, its history entry too:
  // on a narrow screen that pane leaves the screen at once, before it could close it itself.
  const foca = (computador: string, painel: number) =>
    void fechaSobrepostaAgora().then(() =>
      setPilha((p) => {
        const topo = p[p.length - 1];
        if (topo.qual !== "aba" || topo.computador.id !== computador || topo.aba.id === painel) return p;
        return [...p.slice(0, -1), { ...topo, aba: { ...topo.aba, id: painel } }];
      }),
    );

  // Where the keyboard has been, to step back and forth through (the palette's Voltar and Avançar): each tab and pane
  // shown, by computer, workspace and number; and the ones gone to last, for the palette's list.
  const historico = useRef(new FocusHistory<string>());
  const [recentes, setRecentes] = useState<string[]>([]);
  const aqui = tela.qual === "aba" ? `${tela.computador.id}\u001f${tela.workspace}\u001f${tela.aba.id}` : null;
  // The tabs' names as last seen, for the launcher's shortcuts to the tabs opened last.
  const nomes = useRef(new Map<string, string>());
  useEffect(() => {
    if (!aqui || tela.qual !== "aba") return;
    historico.current.visit(aqui);
    nomes.current.set(aqui, rotuloDaAba(tela.aba));
    setRecentes((r) => [aqui, ...r.filter((x) => x !== aqui)].slice(0, 50));
  }, [aqui]);
  useEffect(() => {
    if (!recentes.length) return;
    const abas = recentes.slice(0, 4).map((r) => {
      const [computador, workspace, aba] = r.split("\u001f");
      return { computador, workspace, aba: Number(aba), nome: nomes.current.get(r) ?? "" };
    });
    void api.atalhosDoIcone(abas).catch(() => {});
  }, [recentes]);

  // The tab on the screen: news of it is no news while the app is in front.
  const vista = tela.qual === "aba" ? { id: tela.computador.id, workspace: tela.workspace, aba: tela.aba.id } : null;
  useEffect(() => {
    void api.vendo(vista).catch(() => {});
  }, [vista?.id, vista?.workspace, vista?.aba]);

  // A code on the screen carries the one-use key: kept out of screenshots, as a password prompt is.
  const secreta = tela.qual === "parear" || tela.qual === "confere";
  useEffect(() => {
    if (!secreta) return;
    const dono = {};
    void api.protege(dono, true).catch(() => {});
    return () => void api.protege(dono, false).catch(() => {});
  }, [secreta]);

  switch (tela.qual) {
    case "inicio":
      return (
        <Inicio
          abre={(c) => vai({ qual: "computador", computador: c })}
          parear={() => vai({ qual: "parear" })}
          teclas={() => vai({ qual: "teclas" })}
          aparencia={() => vai({ qual: "aparencia" })}
          controle={() => vai({ qual: "controle" })}
        />
      );
    case "teclas":
      return <Teclas volta={volta} />;
    case "controle":
      return (
        <div class="tela">
          <Barra volta={volta} titulo="Controle pelo computador" />
          <main>
            <PainelDoControle />
          </main>
        </div>
      );
    case "aparencia":
      return <Aparencia volta={volta} />;
    case "parear":
      return <Parear volta={volta} confere={(texto, codigo) => troca({ qual: "confere", texto, codigo })} />;
    case "confere":
      return (
        <Confere
          texto={tela.texto}
          codigo={tela.codigo}
          volta={volta}
          pareado={(c) => troca({ qual: "computador", computador: c })}
        />
      );
    case "computador":
    case "aba":
      return (
        <DoComputador
          key={tela.computador.id}
          computador={tela.computador}
          ativa={tela.qual === "aba" ? tela : null}
          responder={resposta?.computador === tela.computador.id ? resposta : null}
          senha={senhaTocada?.computador === tela.computador.id ? senhaTocada : null}
          volta={volta}
          sai={(workspace, abas) => sai(tela.computador.id, workspace, abas)}
          foca={(painel) => foca(tela.computador.id, painel)}
          teclas={() => vai({ qual: "teclas" })}
          aparencia={() => vai({ qual: "aparencia" })}
          recentes={recentes.filter((r) => r.startsWith(`${tela.computador.id}\u001f`)).map((r) => r.slice(tela.computador.id.length + 1))}
          historia={{
            pode: (por, vivo) => historico.current.can(por, aqui, vivo),
            passo: (por, vivo) => (por < 0 ? historico.current.back(aqui, vivo) : historico.current.forward(aqui, vivo)),
          }}
          segue={(de, para) => segue(tela.computador.id, de, para)}
          renomeou={(c) => setPilha((p) => p.map((t) => ("computador" in t && t.computador.id === c.id ? { ...t, computador: c } : t)))}
          gaveta={() => tela.qual === "aba" && vai({ ...tela, gaveta: true })}
          abre={(workspace, aba) => {
            const escolhida = { qual: "aba", computador: tela.computador, workspace, aba } as const;
            if (tela.qual === "computador") vai(escolhida);
            else if (tela.workspace !== workspace || tela.aba.id !== aba.id) {
              if (!tela.gaveta && !temSobreposta()) troca(escolhida);
              else if (trocarAoVoltar.current === null) {
                trocarAoVoltar.current = escolhida;
                volta();
              }
            }
            else if (tela.gaveta) volta();
          }}
        />
      );
  }
}

function Barra({ volta, titulo, sub, children }: {
  volta?: () => void; titulo: string; sub?: string; children?: ComponentChildren;
}) {
  return (
    <header class="barra">
      {volta && (
        <button class="voltar" onClick={volta} aria-label="Voltar">
          ‹
        </button>
      )}
      <div class="titulos">
        <h1>{titulo}</h1>
        {sub && <p>{sub}</p>}
      </div>
      {children}
    </header>
  );
}

function Inicio({ abre, parear, teclas, aparencia, controle }: {
  abre: (c: Computador) => void;
  parear: () => void;
  teclas: () => void;
  aparencia: () => void;
  controle: () => void;
}) {
  const [lista, setLista] = useState<Computador[] | null>(null);
  useEffect(() => {
    void api.computadores().then(setLista);
  }, []);
  return (
    <div class="tela">
      <Barra titulo="Keep" />
      <main>
        <Envios />
        {lista?.length === 0 && (
          <p class="vazio">
            Nenhum computador pareado. No computador, rode <code>keep host parear</code> e escaneie o QR.
          </p>
        )}
        <ul class="lista">
          {lista?.map((c) => (
            <li key={c.id}>
              <button class="linha" onClick={() => abre(c)}>
                <span class="nome">{c.nome}</span>
                <span class="detalhe">
                  {c.usuario}@{c.enderecos[0] ?? "?"}
                </span>
              </button>
            </li>
          ))}
        </ul>
        <button class="principal" onClick={parear}>
          Parear um computador
        </button>
        <button onClick={teclas}>Teclas da barra</button>
        <button onClick={aparencia}>Aparência</button>
        <button onClick={controle}>Controle pelo computador</button>
        <Atualizacao />
        <Avisos />
      </main>
    </div>
  );
}

/** The app's own update: looked up when the screen opens, fetched and handed to Android's installer by the tap. */
function Atualizacao() {
  const [versoes, setVersoes] = useState<{ atual: string; nova: string | null } | null>(null);
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  useEffect(() => {
    void api.atualiza(false).then(setVersoes, () => {});
  }, []);
  const atualiza = async () => {
    setFazendo(true);
    setErro(null);
    try {
      setVersoes(await api.atualiza(true));
    } catch (e) {
      setErro(String(e));
    }
    setFazendo(false);
  };
  return (
    <section class="avisos">
      <button class={versoes?.nova ? "principal" : ""} disabled={fazendo} onClick={atualiza}>
        {fazendo ? "Baixando…" : versoes?.nova ? `Atualizar o Keep para a ${versoes.nova}` : "Atualizar o Keep"}
      </button>
      {versoes && (
        <p class="detalhe" role="status">
          Versão {versoes.atual}
          {versoes.nova ? " neste celular." : ": é a mais nova."}
        </p>
      )}
      {erro && <p class="erro">{erro}</p>}
    </section>
  );
}

/** The notifications of the tabs, on or off: Android's permission is asked when they are turned on. */
function Avisos() {
  const [ligado, setLigado] = useState(avisosLigados());
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  // Looked at again when the app comes back to the front: from Android's setting, the fixed notification off.
  const [fixo, setFixo] = useState(false);
  useEffect(() => {
    const olha = () => {
      if (document.visibilityState === "visible") void api.avisoFixo().then(setFixo, () => setFixo(false));
    };
    olha();
    document.addEventListener("visibilitychange", olha);
    return () => document.removeEventListener("visibilitychange", olha);
  }, [ligado]);
  const alterna = async () => {
    setFazendo(true);
    setErro(null);
    try {
      if (!ligado && !(await api.pedeAvisos())) {
        setErro("O Android não deixou o Keep notificar: libere em Ajustes > Apps > Keep > Notificações.");
      } else {
        await (ligado ? api.vigia(false) : ligaAvisos());
        guarda(AVISOS, ligado ? "0" : "1");
        setLigado(!ligado);
      }
    } catch (e) {
      setErro(String(e));
    }
    setFazendo(false);
  };
  return (
    <section class="avisos">
      <button class="chave" role="switch" aria-checked={ligado} disabled={fazendo} onClick={alterna}>
        <span class="nome">Avisos das abas</span>
        <span class="trilho" aria-hidden="true" />
      </button>
      <p class="detalhe">
        Avisa só quando uma aba pede você (uma pergunta ou uma ação) ou entrega o link ou o arquivo que você pediu.
        Ligado, o celular gasta mais bateria.
      </p>
      {ligado && fixo && (
        <>
          <p class="detalhe">
            O Android ainda mostra o aviso fixo «Avisos das abas ligados». Toque abaixo e desligue a chave: os
            avisos das abas continuam chegando.
          </p>
          <button class="principal" onClick={() => void api.abreAjustes("avisoFixo").catch((e) => setErro(String(e)))}>
            Esconder o aviso fixo
          </button>
        </>
      )}
      {erro && <p class="erro">{erro}</p>}
    </section>
  );
}

/** The keys bar's keys, in its order: names for the special ones (teclas.ts), anything else typed as it is. */
function Teclas({ volta }: { volta: () => void }) {
  const [texto, setTexto] = useState(guardadas());
  const salva = () => {
    guarda(GUARDADAS, texto.trim() || PADRAO);
    volta();
  };
  return (
    <div class="tela">
      <Barra volta={volta} titulo="Teclas da barra" />
      <main>
        <p>
          As teclas que ficam sobre o teclado numa aba, na ordem, separadas por espaço. Nomes: Esc, Tab, Ctrl, Alt, ←,
          ↑, ↓, →, Home, End, PgUp, PgDn, Del, F1 a F12, Joy (o joystick), Colar, Copiar, Compor (uma caixa de
          texto, nas abas sem IA), Buscar (a busca no painel) e Seleção (o modo de cópia). O resto vai como está escrito.
        </p>
        <p class="detalhe">
          Ctrl e Alt valem para a tecla seguinte, da barra ou do teclado. O joystick manda setas enquanto o dedo fica
          longe do meio dele, mais rápido quanto mais longe.
        </p>
        <label class="campo">
          Teclas
          <textarea
            value={texto}
            onInput={(e) => setTexto((e.target as HTMLTextAreaElement).value)}
            rows={3}
            autocomplete="off"
            autocapitalize="off"
            spellcheck={false}
          />
        </label>
        <button class="principal" onClick={salva}>
          Salvar
        </button>
        <button onClick={() => setTexto(PADRAO)}>Voltar ao padrão</button>
      </main>
    </div>
  );
}

/** The terminals' theme (the computers' catalogue, or the phone's light or dark) and the font's size, here. */
function Aparencia({ volta }: { volta: () => void }) {
  const [nomes, setNomes] = useState<string[] | null>(null);
  const [busca, setBusca] = useState("");
  const [tema, setTema] = useState(temaEscolhido());
  const [fonte, setFonte] = useState(fonteAtual());
  const [erro, setErro] = useState<string | null>(null);
  useEffect(() => {
    void nomesDosTemas().then(setNomes, (e) => setErro(`Não li o catálogo de temas: ${String(e)}`));
  }, []);
  const escolhe = (nome: string) => {
    escolheTema(nome);
    setTema(nome);
  };
  const achados = nomes ? filtraTemas(nomes, busca).slice(0, 200) : [];
  return (
    <div class="tela">
      <Barra volta={volta} titulo="Aparência" />
      <main>
        <h2>Tamanho do texto</h2>
        <p class="detalhe" role="status">
          {fonte} px{fonte === FONTE_PADRAO ? " (o padrão)" : ""}. A pinça no terminal também muda.
        </p>
        <span class="botoes">
          <button aria-label="Diminuir o texto" disabled={fonte <= FONTE_MIN} onClick={() => setFonte(mudaFonte(-1))}>
            A−
          </button>
          <button aria-label="Aumentar o texto" disabled={fonte >= FONTE_MAX} onClick={() => setFonte(mudaFonte(1))}>
            A+
          </button>
          <button disabled={fonte === FONTE_PADRAO} onClick={() => setFonte(mudaFonte(0))}>
            Padrão
          </button>
        </span>
        <h2>Tema do terminal</h2>
        <p class="detalhe" role="status">
          {tema ? `Em uso: ${tema}.` : "Em uso: o claro ou o escuro do celular."}
        </p>
        {tema && <button onClick={() => escolhe("")}>Usar o claro ou o escuro do celular</button>}
        <label class="campo">
          Buscar um tema
          <input value={busca} onInput={(e) => setBusca((e.target as HTMLInputElement).value)} autocomplete="off"
            autocapitalize="off" spellcheck={false} enterkeyhint="search" />
        </label>
        {erro && <p class="erro" role="alert">{erro}</p>}
        {nomes === null && !erro && <p class="detalhe">Lendo o catálogo…</p>}
        <ul class="lista temas" aria-label="Temas">
          {achados.map((n) => (
            <li key={n}>
              <button class="linha" aria-current={n === tema ? "true" : undefined} onClick={() => escolhe(n)}>
                <span class="nome">{n}</span>
              </button>
            </li>
          ))}
        </ul>
        {nomes && achados.length === 200 && <p class="detalhe">Mostrando os 200 primeiros; busque para achar outros.</p>}
      </main>
    </div>
  );
}

function Parear({ volta, confere }: { volta: () => void; confere: (texto: string, c: Codigo) => void }) {
  const [texto, setTexto] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const le = async (t: string) => {
    setErro(null);
    try {
      confere(t.trim(), await api.leCodigo(t));
    } catch (e) {
      setErro(String(e));
    }
  };
  const escaneia = async () => {
    try {
      await le(await api.escaneia());
    } catch (e) {
      if (!String(e).includes("cancel")) setErro(String(e));
    }
  };
  return (
    <div class="tela">
      <Barra volta={volta} titulo="Parear um computador" />
      <main>
        <p>
          No computador, rode <code>keep host parear</code>. Ele mostra um QR, que vale uma vez, por 10 minutos.
        </p>
        <button class="principal" onClick={escaneia}>
          Escanear o QR
        </button>
        <label class="campo">
          Ou cole o código que ele mostra embaixo do QR:
          <textarea
            value={texto}
            onInput={(e) => setTexto((e.target as HTMLTextAreaElement).value)}
            rows={4}
            autocomplete="off"
            autocapitalize="off"
            spellcheck={false}
            placeholder="keep-parear:1?…"
          />
        </label>
        <button disabled={!texto.trim()} onClick={() => le(texto)}>
          Continuar
        </button>
        {erro && <p class="erro">{erro}</p>}
      </main>
    </div>
  );
}

/** The fingerprint in groups of four, as it is read aloud or compared by eye. */
function grupos(impressao: string): string {
  const [tipo, resto] = impressao.split(":");
  return `${tipo}:\n${resto.match(/.{1,4}/g)?.join(" ") ?? resto}`;
}

function Confere({
  texto,
  codigo,
  volta,
  pareado,
}: {
  texto: string;
  codigo: Codigo;
  volta: () => void;
  pareado: (c: Computador) => void;
}) {
  const c = codigo.computador;
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  // An sshd that takes only a password takes no code either: the pairing asks for the password there.
  const [pedeSenha, setPedeSenha] = useState(false);
  const [senha, setSenha] = useState("");
  const pareia = async () => {
    setFazendo(true);
    setErro(null);
    try {
      pareado(await api.parear(texto, pedeSenha ? senha : undefined));
    } catch (e) {
      if (api.soSenha(e)) setPedeSenha(true);
      else setErro(String(e));
      setSenha("");
      setFazendo(false);
    }
  };
  return (
    <div class="tela">
      <Barra volta={volta} titulo="Confira o computador" />
      <main>
        <p>
          <strong>{c.nome}</strong> ({c.usuario}@{c.enderecos.join(", ")}
          {c.porta !== 22 ? `, porta ${c.porta}` : ""})
        </p>
        <p>A impressão digital dele tem de ser a mesma que o terminal mostra em “Este computador”:</p>
        <pre class="impressao">{grupos(c.impressao)}</pre>
        <p class="detalhe">Se for diferente, não continue: outro computador pode estar se passando por ele.</p>
        {pedeSenha ? (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void pareia();
            }}
          >
            <p>
              {c.nome} só aceita senha pelo SSH. Digite a senha de <strong>{c.usuario}</strong> nele: o app a guarda
              cifrada por uma chave do Keystore deste aparelho e entra com ela a cada conexão.
            </p>
            <CampoDeSenha valor={senha} muda={setSenha} />
            <button class="principal" type="submit" disabled={fazendo || !senha}>
              {fazendo ? "Pareando…" : "Entrar e parear"}
            </button>
          </form>
        ) : (
          <button class="principal" disabled={fazendo} onClick={pareia}>
            {fazendo ? "Pareando…" : "É a mesma: parear"}
          </button>
        )}
        <button disabled={fazendo} onClick={volta}>
          Cancelar
        </button>
        {erro && <p class="erro">{erro}</p>}
      </main>
    </div>
  );
}

/** A password typed for a computer: no autofill and no saving it elsewhere (the app keeps it, sealed). */
function CampoDeSenha({ valor, muda }: { valor: string; muda: (v: string) => void }) {
  return (
    <label class="campo">
      Senha
      <input
        type="password"
        value={valor}
        onInput={(e) => muda((e.target as HTMLInputElement).value)}
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        autoFocus
      />
    </label>
  );
}

/** The password of a computer paired by its password, once the one kept is refused (it changed there): the core
 *  stops trying the old one, and this is how the connection comes back. Kept out of screenshots, as the pairing is. */
/** The password kept for a computer paired by its password, given again: refused there (changed), or not opened on
 *  this device (`perdida`). */
function NovaSenha({ computador, perdida, entrou }: { computador: Computador; perdida: boolean; entrou: () => void }) {
  const [senha, setSenha] = useState("");
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  useEffect(() => {
    const dono = {};
    void api.protege(dono, true).catch(() => {});
    return () => void api.protege(dono, false).catch(() => {});
  }, []);
  const entra = async () => {
    setFazendo(true);
    setErro(null);
    try {
      await api.novaSenha(computador.id, senha);
      entrou();
    } catch (e) {
      setErro(String(e));
      setSenha("");
      setFazendo(false);
    }
  };
  return (
    <form
      class="nova-senha"
      onSubmit={(e) => {
        e.preventDefault();
        void entra();
      }}
    >
      {perdida ? (
        <p>
          Este aparelho não abriu a senha de <strong>{computador.usuario}</strong> em {computador.nome} que tinha
          guardado. Digite-a de novo.
        </p>
      ) : (
        <p>
          A senha de <strong>{computador.usuario}</strong> em {computador.nome} mudou? Digite a nova; o app não tenta
          mais a antiga, para a conta não ser bloqueada.
        </p>
      )}
      <CampoDeSenha valor={senha} muda={setSenha} />
      <button class="principal" type="submit" disabled={fazendo || !senha}>
        {fazendo ? "Entrando…" : "Entrar"}
      </button>
      {erro && <p class="erro">{erro}</p>}
    </form>
  );
}

/** The computer's name on this phone, changed in place: the one it gave itself stays, and an empty one brings it back. */
function Renomear({ computador, renomeou }: { computador: Computador; renomeou: (c: Computador) => void }) {
  const [nome, setNome] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const campo = useRef<HTMLInputElement>(null);
  const aberto = nome !== null;
  useEffect(() => campo.current?.focus(), [aberto]);
  const fecha = () => {
    setNome(null);
    setErro(null);
  };
  const salva = async () => {
    try {
      renomeou(await api.renomeia(computador.id, nome ?? ""));
      fecha();
    } catch (e) {
      setErro(String(e));
    }
  };
  if (!aberto) {
    return <button onClick={() => setNome(computador.nome)}>Renomear este computador</button>;
  }
  return (
    <form
      class="formulario"
      onSubmit={(e) => {
        e.preventDefault();
        void salva();
      }}
    >
      <label class="campo">
        Nome do computador neste celular
        <input
          ref={campo}
          value={nome}
          onInput={(e) => setNome((e.target as HTMLInputElement).value)}
          maxLength={60}
          placeholder={computador.nome_de_la ?? computador.nome}
          autocomplete="off"
          enterkeyhint="done"
        />
      </label>
      <p class="detalhe">
        Lá nada muda. Vazio, volta a {computador.nome_de_la ?? computador.nome}. Este celular entra nele como{" "}
        {computador.usuario}@{computador.enderecos[0] ?? "?"}.
      </p>
      {erro && <p class="erro" role="alert">{erro}</p>}
      <button class="principal" type="submit">Salvar</button>
      <button type="button" onClick={fecha}>Cancelar</button>
    </form>
  );
}

/** What a tab is called in a list: its name there, else what runs in it. */
function rotulo(a: Aba): string {
  return a.titulo || a.comando || `aba ${a.id}`;
}

/** The "more" mark of a row's or a header's actions. */
function MaisIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true" fill="currentColor">
      <circle cx="4" cy="9" r="1.6" />
      <circle cx="9" cy="9" r="1.6" />
      <circle cx="14" cy="9" r="1.6" />
    </svg>
  );
}

/** The handle a workspace is carried along the list by: two columns of dots. */
function AlcaIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true" fill="currentColor">
      {[4, 9, 14].map((y) => [6.5, 11.5].map((x) => <circle key={`${x},${y}`} cx={x} cy={y} r="1.4" />))}
    </svg>
  );
}

/** The palette's mark: a magnifier, for what is found by typing. */
function PaletaIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.6"
      stroke-linecap="round">
      <circle cx="7.5" cy="7.5" r="5" />
      <path d="m11.5 11.5 4.5 4.5" />
    </svg>
  );
}

/** Each line found that the palette goes to is its own request (terminal.tsx, Revelar). */
let revelacoes = 0;

/** What the list says for a moment at its foot: a close, with the way back, or why nothing came back. Each one is
 *  new (`id`), and starts its own minute: two closes in a row, the second one's. */
type Lembrete = { texto: string; reabrir: boolean; id: number };
let lembretes = 0;
const novoLembrete = (texto: string, reabrir: boolean): Lembrete => ({ texto, reabrir, id: ++lembretes });

function DoComputador({
  computador,
  ativa,
  responder,
  senha,
  volta,
  sai,
  foca,
  segue,
  renomeou,
  teclas,
  aparencia,
  recentes,
  historia,
  gaveta,
  abre,
}: {
  computador: Computador;
  ativa: { workspace: string; aba: Aba; gaveta?: true } | null;
  /** A notification's "Responder" for a tab of this computer. */
  responder: PedidoDeResposta | null;
  /** A use of a password's notification of this computer, tapped. */
  senha: SenhaTocada | null;
  volta: () => void;
  sai: (workspace: string, abas: number[] | null) => void;
  foca: (painel: number) => void;
  segue: (de: { workspace: string; aba: number }, para: { workspace: string; aba: number }) => void;
  renomeou: (c: Computador) => void;
  teclas: () => void;
  aparencia: () => void;
  /** The tabs gone to last on this computer, "workspace␟aba". */
  recentes: string[];
  /** Back and forth through where the keyboard has been: places are "computer␟workspace␟aba". */
  historia: {
    pode: (por: -1 | 1, vivo: (lugar: string) => boolean) => boolean;
    passo: (por: -1 | 1, vivo: (lugar: string) => boolean) => string | null;
  };
  gaveta: () => void;
  abre: (workspace: string, aba: Aba) => void;
}) {
  const [workspaces, setWorkspaces] = useState<Workspace[] | null>(null);
  const [inicio, setInicio] = useState(0);
  const [erro, setErro] = useState<string | null>(null);
  // The workspaces come in the order of the computer's sidebar, the one its memory's queue opens by; where that is the
  // Mac app's, the phone moves them in it (`keep workspace mover`), never in a copy of its own. A move made here shows
  // at once (`indo`) and stays until the computer answers, and moves run there one after the other, as made.
  const [ordemDoApp, setOrdemDoApp] = useState(false);
  const [indo, setIndo] = useState<string[] | null>(null);
  const [arrastando, setArrastando] = useState<Arrastando | null>(null);
  // A tab or pane carried by the handle of its row, and where letting it go takes it (arrasto.ts).
  const [levando, setLevando] = useState<Levando | null>(null);
  const movidas = useRef({ feitas: 0, fila: Promise.resolve() });
  // The order of each workspace's tabs moved on this phone, over the computer's (operacoes.ts, Ordem).
  const chaveOrdem = `keep.ordem.${computador.id}`;
  const [ordem, setOrdem] = useState<Ordem>(() => ordemLida(localStorage.getItem(chaveOrdem), 0));
  useEffect(() => setOrdem(ordemLida(localStorage.getItem(chaveOrdem), inicio)), [inicio]);
  const guardaOrdem = (o: Ordem) => {
    setOrdem(o);
    guarda(chaveOrdem, JSON.stringify(o));
  };
  // The sheet of a tab's, a pane's or a workspace's actions, over everything; back closes it.
  const [folha, setFolha] = useState<Pedido | null>(null);
  const deOnde = useRef<HTMLElement | null>(null);
  // The keyboard back where it was when a sheet or the palette closes, unless what came next took it (the search bar
  // a command of the palette opened).
  const devolveOFoco = () =>
    requestAnimationFrame(() => {
      const agora = document.activeElement;
      if ((!agora || agora === document.body) && deOnde.current?.isConnected) deOnde.current.focus();
    });
  // What is open over the pane (its search bar, the compose box) closes first, as back closes it: the header's
  // buttons stay in reach with it open.
  const abreFolha = (p: Pedido): void => {
    if (temSobreposta()) return void fechaSobrepostaAgora().then(() => !temSobreposta() && abreFolha(p));
    deOnde.current = document.activeElement as HTMLElement | null;
    abreSobreposta(() => {
      setFolha(null);
      devolveOFoco();
    });
    setFolha(p);
  };
  // Whether other computers are paired here: only then does a tab's header say which one it is of.
  const [varios, setVarios] = useState(false);
  useEffect(() => {
    void api.computadores().then((l) => setVarios(l.length > 1), () => {});
  }, []);
  const [lembrete, setLembrete] = useState<Lembrete | null>(null);
  const [pausando, setPausando] = useState(false);
  // The tab paused or resumed (`keep pausar`) as the computer's sidebar asks it; the general tab's button is its
  // workspace's: it pauses all of them, and resumes what the workspace's pause stopped and itself.
  const pausa = async (workspace: string, aba: number, geral: boolean, retomar: boolean) => {
    setPausando(true);
    const pede = (args: string[]) => api.ia(computador.id, args).then((r) => {
      const falha = typeof r.erro === "string" ? r.erro
        : Array.isArray(r.falhas) ? (r.falhas as { erro?: unknown }[]).map((f) => String(f.erro)).join("; ") : "";
      if (falha) throw new Error(falha);
    });
    try {
      if (!geral) await pede([retomar ? "retomar" : "pausar", workspace, String(aba)]);
      else if (!retomar) await pede(["pausar", workspace]);
      else {
        await pede(["retomar", workspace]);
        await pede(["retomar", workspace, String(aba)]);
      }
    } catch (e) {
      setLembrete(novoLembrete(`Não deu para ${retomar ? "retomar" : "pausar"}: ${e instanceof Error ? e.message : String(e)}`, false));
    } finally {
      setPausando(false);
    }
  };
  // The palette, over everything: its list, or the search in all tabs; back closes it.
  const [paleta, setPaleta] = useState<"tudo" | "busca" | null>(null);
  const abrePaleta = (modo: "tudo" | "busca"): void => {
    if (temSobreposta()) return void fechaSobrepostaAgora().then(() => !temSobreposta() && abrePaleta(modo));
    deOnde.current = document.activeElement as HTMLElement | null;
    abreSobreposta(() => {
      setPaleta(null);
      devolveOFoco();
    });
    setPaleta(modo);
  };
  // The folders zoxide knows on the computer (`keep pastas`), asked each time the palette opens: the list is up on the
  // tabs' folders, and grows when they come. A `keep` there of before them has none.
  const [doZoxide, setDoZoxide] = useState<string[]>([]);
  useEffect(() => {
    if (paleta !== "tudo") return;
    let vivo = true;
    api.pastas(computador.id).then((p) => vivo && setDoZoxide(p), () => {});
    return () => {
      vivo = false;
    };
  }, [paleta]);
  // The files of a tab's conversation, in a sheet over everything; back closes it.
  // A path tapped in a tab opens it on that file or folder, as one of the conversation's.
  const [arquivosDe, setArquivosDe] = useState<{ workspace: string; aba: number; inicial?: api.ArquivoDaConversa } | null>(null);
  const abreArquivos = (workspace: string, aba: number, inicial?: api.ArquivoDaConversa): void => {
    if (temSobreposta()) return void fechaSobrepostaAgora().then(() => !temSobreposta() && abreArquivos(workspace, aba, inicial));
    deOnde.current = document.activeElement as HTMLElement | null;
    abreSobreposta(() => {
      setArquivosDe(null);
      devolveOFoco();
    });
    setArquivosDe({ workspace, aba, inicial });
  };
  // A question answered without opening its tab (folhaDaResposta.tsx): from the list's "Responder", or from a
  // notification's; over everything, back closes it.
  const [respondeEm, setRespondeEm] = useState<{ workspace: string; aba: number; nome: string } | null>(null);
  const abreResposta = (workspace: string, aba: number, nome: string): void => {
    if (temSobreposta()) return void fechaSobrepostaAgora().then(() => !temSobreposta() && abreResposta(workspace, aba, nome));
    deOnde.current = document.activeElement as HTMLElement | null;
    abreSobreposta(() => {
      setRespondeEm(null);
      devolveOFoco();
    });
    setRespondeEm({ workspace, aba, nome });
  };
  useEffect(() => {
    if (!responder || responder.id <= pedidoAtendido) return;
    pedidoAtendido = responder.id;
    abreResposta(responder.workspace, responder.aba, responder.nome);
  }, [responder?.id]);
  // The uses of a kept password waiting there (folhaDaSenha.tsx): the oldest asked over everything, as the computer's
  // window asks it, until answered here or there or out of time. One put aside (back, or a tap beside it) waits for
  // its notification to be tapped, and the next one is asked.
  const [senhas, setSenhas] = useState<api.PedidoDeSenha[]>([]);
  const [deLado, setDeLado] = useState<string[]>([]);
  const [pedindo, setPedindo] = useState<api.PedidoDeSenha | null>(null);
  const abreSenha = (p: api.PedidoDeSenha): void => {
    // Something else over the screen: asked once it closes (the next reading), the notification meanwhile.
    if (temSobreposta()) return;
    deOnde.current = document.activeElement as HTMLElement | null;
    abreSobreposta(() => {
      setDeLado((d) => [...d, p.id]);
      setPedindo(null);
      devolveOFoco();
    });
    setPedindo(p);
  };
  useEffect(() => {
    if (pedindo && !senhas.some((s) => s.id === pedindo.id)) return void fechaSobrepostaAgora();
    const proximo = senhas.find((s) => !deLado.includes(s.id));
    if (!pedindo && proximo) abreSenha(proximo);
  }, [senhas, pedindo?.id, deLado]);
  const decide = async (pedido: string, decisao: api.DecisaoDeSenha) => {
    try {
      await api.decideSenha(computador.id, pedido, decisao);
      setSenhas((s) => s.filter((x) => x.id !== pedido));
      const dito = { uma: "Permitido uma vez.", "15min": "Permitido por 15 min nesta aba.", negar: "Negado: o comando não roda." };
      setLembrete(novoLembrete(dito[decisao], false));
    } catch (e) {
      setLembrete(novoLembrete(`A resposta não valeu: ${e instanceof Error ? e.message : String(e)}`, false));
    }
    void recarrega.current();
  };
  // Its notification tapped: an answer on it goes at once; the notification itself asks again.
  useEffect(() => {
    if (!senha || senha.id <= senhaAtendida) return;
    senhaAtendida = senha.id;
    if (senha.decisao) void decide(senha.pedido, senha.decisao);
    else setDeLado((d) => d.filter((x) => x !== senha.pedido));
  }, [senha?.id]);
  const abaDaSenha = (p: api.PedidoDeSenha): string | null => {
    if (p.aba === null) return null;
    const w = workspaces?.find((x) => x.nome === p.workspace);
    const a = w?.abas.find((x) => x.id === p.aba);
    return a ? comNumero(a.id, rotulo(a), a.id === w?.geral) : `${p.workspace ?? ""} ${p.aba}`.trim();
  };
  const abreArquivosAgora = useRef(abreArquivos);
  abreArquivosAgora.current = abreArquivos;
  useEffect(() => {
    const tocou = (e: Event) => {
      const d = (e as CustomEvent<{ computador: string; workspace: string; aba: number; caminho: string; pasta: boolean }>).detail;
      if (d?.computador === computador.id) abreArquivosAgora.current(d.workspace, d.aba, arquivoDoCaminho(d.caminho, d.pasta));
    };
    window.addEventListener(ABRIR_CAMINHO, tocou);
    return () => window.removeEventListener(ABRIR_CAMINHO, tocou);
  }, [computador.id]);
  // The computer's own sheets (the AI's passwords and e-mail accounts, its devices and servers), over everything;
  // back closes it.
  const [folhaDeLa, setFolhaDeLa] = useState<"senhas" | "email" | "aparelhos" | null>(null);
  const abreFolhaDeLa = (qual: "senhas" | "email" | "aparelhos"): void => {
    if (temSobreposta()) return void fechaSobrepostaAgora().then(() => !temSobreposta() && abreFolhaDeLa(qual));
    deOnde.current = document.activeElement as HTMLElement | null;
    abreSobreposta(() => {
      setFolhaDeLa(null);
      devolveOFoco();
    });
    setFolhaDeLa(qual);
  };
  // A line found by the search in all tabs, to show once its tab is on the screen.
  const [revelar, setRevelar] = useState<{ workspace: string; aba: number; linha: Revelar } | null>(null);
  // One that its pane never showed (the tab ended, the attach failed) goes when the screen goes elsewhere: it is not
  // shown later, when that tab is opened for something else.
  useEffect(() => {
    if (revelar && (ativa?.workspace !== revelar.workspace || ativa.aba.id !== revelar.aba)) setRevelar(null);
  }, [ativa?.workspace, ativa?.aba.id]);
  const [esquecendo, setEsquecendo] = useState(false);
  const chaveRecolhidos = `keep.workspaces.recolhidos.${computador.id}`;
  const [recolhidos, setRecolhidos] = useState<Set<string>>(() => {
    try {
      const salvos: unknown = JSON.parse(localStorage.getItem(chaveRecolhidos) ?? "[]");
      if (Array.isArray(salvos)) return new Set(salvos.filter((nome) => typeof nome === "string"));
    } catch {}
    return new Set();
  });
  const dobra = (nome: string) => {
    const novos = new Set(recolhidos);
    if (!novos.delete(nome)) novos.add(nome);
    setRecolhidos(novos);
    guarda(chaveRecolhidos, JSON.stringify([...novos]));
  };
  const [compacto, setCompacto] = useState(() => matchMedia(COMPACT).matches);
  const modo = sidebarMode(compacto, ativa !== null, ativa?.gaveta === true);
  const sobreposta = modo === "drawer";
  const fechar = useRef<HTMLButtonElement>(null);
  const mostrar = useRef<HTMLButtonElement>(null);
  const tinhaGaveta = useRef(false);
  useEffect(() => {
    const media = matchMedia(COMPACT);
    const muda = () => setCompacto(media.matches);
    media.addEventListener("change", muda);
    muda();
    return () => media.removeEventListener("change", muda);
  }, []);
  useEffect(() => {
    if (!compacto && ativa?.gaveta) volta();
  }, [compacto, ativa?.gaveta, volta]);
  // Keep the keyboard out of the xterm while looking for a tab, without taking the session off the screen tree.
  useLayoutEffect(() => {
    if (sobreposta) fechar.current?.focus();
    else if (tinhaGaveta.current) mostrar.current?.focus();
    tinhaGaveta.current = sobreposta;
  }, [sobreposta]);
  useEffect(() => {
    if (!sobreposta && !folha && !paleta && !arquivosDe && !folhaDeLa) return;
    // One back closes what is on top: the sheet first, then the drawer.
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") volta();
    };
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [sobreposta, folha !== null, paleta !== null, arquivosDe !== null, folhaDeLa !== null, volta]);
  // Asked again every few seconds while on the screen, so that what each tab is doing shows as it changes; what came
  // last stays while an answer fails. A change made from here asks at once (`recarrega`).
  const recarrega = useRef<() => Promise<void>>(async () => {});
  // The tab open here, which a turn over does not light (marcaNaoVistas).
  const aberta = useRef<string | null>(null);
  aberta.current = ativa ? `${ativa.workspace}␟${ativa.aba.id}` : null;
  useEffect(() => {
    let vivo = true;
    let proxima: number | undefined;
    let pedido = 0;
    const le = async () => {
      const meu = ++pedido;
      try {
        const lida = await api.abas(computador.id);
        // An answer to an older question, overtaken by one asked since: the newer stands.
        if (!vivo || meu !== pedido) return;
        const chave = `keep.vistas.${computador.id}`;
        let vistas: Vistas = { antes: {}, naoVistas: [] };
        try {
          vistas = { ...vistas, ...JSON.parse(localStorage.getItem(chave) ?? "{}") };
        } catch {}
        const marcadas = marcaNaoVistas(lida.workspaces, vistas, aberta.current);
        // Asked every few seconds: to the file only when it changed.
        const novas = JSON.stringify(marcadas.vistas);
        if (novas !== localStorage.getItem(chave)) guarda(chave, novas);
        setWorkspaces(marcadas.workspaces);
        setInicio(lida.inicio);
        setOrdemDoApp(lida.ordemDoApp);
        setSenhas(lida.senhas ?? []);
        setErro(null);
      } catch (e) {
        if (vivo && meu === pedido) setErro(String(e));
      }
    };
    const carrega = async () => {
      if (document.visibilityState === "visible") await le();
      if (vivo) proxima = window.setTimeout(carrega, ATUALIZA_MS);
    };
    recarrega.current = le;
    void carrega();
    return () => {
      vivo = false;
      clearTimeout(proxima);
      recarrega.current = async () => {};
    };
  }, [computador.id]);

  const mostrados = workspaces && (indo ? naOrdem(workspaces, (w) => w.nome, indo) : workspaces);
  const moveWorkspace = (nome: string, antes: string | null) => {
    const minha = ++movidas.current.feitas;
    setIndo(antesDe((mostrados ?? []).map((w) => w.nome), nome, antes));
    movidas.current.fila = movidas.current.fila.then(async () => {
      try {
        await api.moveWorkspace(computador.id, nome, antes);
        await recarrega.current();
      } catch (e) {
        setLembrete(novoLembrete(String(e), false));
      } finally {
        if (movidas.current.feitas === minha) setIndo(null);
      }
    });
  };

  // A tab or pane let go where the finger took it: the sheet's Mover, Juntar or Soltar, with the list left open. The
  // screen follows a tab that went to another workspace. A tab let go among its own changes place in the phone's list,
  // as the sheet's Subir and Descer.
  const soltaAba = async (workspace: string, aba: number, destino: DoArrasto) => {
    if ("poe" in destino) {
      const w = workspaces?.find((x) => x.nome === workspace);
      if (w) {
        const raizes = raizesNaOrdem(w.abas, w.geral, ordem.abas[workspace]);
        guardaOrdem({ ...ordem, abas: { ...ordem.abas, [workspace]: posta(raizes, aba, destino.poe, destino.depois) } });
      }
      return;
    }
    try {
      const r = await api.moveAba(computador.id, workspace, aba, destino);
      if ("para" in destino) segue({ workspace, aba }, { workspace: r.workspace, aba: r.aba });
    } catch (e) {
      setLembrete(novoLembrete(String(e), false));
    }
    void recarrega.current();
  };

  // What a change in the sheet came to: the sheet closes, the screen moves when it must, and the list is asked again.
  const feito = async (r: Resultado) => {
    await fechaSobrepostaAgora();
    switch (r.tipo) {
      case "abrir":
        // The list first: a screen for a pane it does not know yet would be drawn alone, then again whole.
        await recarrega.current();
        abre(r.workspace, abaDoAviso(r.aba, r.nome));
        break;
      case "fechou":
        sai(r.workspace, r.abas);
        setLembrete(novoLembrete(r.texto, true));
        break;
      case "moveu":
        segue(r.de, r.para);
        break;
      case "arquivos":
        abreArquivos(r.workspace, r.aba);
        return;
    }
    void recarrega.current();
  };
  // The tabs closed last there, back where they were, and on the screen. One request at a time: the buttons are off
  // until the computer answers.
  const [reabrindo, setReabrindo] = useState(false);
  // Made once, it opens the tab by the way to open one that stands when it answers, not the one of when it was made.
  const abreAgora = useRef(abre);
  abreAgora.current = abre;
  const reabre = useMemo(() => umDeCadaVez(async () => {
    setReabrindo(true);
    try {
      const volta = await api.reabre(computador.id);
      if (!volta) {
        setLembrete(novoLembrete("Nenhuma aba fechada para reabrir: passado um minuto, o computador as encerra.", false));
        return;
      }
      setLembrete(null);
      await recarrega.current();
      abreAgora.current(volta.workspace, abaDoAviso(volta.abas[0], ""));
    } catch (e) {
      setLembrete(novoLembrete(String(e), false));
    } finally {
      setReabrindo(false);
    }
  }), [computador.id]);
  const esquece = async () => {
    if (!esquecendo) return setEsquecendo(true);
    try {
      await api.esquecer(computador.id);
      volta();
    } catch (e) {
      setErro(String(e));
    }
  };
  // Whether a place of the focus history is still there: one of this computer's live tabs.
  const vivo = (lugar: string) => {
    const [id, workspace, aba] = lugar.split("\u001f");
    return id === computador.id && !!workspaces?.some((w) => w.nome === workspace && w.abas.some((a) => a.id === Number(aba) && !a.acabou));
  };
  const vaiAoLugar = (lugar: string | null) => {
    if (!lugar) return setLembrete(novoLembrete("Não há para onde ir.", false));
    const [, workspace, aba] = lugar.split("\u001f");
    const conhecida = workspaces?.find((w) => w.nome === workspace)?.abas.find((a) => a.id === Number(aba));
    abre(workspace, conhecida ?? abaDoAviso(Number(aba), ""));
  };
  // What the palette's commands do: the same as the sheet's and the list's, on the pane with the keyboard.
  const doComando = async (c: Comando) => {
    const naTela = ativa && { workspace: ativa.workspace, aba: ativa.aba.id };
    const doWorkspace = naTela && workspaces?.find((w) => w.nome === naTela.workspace);
    const painel = naTela && doWorkspace?.abas.find((a) => a.id === naTela.aba);
    try {
      switch (c) {
        case "buscar-no-painel":
          return void window.dispatchEvent(new Event(BUSCAR_NO_PAINEL));
        case "modo-de-copia":
          return void window.dispatchEvent(new Event(MODO_DE_COPIA));
        case "arquivos":
          return naTela ? abreArquivos(naTela.workspace, naTela.aba) : undefined;
        case "senhas":
        case "email":
        case "aparelhos":
          return abreFolhaDeLa(c);
        case "buscar-em-todas":
          return abrePaleta("busca");
        case "reabrir":
          return void reabre();
        case "novo-workspace":
          return abreFolha({ tipo: "novo-workspace" });
        case "teclas":
          return teclas();
        case "aparencia":
          return aparencia();
        case "voltar":
        case "avancar":
          return vaiAoLugar(historia.passo(c === "voltar" ? -1 : 1, vivo));
      }
      if (!naTela) return;
      switch (c) {
        case "renomear":
        case "fechar":
          return abreFolha({ tipo: "aba", workspace: naTela.workspace, aba: naTela.aba, passo: c === "renomear" ? "nome" : "fechar" });
        case "dividir-direita":
        case "dividir-abaixo": {
          // A keyboard's shortcut, with splitting off on the phone.
          if (!PAINEIS_NO_APK) return;
          const r = await api.divide(computador.id, naTela.workspace, naTela.aba, c === "dividir-direita" ? "direita" : "abaixo");
          await recarrega.current();
          abre(naTela.workspace, abaDoAviso(r.aba, ""));
          break;
        }
        case "nova-aba": {
          const r = await api.novaAba(computador.id, naTela.workspace, pastaDaNova(doWorkspace?.abas ?? [], naTela.aba));
          await recarrega.current();
          abre(r.workspace, abaDoAviso(r.aba, ""));
          break;
        }
        case "flutuar":
        case "guardar":
        case "voltar-a-divisao":
          await api.flutua(computador.id, naTela.workspace, naTela.aba,
            c === "flutuar" ? "mostrado" : c === "guardar" ? "guardado" : "nao", painel?.flutua?.quadro);
          break;
      }
      void recarrega.current();
    } catch (e) {
      setLembrete(novoLembrete(String(e), false));
    }
  };
  // A keyboard plugged into the phone: its keys before the terminal's (atalhos.ts). The float's key floats the pane,
  // or puts a floating one back in the split, as on the computer.
  const peloTeclado = useRef<(e: KeyboardEvent) => void>(() => {});
  peloTeclado.current = (e: KeyboardEvent) => {
    const a = atalhoDe(e);
    if (!a) return;
    e.preventDefault();
    e.stopPropagation();
    if (a === "paleta") return abrePaleta("tudo");
    if (a === "fonte-maior" || a === "fonte-menor") return void mudaFonte(a === "fonte-maior" ? 1 : -1);
    const flutuando = ativa && workspaces?.find((w) => w.nome === ativa.workspace)?.abas.find((x) => x.id === ativa.aba.id)?.flutua;
    void doComando(a === "flutuar" && flutuando ? "voltar-a-divisao" : a);
  };
  useEffect(() => {
    const aperta = (e: KeyboardEvent) => peloTeclado.current(e);
    window.addEventListener("keydown", aperta, true);
    return () => window.removeEventListener("keydown", aperta, true);
  }, []);
  const escolheNaPaleta = async (e: Escolha) => {
    // A command that opens the search in all tabs keeps the palette, in its other mode.
    if (e.tipo === "comando" && e.comando === "buscar-em-todas") return setPaleta("busca");
    await fechaSobrepostaAgora();
    switch (e.tipo) {
      case "aba":
        return abre(e.workspace, abaDoAviso(e.aba, e.rotulo));
      case "pasta":
        try {
          const r = await api.novaAba(computador.id, e.workspace, e.pasta);
          await recarrega.current();
          abre(r.workspace, abaDoAviso(r.aba, ""));
        } catch (erro) {
          setLembrete(novoLembrete(String(erro), false));
        }
        return;
      case "achado": {
        const { workspace, aba, texto, linha, total, inicio, tamanho } = e.achado;
        setRevelar({ workspace, aba, linha: { id: ++revelacoes, texto, linha, total, trecho: [inicio, inicio + tamanho] } });
        return abre(workspace, abaDoAviso(aba, e.rotulo));
      }
      case "comando":
        return void doComando(e.comando);
    }
  };
  const botaoDaPaleta = (
    <button class="mais" aria-label="Paleta: comandos, abas e busca" aria-haspopup="dialog" onClick={() => abrePaleta("tudo")}>
      <PaletaIcon />
    </button>
  );

  const lista = (
    <SidebarFrame
      id="workspaces"
      moving={arrastando !== null}
      inert={folha !== null || paleta !== null || arquivosDe !== null || folhaDeLa !== null}
      header={
        <Barra volta={sobreposta ? undefined : volta} titulo={computador.nome}>
          {!ativa && botaoDaPaleta}
          {sobreposta && (
            <button class="painel-abas" ref={fechar} aria-label="Fechar o painel de abas" onClick={volta}>
              <SidebarIcon />
            </button>
          )}
        </Barra>
      }
    >
      {!ativa && <Envios />}
      {erro && <p class="erro" role="status">{erro}</p>}
      {erro && computador.senha && (api.senhaRecusada(erro) || api.senhaPerdida(erro)) && (
        <NovaSenha
          computador={computador}
          perdida={api.senhaPerdida(erro)}
          entrou={() => {
            setErro(null);
            void recarrega.current();
          }}
        />
      )}
      {/* Each address is given seconds before the next: the wait is said, not left blank. */}
      {!workspaces && !erro && <p class="detalhe" role="status">Conectando a {computador.nome}…</p>}
      {workspaces?.length === 0 && <p class="vazio">Nenhum workspace aberto em {computador.nome}.</p>}
      {mostrados?.map((w, i) => {
        const fechado = recolhidos.has(w.nome);
        const id = `abas-${encodeURIComponent(w.nome)}`;
        const nome = rotuloDoWorkspace(w);
        const { geral, outras } = abasDoWorkspace(w.abas, w.geral);
        // What letting a tab or pane of this workspace go does, as the list calls the tabs and workspaces.
        const dica = (d: DoArrasto | null) =>
          dicaDoArrasto(
            d,
            (aba) => {
              const a = w.abas.find((x) => x.id === aba);
              return !a ? `aba ${aba}` : a.id === geral?.id ? nome : comNumero(a.id, rotulo(a), false);
            },
            (outro) => {
              const x = mostrados.find((y) => y.nome === outro);
              return x ? rotuloDoWorkspace(x) : outro;
            },
          );
        // The side of the tab `aba` of this workspace the one carried would go to, if beside it, or before or after it
        // (the general tab's header, for the top).
        const ladoJunto = (aba: number) => {
          const d = levando?.workspace === w.nome ? levando.destino : null;
          if (d && "junto" in d) return d.junto === aba ? d.direcao : undefined;
          if (d && "poe" in d) return (d.poe ?? geral?.id) === aba ? (d.poe === null || d.depois ? "depois" : "antes") : undefined;
          return undefined;
        };
        const atual = ativa?.workspace === w.nome && (fechado || ativa.aba.id === geral?.id);
        // The general tab stands in the header: its panes come first under it, then each tab with its panes.
        const linhas = emArvore(w.abas, geral ? [geral.id, ...(ordem.abas[w.nome] ?? [])] : ordem.abas[w.nome])
          .filter(({ aba }) => aba !== geral);
        // The whole workspace on its header, as the Mac's sidebar has it: its name in the general tab's colour, and a
        // dot for each of the others at work or waiting, in its colour, in the list's order. In words, what calls
        // loudest of all its tabs, only to a screen reader (pedido de 15/12/2026).
        const estado = estadoDoWorkspace(geral, outras);
        const nomeEEstado = estado ? `${nome}, ${estado}` : nome;
        const comPontinho = linhas.map(({ aba }) => aba).filter(temPontinho);
        const pontinhos = comPontinho.length > 0 && (
          <span class="pontinhos" aria-hidden="true">
            {comPontinho.map((a) => <span key={a.id} class={`pontinho ${tinta(a) ?? "ocupado"}`} />)}
          </span>
        );
        const seta = (
          <SidebarDisclosure class={geral ? "dobra-workspace" : "dobra-workspace sem-geral"}
            expanded={!fechado} controls={id} current={!geral && atual}
            label={geral ? `${fechado ? "Mostrar" : "Recolher"} as abas de ${nome}` : nomeEEstado}
            onToggle={() => dobra(w.nome)}>
            {!geral && <span class="nome">{nome}</span>}
            {!geral && pontinhos}
          </SidebarDisclosure>
        );
        // Carried by the finger along the list; the keyboard and the screen reader move it by the sheet's "Subir na
        // lista" and "Descer na lista".
        const maisDoWorkspace = (
          <>
            <button class="mais" aria-label={`Ações do workspace ${nome}`} aria-haspopup="dialog"
              onClick={() => abreFolha({ tipo: "workspace", workspace: w.nome })}>
              <MaisIcon />
            </button>
            {ordemDoApp && mostrados.length > 1 && (
              <span class="alca" aria-hidden="true"
                onPointerDown={(e) => arrastaWorkspace(e, w.nome, mostrados.map((x) => x.nome), setArrastando, moveWorkspace)}>
                <AlcaIcon />
              </span>
            )}
          </>
        );
        const desliza = arrastando?.desliza[i];
        return (
          <section key={w.nome} data-workspace={w.nome}
            class={["workspace", arrastando?.nome === w.nome && "levado",
              levando?.destino && "para" in levando.destino && levando.destino.para === w.nome && "alvo"].filter(Boolean).join(" ")}
            style={desliza ? { transform: `translateY(${desliza}px)` } : undefined}>
            {geral ? (
              <div class={ladoJunto(geral.id) ? "cabecalho-workspace alvo" : "cabecalho-workspace"} data-geral={geral.id}
                data-lado={ladoJunto(geral.id)}>
                <h2>
                  <button class="geral-workspace" aria-label={nomeEEstado} aria-current={atual ? "true" : undefined}
                    disabled={geral.acabou} onClick={() => abre(w.nome, { ...geral, titulo: nome })}>
                    <span class={`nome ${corDoNome(geral) ?? ""}`}>{nome}</span>
                    {pontinhos}
                  </button>
                </h2>
                {linhas.length > 0 && seta}
                {!geral.acabou && geral.nivel === "bloqueado" && (
                  <button class="responder" aria-label={`Responder a ${nome}`} aria-haspopup="dialog"
                    onClick={() => abreResposta(w.nome, geral.id, nome)}>
                    Responder
                  </button>
                )}
                {maisDoWorkspace}
              </div>
            ) : (
              <div class="cabecalho-workspace">
                <h2>{seta}</h2>
                {maisDoWorkspace}
              </div>
            )}
            <ul class="lista" id={id} hidden={fechado}>
              {linhas.map(({ aba: a, nivel }) => (
                <li key={a.id} data-aba={a.id} data-lado={ladoJunto(a.id)}
                  class={[nivel > 0 && "painel", levando?.workspace === w.nome && levando.aba === a.id && "levada",
                    ladoJunto(a.id) && "alvo"].filter(Boolean).join(" ")}
                  style={nivel > 1 ? { paddingInlineStart: `${nivel * 24}px` } : undefined}>
                  <div class="linha-com-acoes"
                    onContextMenu={(e) => {
                      e.preventDefault();
                      abreFolha({ tipo: "aba", workspace: w.nome, aba: a.id });
                    }}>
                    <button class="linha" aria-current={ativa?.workspace === w.nome && ativa.aba.id === a.id ? "true" : undefined}
                      disabled={a.acabou} onClick={() => abre(w.nome, a)}>
                      <span class={ponto(a)} role="img" aria-label={estadoDaAba(a)} aria-hidden={estadoDaAba(a) ? undefined : "true"} />
                      <span class={`nome ${corDoNome(a) ?? ""}`}>{comNumero(a.id, rotulo(a), a.id === w.geral)}</span>
                      {(a.flutua || detalhe(a)) && (
                        <span class="detalhe">
                          {a.flutua && <span class="flutua">{a.flutua.modo === "mostrado" ? "flutua" : "guardado"}</span>}
                          {detalhe(a) === a.pasta ? <span role="img" aria-label={a.pasta}>{nomeDaPasta(a.pasta)}</span> : detalhe(a)}
                        </span>
                      )}
                    </button>
                    {aceitaResposta(a) && (
                      <button class="responder" aria-label={`Responder a ${rotulo(a)}`} aria-haspopup="dialog"
                        onClick={() => abreResposta(w.nome, a.id, rotulo(a))}>
                        Responder
                      </button>
                    )}
                    <button class="mais" aria-label={`Ações de ${rotulo(a)}`} aria-haspopup="dialog"
                      onClick={() => abreFolha({ tipo: "aba", workspace: w.nome, aba: a.id })}>
                      <MaisIcon />
                    </button>
                    {/* Carried by the finger to another workspace, to another place among its workspace's tabs, or out
                        of its split; the keyboard and the screen reader do the same by the sheet's Mover, Subir and
                        Descer, and Soltar. A finger held on it before it moves is a drag about to start, not the row's
                        long press. */}
                    {!a.acabou && (
                      <span class="alca" aria-hidden="true"
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                        }}
                        onPointerDown={(e) => arrastaAba(e, w.nome, a, w.abas, setLevando, (d) => void soltaAba(w.nome, a.id, d), dica)}>
                        <AlcaIcon />
                      </span>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
      {workspaces && (
        <div class="pe-da-lista">
          <button onClick={() => abreFolha({ tipo: "novo-workspace" })} aria-haspopup="dialog">
            Novo workspace
          </button>
          <button disabled={reabrindo} onClick={() => void reabre()}>Reabrir a aba fechada</button>
        </div>
      )}
      {workspaces && <Rodape computador={computador.id} />}
      {!ativa && (
        <div class="pe-da-lista">
          <Renomear computador={computador} renomeou={renomeou} />
          <button class="perigo" onClick={esquece}>
            {esquecendo ? "Toque de novo para esquecer" : "Esquecer este computador"}
          </button>
          {esquecendo && (
            <p class="detalhe">
              Isto apaga o computador deste aparelho. Para que ele deixe de aceitar este aparelho, tire do
              ~/.ssh/authorized_keys dele a linha que termina em keep-aparelho.
            </p>
          )}
        </div>
      )}
    </SidebarFrame>
  );
  // The tab on the screen as the list knows it now: a name given there shows at once.
  const viva = ativa && (workspaces?.find((w) => w.nome === ativa.workspace)?.abas.find((a) => a.id === ativa.aba.id) ?? ativa.aba);
  const doAtivo = ativa && workspaces?.find((w) => w.nome === ativa.workspace);
  return (
    <Frame
      class="android"
      sidebar={lista}
      sidebarMode={modo}
      drawer={sobreposta || folha !== null || paleta !== null || arquivosDe !== null || folhaDeLa !== null}
      header={
        <Barra volta={compacto && ativa ? volta : undefined}
          titulo={ativa && viva ? (viva.id === doAtivo?.geral ? rotuloDoWorkspace(doAtivo) : comNumero(viva.id, rotulo(viva), false)) : "Keep"}
          sub={ativa && viva ? subDaAba(doAtivo ? rotuloDoWorkspace(doAtivo) : ativa.workspace,
            viva.id === doAtivo?.geral ? null : rotulo(viva), varios ? computador.nome : null) : undefined}>
          {ativa && botaoDaPaleta}
          {ativa && viva && (
            <button class={viva.pausada ? "mais pausa pausada" : "mais pausa"} disabled={pausando} aria-pressed={!!viva.pausada}
              aria-label={viva.id === doAtivo?.geral
                ? (viva.pausada ? "Retomar o workspace" : "Pausar o workspace")
                : (viva.pausada ? "Retomar esta aba" : "Pausar esta aba")}
              onClick={() => void pausa(ativa.workspace, viva.id, viva.id === doAtivo?.geral, !!viva.pausada)}>
              {viva.pausada ? "▶" : "Ⅱ"}
            </button>
          )}
          {ativa && (
            <button class="mais acoes-da-aba" aria-label="Ações desta aba" aria-haspopup="dialog"
              onClick={() => abreFolha({ tipo: "aba", workspace: ativa.workspace, aba: ativa.aba.id })}>
              <MaisIcon />
            </button>
          )}
          {compacto && ativa && (
            <button class="painel-abas abre-gaveta" ref={mostrar} aria-label="Mostrar o painel de abas"
              aria-controls="workspaces" aria-expanded={sobreposta} onClick={gaveta}>
              <SidebarIcon />
            </button>
          )}
        </Barra>
      }
      // The tab drawn once the list has answered (or failed): one opened before it, by a notification, would be drawn
      // alone and then again with its panes, its terminal attached twice.
      terminal={ativa ? (workspaces === null && erro === null ? <p class="vazio" role="status">Abrindo a aba…</p> : (
        <VistaDaAba
          // One view per tab: another pane of it taking the keyboard keeps the view, and wide, every terminal of it
          // as it is (on a phone, only the pane with the keyboard has one).
          key={JSON.stringify([ativa.workspace, doAtivo ? raiz(doAtivo.abas.filter((a) => !a.acabou), ativa.aba.id) : ativa.aba.id])}
          computador={computador.id}
          nomeDoComputador={computador.nome}
          workspace={ativa.workspace}
          doWorkspace={doAtivo?.abas ?? null}
          geral={doAtivo?.geral ?? null}
          focado={ativa.aba.id}
          foca={foca}
          mudou={() => recarrega.current()}
          avisa={(texto) => setLembrete(novoLembrete(texto, false))}
          responde={(a) => abreResposta(ativa.workspace, a.id, rotulo(a))}
          teclas={lidas(guardadas())}
          visivel={!sobreposta}
          largo={!compacto}
          rotulo={rotulo}
          revelar={revelar && revelar.workspace === ativa.workspace ? { aba: revelar.aba, linha: revelar.linha } : null}
          revelou={(id) => setRevelar((r) => (r?.linha.id === id ? null : r))}
        />
      )) : <p class="vazio">Escolha uma aba na barra lateral.</p>}
      overlays={
        <>
          {sobreposta && <div class="sombra-gaveta" aria-hidden="true" onClick={volta} />}
          {folha && mostrados && (
            <FolhaDeTrabalho
              computador={computador}
              workspaces={mostrados}
              pedido={folha}
              naTela={ativa && { workspace: ativa.workspace, aba: ativa.aba.id }}
              ordem={ordem}
              guardaOrdem={guardaOrdem}
              ordemDoApp={ordemDoApp}
              moveWorkspace={moveWorkspace}
              fecha={volta}
              feito={(r) => void feito(r)}
            />
          )}
          {paleta && (
            <Paleta
              // Each mode its own: what was typed to find "Buscar em todas as abas" is not searched for.
              key={paleta}
              computador={computador.id}
              modo={paleta}
              itens={[
                ...comandos(
                  viva ?? null,
                  !!(viva && doAtivo && (abaDesenhada(doAtivo.abas, viva.id)?.todos.filter((a) => !a.flutua).length ?? 0) >= 2),
                  historia.pode(-1, vivo),
                  historia.pode(1, vivo),
                ),
                // Before the list came (or with it failing), the commands alone.
                ...abasDaPaleta(workspaces ?? [], recentes),
                ...pastas(workspaces ?? [], doZoxide),
              ]}
              nomeDaAba={(workspace, aba) => {
                const w = workspaces?.find((x) => x.nome === workspace);
                const a = w?.abas.find((x) => x.id === aba);
                return { onde: w ? rotuloDoWorkspace(w) : workspace, rotulo: a ? rotulo(a) : `aba ${aba}`, geral: aba === w?.geral };
              }}
              escolhe={(e) => void escolheNaPaleta(e)}
              fecha={volta}
            />
          )}
          {arquivosDe && (
            <FolhaDeArquivos
              key={arquivosDe.inicial?.caminho ?? ""}
              inicial={arquivosDe.inicial}
              computador={computador.id}
              nomeDoComputador={computador.nome}
              workspace={arquivosDe.workspace}
              aba={arquivosDe.aba}
              nomeDaAba={(() => {
                const w = workspaces?.find((x) => x.nome === arquivosDe.workspace);
                const a = w?.abas.find((x) => x.id === arquivosDe.aba);
                return a ? comNumero(a.id, rotulo(a), a.id === w?.geral) : `aba ${arquivosDe.aba}`;
              })()}
              poeNaAba={(caminho) =>
                void fechaSobrepostaAgora().then(() =>
                  window.dispatchEvent(new CustomEvent(POR_NA_ABA, { detail: aspasDoShell(caminho) })))}
              copiou={(texto) => setLembrete(novoLembrete(texto, false))}
              fecha={volta}
            />
          )}
          {respondeEm && (
            <FolhaDaResposta
              key={`${respondeEm.workspace}\u001f${respondeEm.aba}`}
              computador={computador.id}
              workspace={respondeEm.workspace}
              aba={respondeEm.aba}
              nome={respondeEm.nome}
              geral={workspaces?.find((w) => w.nome === respondeEm.workspace)?.geral === respondeEm.aba}
              abre={() => {
                const { workspace, aba, nome } = respondeEm;
                const daLista = workspaces?.find((w) => w.nome === workspace)?.abas.find((a) => a.id === aba);
                void fechaSobrepostaAgora().then(() => abre(workspace, daLista ?? abaDoAviso(aba, nome)));
              }}
              abreAba={(n) => void fechaSobrepostaAgora().then(() => abre(respondeEm.workspace, abaDoAviso(n, "Comando")))}
              fecha={volta}
            />
          )}
          {pedindo && (
            <FolhaDaSenha
              key={pedindo.id}
              pedido={pedindo}
              aba={abaDaSenha(pedindo)}
              nomeDoComputador={computador.nome}
              responde={(d) => decide(pedindo.id, d)}
              fecha={volta}
            />
          )}
          {folhaDeLa === "senhas" && <FolhaDeSenhas computador={computador.id} nomeDoComputador={computador.nome} fecha={volta} />}
          {folhaDeLa === "email" && <FolhaDeEmail computador={computador.id} nomeDoComputador={computador.nome} fecha={volta} />}
          {folhaDeLa === "aparelhos" && <FolhaDeAparelhos computador={computador.id} nomeDoComputador={computador.nome} fecha={volta} />}
          {lembrete && (
            <Reabrir
              key={lembrete.id}
              texto={lembrete.texto}
              reabrir={lembrete.reabrir}
              ocupado={reabrindo}
              reabre={reabre}
              some={() => setLembrete(null)}
            />
          )}
        </>
      }
    />
  );
}

/**
 * The notices on, and the fixed notification of their service hidden: Android shows it even from a channel born off,
 * and only a channel the person turned off stays off (docs/android.md, "Avisos"). So the first time it shows, the app
 * opens that channel's setting by itself, once; the button in Avisos stays for later.
 */
const ESCONDE_FIXO = "keep.avisoFixoAberto";
const ligaAvisos = async () => {
  await api.vigia(true);
  void escondeFixo().catch(() => {});
};
const escondeFixo = async () => {
  // Android raises the channel when the service posts, a moment after it starts.
  await new Promise((r) => setTimeout(r, 3000));
  if (localStorage.getItem(ESCONDE_FIXO) === "1" || document.visibilityState !== "visible") return;
  if (!(await api.avisoFixo())) return;
  guarda(ESCONDE_FIXO, "1");
  await api.abreAjustes("avisoFixo");
};

// The preferences as last changed, before anything reads them (preferencias.ts).
void carrega().finally(() => {
  if (avisosLigados()) void ligaAvisos().catch(() => {});
  render(<App />, document.getElementById("app")!);
});
