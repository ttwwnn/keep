// Keep para Android: the paired computers, pairing one, a computer's workspaces and tabs, a tab, and the
// notifications of what happens in the tabs.

import { render, type ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Frame, SidebarDisclosure, SidebarFrame, SidebarIcon } from "@keep/ui/app";
import { COMPACT, sidebarMode } from "@keep/ui/layout";
import * as api from "./api";
import type { Aba, Abertura, Codigo, Computador, Workspace } from "./api";
import { abaDoAviso, abasDoWorkspace, detalhe, estadoDaGeral, ponto } from "./estado";
import { TelaDaAba } from "./terminal";
import { GUARDADAS, PADRAO, guardadas, lidas } from "./teclas";
import { fechaSobreposta, temSobreposta, voltaPilha } from "./voltar";
import "./estilo.css";

type Tela =
  | { qual: "inicio" }
  | { qual: "parear" }
  | { qual: "confere"; texto: string; codigo: Codigo }
  | { qual: "computador"; computador: Computador }
  | { qual: "aba"; computador: Computador; workspace: string; aba: Aba; gaveta?: true }
  | { qual: "teclas" };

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
if (avisosLigados()) void api.vigia(true).catch(() => {});

/** How often a computer's list asks again, while it is on the screen. */
const ATUALIZA_MS = 5000;
const volta = () => history.back();

