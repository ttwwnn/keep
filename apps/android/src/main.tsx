// Keep para Android: the paired computers, pairing one, a computer's workspaces and tabs, and a tab.

import { render } from "preact";
import { useEffect, useState } from "preact/hooks";
import * as api from "./api";
import type { Aba, Codigo, Computador, Workspace } from "./api";
import { TelaDaAba } from "./terminal";
import { GUARDADAS, PADRAO, guardadas, lidas } from "./teclas";
import { fechaSobreposta } from "./voltar";
import "./estilo.css";

type Tela =
  | { qual: "inicio" }
  | { qual: "parear" }
  | { qual: "confere"; texto: string; codigo: Codigo }
  | { qual: "computador"; computador: Computador }
  | { qual: "aba"; computador: Computador; workspace: string; aba: Aba }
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

function App() {
  // The screens one is in, the last on top: Android's back takes one off (history.back, popstate).
  const [pilha, setPilha] = useState<Tela[]>([{ qual: "inicio" }]);
  const tela = pilha[pilha.length - 1];
  const vai = (t: Tela) => {
    history.pushState(null, "");
    setPilha((p) => [...p, t]);
  };
  const troca = (t: Tela) => setPilha((p) => [...p.slice(0, -1), t]);
  const volta = () => history.back();
  useEffect(() => {
    const aoVoltar = () => {
      if (!fechaSobreposta()) setPilha((p) => (p.length > 1 ? p.slice(0, -1) : p));
    };
    window.addEventListener("popstate", aoVoltar);
    return () => window.removeEventListener("popstate", aoVoltar);
  }, []);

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
      return (
        <DoComputador
          computador={tela.computador}
          volta={volta}
          abre={(workspace, aba) => vai({ qual: "aba", computador: tela.computador, workspace, aba })}
        />
      );
    case "aba":
      return (
        <div class="tela cheia">
          <Barra volta={volta} titulo={rotulo(tela.aba)} sub={`${tela.workspace} · ${tela.computador.nome}`} />
          <TelaDaAba
            computador={tela.computador.id}
            nomeDoComputador={tela.computador.nome}
            workspace={tela.workspace}
            aba={tela.aba.id}
            teclas={lidas(guardadas())}
          />
        </div>
      );
  }
}

function Barra({ volta, titulo, sub }: { volta?: () => void; titulo: string; sub?: string }) {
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
      </main>
    </div>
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

/** What a tab is called in a list: its title, else what runs in it. */
function rotulo(a: Aba): string {
  return a.titulo || a.comando || `aba ${a.id}`;
}

/** The dot of a tab: as the Mac's sidebar colours them (DESIGN.md). */
function ponto(a: Aba): string {
  if (a.acabou) return "ponto vazio";
  if (a.ocupada) return "ponto ocupado";
  if (a.clientes > 0) return "ponto anexado";
  return "ponto parado";
}

function DoComputador({
  computador,
  volta,
  abre,
}: {
  computador: Computador;
  volta: () => void;
  abre: (workspace: string, aba: Aba) => void;
}) {
  const [workspaces, setWorkspaces] = useState<Workspace[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [carregando, setCarregando] = useState(false);
  const [esquecendo, setEsquecendo] = useState(false);
  const carrega = async () => {
    setCarregando(true);
    setErro(null);
    try {
      setWorkspaces(await api.lista(computador.id));
    } catch (e) {
      setErro(String(e));
    }
    setCarregando(false);
  };
  useEffect(() => {
    void carrega();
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
  return (
    <div class="tela">
      <Barra volta={volta} titulo={computador.nome} sub={`${computador.usuario}@${computador.enderecos[0] ?? "?"}`} />
      <main>
        {erro && <p class="erro">{erro}</p>}
        {workspaces?.length === 0 && <p class="vazio">Nenhum workspace aberto em {computador.nome}.</p>}
        {workspaces?.map((w) => (
          <section key={w.nome} class="workspace">
            <h2>{w.nome}</h2>
            <ul class="lista">
              {w.abas.map((a) => (
                <li key={a.id} class={a.painel_de !== null ? "painel" : ""}>
                  <button class="linha" disabled={a.acabou} onClick={() => abre(w.nome, a)}>
                    <span class={ponto(a)} />
                    <span class="nome">{rotulo(a)}</span>
                    {(a.estado_texto || a.pasta) && <span class="detalhe">{a.estado_texto || a.pasta}</span>}
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ))}
        <button disabled={carregando} onClick={carrega}>
          {carregando ? "Atualizando…" : "Atualizar"}
        </button>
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
      </main>
    </div>
  );
}

render(<App />, document.getElementById("app")!);