function App() {
  // The screens one is in, the last on top: Android's back takes one off (history.back, popstate).
  const [pilha, setPilha] = useState<Tela[]>([{ qual: "inicio" }]);
  const trocarAoVoltar = useRef<Tela | null>(null);
  const tela = pilha[pilha.length - 1];
  const vai = (t: Tela) => {
    history.pushState(null, "");
    setPilha((p) => [...p, t]);
  };
  const troca = (t: Tela) => setPilha((p) => [...p.slice(0, -1), t]);
  useEffect(() => {
    const aoVoltar = () => {
      const escolhida = trocarAoVoltar.current;
      trocarAoVoltar.current = null;
      const fechouSobreposta = fechaSobreposta();
      setPilha((p) => voltaPilha(p, escolhida, fechouSobreposta));
    };
    window.addEventListener("popstate", aoVoltar);
    return () => window.removeEventListener("popstate", aoVoltar);
  }, []);

  // A tapped notification opens its tab, over whatever is on the screen; back returns to it. Asked for when the page
  // is up (the one that started the app, or one tapped while it loaded), and again at each tap told by an event
  // (AparelhoPlugin.kt).
  const topo = useRef(tela);
  topo.current = tela;
  useEffect(() => {
    const abre = async (a: Abertura | null) => {
      if (!a) return;
      const computador = (await api.computadores()).find((c) => c.id === a.computador);
      const t = topo.current;
      if (!computador) return;
      if (t.qual === "aba" && t.computador.id === computador.id && t.workspace === a.workspace && t.aba.id === a.aba) return;
      vai({ qual: "aba", computador, workspace: a.workspace, aba: abaDoAviso(a.aba, a.nome) });
    };
    const aoAbrir = () => void api.abertura().then(abre, () => {});
    aoAbrir();
    window.addEventListener("keep-abre", aoAbrir);
    return () => window.removeEventListener("keep-abre", aoAbrir);
  }, []);

  // The tab on the screen: news of it is no news while the app is in front.
  const vista = tela.qual === "aba" ? { id: tela.computador.id, workspace: tela.workspace, aba: tela.aba.id } : null;
  useEffect(() => {
    void api.vendo(vista).catch(() => {});
  }, [vista?.id, vista?.workspace, vista?.aba]);

  // A code on the screen carries the one-use key: kept out of screenshots, as a password prompt is.
  const secreta = tela.qual === "parear" || tela.qual === "confere";
  useEffect(() => {
    if (!secreta) return;
    void api.protege(true).catch(() => {});
    return () => void api.protege(false).catch(() => {});
  }, [secreta]);

  switch (tela.qual) {
    case "inicio":
      return (
        <Inicio
          abre={(c) => vai({ qual: "computador", computador: c })}
          parear={() => vai({ qual: "parear" })}
          teclas={() => vai({ qual: "teclas" })}
        />
      );
    case "teclas":
      return <Teclas volta={volta} />;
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
          volta={volta}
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

function Inicio({ abre, parear, teclas }: { abre: (c: Computador) => void; parear: () => void; teclas: () => void }) {
  const [lista, setLista] = useState<Computador[] | null>(null);
  useEffect(() => {
    void api.computadores().then(setLista);
  }, []);
  return (
    <div class="tela">
      <Barra titulo="Keep" />
      <main>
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
        <Avisos />
      </main>
    </div>
  );
}

/** The notifications of the tabs, on or off: Android's permission is asked when they are turned on. */
function Avisos() {
  const [ligado, setLigado] = useState(avisosLigados());
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const alterna = async () => {
    setFazendo(true);
    setErro(null);
    try {
      if (!ligado && !(await api.pedeAvisos())) {
        setErro("O Android não deixou o Keep notificar: libere em Ajustes > Apps > Keep > Notificações.");
      } else {
        await api.vigia(!ligado);
        localStorage.setItem(AVISOS, ligado ? "0" : "1");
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
        Avisa quando uma aba espera você, termina o turno ou um comando longo, ou diz que concluiu. Ligado, um aviso
        fixo mostra que o Keep acompanha as abas, e o celular gasta mais bateria.
      </p>
      {erro && <p class="erro">{erro}</p>}
    </section>
  );
}

/** The keys bar's keys, in its order: names for the special ones (teclas.ts), anything else typed as it is. */
function Teclas({ volta }: { volta: () => void }) {
  const [texto, setTexto] = useState(guardadas());
  const salva = () => {
    localStorage.setItem(GUARDADAS, texto.trim() || PADRAO);
    volta();
  };
  return (
    <div class="tela">
      <Barra volta={volta} titulo="Teclas da barra" />
      <main>
        <p>
          As teclas que ficam sobre o teclado numa aba, na ordem, separadas por espaço. Nomes: Esc, Tab, Ctrl, Alt, ←,
          ↑, ↓, →, Home, End, PgUp, PgDn, Del, F1 a F12, Joy (o joystick), Colar e Copiar. O resto vai como está
          escrito.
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
  const pareia = async () => {
    setFazendo(true);
    setErro(null);
    try {
      pareado(await api.parear(texto));
    } catch (e) {
      setErro(String(e));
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
        <button class="principal" disabled={fazendo} onClick={pareia}>
          {fazendo ? "Pareando…" : "É a mesma: parear"}
        </button>
        <button disabled={fazendo} onClick={volta}>
          Cancelar
        </button>
        {erro && <p class="erro">{erro}</p>}
      </main>
    </div>
  );
}

/** What a tab is called in a list: its name there, else what runs in it. */
function rotulo(a: Aba): string {
  return a.titulo || a.comando || `aba ${a.id}`;
}

function DoComputador({
  computador,
  ativa,
  volta,
  gaveta,
  abre,
}: {
  computador: Computador;
  ativa: { workspace: string; aba: Aba; gaveta?: true } | null;
  volta: () => void;
  gaveta: () => void;
  abre: (workspace: string, aba: Aba) => void;
}) {
  const [workspaces, setWorkspaces] = useState<Workspace[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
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
    localStorage.setItem(chaveRecolhidos, JSON.stringify([...novos]));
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
    if (!sobreposta) return;
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") volta();
    };
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [sobreposta, volta]);
  // Asked again every few seconds while on the screen, so that what each tab is doing shows as it changes; what came
  // last stays while an answer fails.
  useEffect(() => {
    let vivo = true;
    let proxima: number | undefined;
    const carrega = async () => {
      if (document.visibilityState === "visible") {
        try {
          const lidos = await api.abas(computador.id);
          if (!vivo) return;
          setWorkspaces(lidos);
          setErro(null);
        } catch (e) {
          if (vivo) setErro(String(e));
        }
      }
      if (vivo) proxima = window.setTimeout(carrega, ATUALIZA_MS);
    };
    void carrega();
    return () => {
      vivo = false;
      clearTimeout(proxima);
    };
  }, [computador.id]);
  const esquece = async () => {
    if (!esquecendo) return setEsquecendo(true);
    try {
      await api.esquecer(computador.id);
      volta();
    } catch (e) {
      setErro(String(e));
    }
  };
  const lista = (
    <SidebarFrame
      id="workspaces"
      header={
        <Barra volta={sobreposta ? undefined : volta} titulo={computador.nome}
          sub={`${computador.usuario}@${computador.enderecos[0] ?? "?"}`}>
          {sobreposta && (
            <button class="painel-abas" ref={fechar} aria-label="Fechar o painel de abas" onClick={volta}>
              <SidebarIcon />
            </button>
          )}
        </Barra>
      }
    >
      {erro && <p class="erro" role="status">{erro}</p>}
      {workspaces?.length === 0 && <p class="vazio">Nenhum workspace aberto em {computador.nome}.</p>}
      {workspaces?.map((w) => {
        const fechado = recolhidos.has(w.nome);
        const id = `abas-${encodeURIComponent(w.nome)}`;
        const { geral, outras } = abasDoWorkspace(w.abas, w.geral);
        const atual = ativa?.workspace === w.nome && (fechado || ativa.aba.id === geral?.id);
        const estado = geral && estadoDaGeral(geral, outras);
        const seta = (
          <SidebarDisclosure class={geral ? "dobra-workspace" : "dobra-workspace sem-geral"}
            expanded={!fechado} controls={id} current={!geral && atual}
            label={geral ? `${fechado ? "Mostrar" : "Recolher"} as abas de ${w.nome}` : w.nome}
            onToggle={() => dobra(w.nome)}>
            {!geral && <span class="nome">{w.nome}</span>}
          </SidebarDisclosure>
        );
        return (
          <section key={w.nome} class="workspace">
            {geral ? (
              <div class="cabecalho-workspace">
                <h2>
                  <button class="geral-workspace" aria-current={atual ? "true" : undefined} disabled={geral.acabou}
                    onClick={() => abre(w.nome, { ...geral, titulo: w.nome })}>
                    <span class="nome">{w.nome}</span>
                    {estado && <span class="estado-geral" data-estado={estado}>{estado}</span>}
                  </button>
                </h2>
                {outras.length > 0 && seta}
              </div>
            ) : <h2>{seta}</h2>}
            <ul class="lista" id={id} hidden={fechado}>
              {outras.map((a) => (
                <li key={a.id} class={a.painel_de !== null ? "painel" : ""}>
                  <button class="linha" aria-current={ativa?.workspace === w.nome && ativa.aba.id === a.id ? "true" : undefined}
                    disabled={a.acabou} onClick={() => abre(w.nome, a)}>
                    <span class={ponto(a)} />
                    <span class="nome">{rotulo(a)}</span>
                    {detalhe(a) && <span class="detalhe">{detalhe(a)}</span>}
                  </button>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
      {!ativa && (
        <>
          <p class="detalhe impressao-pequena">{computador.impressao}</p>
          <button class="perigo" onClick={esquece}>
            {esquecendo ? "Toque de novo para esquecer" : "Esquecer este computador"}
          </button>
          {esquecendo && (
            <p class="detalhe">
              Isto apaga o computador deste aparelho. Para que ele deixe de aceitar este aparelho, tire do
              ~/.ssh/authorized_keys dele a linha que termina em keep-aparelho.
            </p>
          )}
        </>
      )}
    </SidebarFrame>
  );
  return (
    <Frame
      class="android"
      sidebar={lista}
      sidebarMode={modo}
      drawer={sobreposta}
      header={
        <Barra volta={compacto && ativa ? volta : undefined}
          titulo={ativa ? rotulo(ativa.aba) : "Keep"}
          sub={ativa ? `${ativa.workspace} · ${computador.nome}` : undefined}>
          {compacto && ativa && (
            <button class="painel-abas abre-gaveta" ref={mostrar} aria-label="Mostrar o painel de abas"
              aria-controls="workspaces" aria-expanded={sobreposta} onClick={gaveta}>
              <SidebarIcon />
            </button>
          )}
        </Barra>
      }
      terminal={ativa ? (
        <TelaDaAba
          key={JSON.stringify([ativa.workspace, ativa.aba.id])}
          computador={computador.id}
          nomeDoComputador={computador.nome}
          workspace={ativa.workspace}
          aba={ativa.aba.id}
          teclas={lidas(guardadas())}
          visivel={!sobreposta}
        />
      ) : <p class="vazio">Escolha uma aba na barra lateral.</p>}
      overlays={sobreposta && <div class="sombra-gaveta" aria-hidden="true" onClick={volta} />}
    />
  );
}

render(<App />, document.getElementById("app")!);
