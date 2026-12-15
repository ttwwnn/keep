// The control of this phone by a paired computer (docs/android.md, "Controle pelo computador"): the switch, what it
// needs of the person, the computer that has the key, and the private Wi-Fi networks.

import { useEffect, useRef, useState } from "preact/hooks";
import * as api from "./api";
import type { Computador, Controle } from "./api";

/** How often the screen asks Android again while it is shown: the person comes back from its settings. */
const RELE_MS = 1500;

/** The state in one sentence, under the switch. */
export function situacao(c: Controle): string {
  if (!c.disponivel) return "O controle precisa do Android 11 ou mais novo.";
  if (!c.ligado) return "Desligado: nenhum computador alcança este celular.";
  const quem = c.nomeDoComputador ?? "O computador";
  if (c.aberto) return `Aberto: ${quem} pode ler a tela e tocar neste celular, pela Tailscale (${c.rede ?? "rede"}).`;
  return `Ligado, mas fechado agora: ${c.motivo ?? "sem motivo dito"}.`;
}

export type Passo = "computador" | "avisos" | "tailscale" | "localizacao" | "localizacaoLigada" | "acessibilidade";

/** What is still missing for the control to open, in the order to do it. The location only for a Wi-Fi: on mobile
 *  data the channel opens without it. */
export function faltas(c: Controle, pareados: Computador[]): Passo[] {
  if (!c.disponivel) return [];
  const f: Passo[] = [];
  if (!c.chave || !pareados.some((p) => p.id === c.computador)) f.push("computador");
  if (!c.avisos) f.push("avisos");
  if (!c.tailscale) f.push("tailscale");
  if (!c.localizacao) f.push("localizacao");
  else if (!c.localizacaoLigada) f.push("localizacaoLigada");
  if (!c.ligado) f.push("acessibilidade");
  return f;
}

const TEXTO: Record<Passo, string> = {
  computador: "Escolher o computador que vai controlar este celular: ele recebe a chave pela conexão já pareada.",
  avisos: "Permitir as notificações do Keep: sem o aviso de que o computador está usando o celular, o controle não abre.",
  tailscale: "Ligar a Tailscale neste celular: o controle só vai por ela.",
  localizacao:
    "Permitir a localização precisa, durante o uso do app: o Android só diz o nome do Wi-Fi assim, e sem o nome o controle abre só nos dados móveis.",
  localizacaoLigada: "Ligar a localização do celular: sem ela, o Android não diz o nome do Wi-Fi.",
  acessibilidade:
    "Ligar “Keep: controle pelo computador” na Acessibilidade do Android e tocar em Permitir. Se ele disser que a configuração é restrita: nos ajustes do Keep, toque nos três pontos no alto e em Permitir configurações restritas, e tente de novo.",
};

export function PainelDoControle() {
  const [c, setC] = useState<Controle | null>(null);
  const [pareados, setPareados] = useState<Computador[]>([]);
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [escolhendo, setEscolhendo] = useState(false);
  // The location asked once on this screen: refused, the switch goes on to the next step.
  const pediuLocalizacao = useRef(false);
  const le = () => void api.controle().then(setC, (e) => setErro(String(e)));
  useEffect(() => {
    le();
    void api.computadores().then(setPareados, () => {});
    const t = window.setInterval(le, RELE_MS);
    const volta = () => document.visibilityState === "visible" && le();
    document.addEventListener("visibilitychange", volta);
    return () => {
      clearInterval(t);
      document.removeEventListener("visibilitychange", volta);
    };
  }, []);
  if (!c) return <p class="detalhe">{erro ?? "Lendo o controle…"}</p>;

  const faz = async (f: () => Promise<unknown>) => {
    setFazendo(true);
    setErro(null);
    try {
      await f();
    } catch (e) {
      setErro(String(e));
    }
    setFazendo(false);
    le();
  };
  const manda = (id: string) =>
    faz(async () => {
      await api.ligaControle(id);
      setEscolhendo(false);
    });
  const escolhe = () => (pareados.length === 1 ? manda(pareados[0].id) : setEscolhendo(true));
  const avisos = () =>
    faz(async () => {
      if (!(await api.pedeAvisos())) throw "O Android não deixou o Keep notificar: libere em Ajustes > Apps > Keep > Notificações.";
    });
  const localizacao = () =>
    faz(async () => {
      pediuLocalizacao.current = true;
      if (!(await api.pedeLocalizacao())) {
        throw "Sem a localização precisa, o controle abre só nos dados móveis. Para permitir: Abrir os ajustes do Keep > Permissões > Localização > Permitir durante o uso do app, com Usar localização precisa ligado.";
      }
    });
  const ajustes = (qual: "acessibilidade" | "localizacao" | "app") => faz(() => api.abreAjustes(qual));
  // On, it goes off at once; off, each tap does the next step that is missing, the person's own in Android's
  // settings last.
  const alterna = () => {
    if (c.ligado) {
      return faz(async () => {
        if (!(await api.desligaControle())) await api.abreAjustes("acessibilidade");
      });
    }
    const passos = faltas(c, pareados).filter((p) => p !== "tailscale" && !(p.startsWith("localizacao") && pediuLocalizacao.current));
    switch (passos[0]) {
      case "computador":
        return escolhe();
      case "avisos":
        return avisos();
      case "localizacao":
        return localizacao();
      case "localizacaoLigada":
        pediuLocalizacao.current = true;
        return ajustes("localizacao");
      default:
        return ajustes("acessibilidade");
    }
  };
  const botoes: Record<Passo, preact.JSX.Element | null> = {
    computador: <button disabled={fazendo} onClick={escolhe}>Escolher</button>,
    avisos: <button disabled={fazendo} onClick={avisos}>Permitir</button>,
    tailscale: null,
    localizacao: (
      <>
        <button disabled={fazendo} onClick={localizacao}>Permitir</button>
        <button disabled={fazendo} onClick={() => ajustes("app")}>Ajustes do Keep</button>
      </>
    ),
    localizacaoLigada: <button disabled={fazendo} onClick={() => ajustes("localizacao")}>Abrir</button>,
    acessibilidade: (
      <>
        <button disabled={fazendo} onClick={() => ajustes("acessibilidade")}>Abrir</button>
        <button disabled={fazendo} onClick={() => ajustes("app")}>Ajustes do Keep</button>
      </>
    ),
  };
  const privados = (lista: string[]) => faz(() => api.privadosDoControle(lista));
  const falta = faltas(c, pareados);
  const comChave = c.chave ? pareados.find((p) => p.id === c.computador) : undefined;
  return (
    <>
      <section class="avisos">
        <button class="chave" role="switch" aria-checked={c.ligado} disabled={fazendo || !c.disponivel} onClick={alterna}>
          <span class="nome">Controle pelo computador</span>
          <span class="trilho" aria-hidden="true" />
        </button>
        <p class="detalhe" role="status">
          {situacao(c)}
        </p>
        {erro && (
          <p class="erro" role="alert">
            {erro}
          </p>
        )}
      </section>
      <p class="detalhe">
        Ligado, o computador pareado que você escolher pode ler a tela deste celular, capturá-la, tocar, deslizar,
        digitar e abrir apps. Para isso o Android pede a permissão de Acessibilidade, que dá controle total do celular:
        o computador vê tudo o que a tela mostra, inclusive as suas mensagens. O Keep só faz o que ele pede e não grava
        nada.
      </p>
      <p class="detalhe">
        O controle só abre pela Tailscale, nos dados móveis ou num Wi-Fi que você marcar abaixo como privado; num Wi-Fi
        público, fica fechado. Com o celular travado, ele só lê a tela. Aberto sem uso, nada avisa: é aqui que se vê e se
        desliga. Enquanto o computador lê a tela ou toca nela, uma notificação sem som avisa, com o botão Desligar, e some
        1 minuto depois.
      </p>
      {escolhendo && (
        <>
          <h2>Qual computador?</h2>
          <p class="detalhe">Ele recebe uma chave nova; o computador que tinha a anterior perde o controle.</p>
          <ul class="lista">
            {pareados.map((p) => (
              <li key={p.id}>
                <button class="linha" disabled={fazendo} onClick={() => manda(p.id)}>
                  <span class="nome">{p.nome}</span>
                </button>
              </li>
            ))}
          </ul>
          <button disabled={fazendo} onClick={() => setEscolhendo(false)}>
            Cancelar
          </button>
        </>
      )}
      {falta.length > 0 && (
        <>
          <h2>{c.ligado ? "Falta" : "Para ligar"}</h2>
          <ul class="guardadas">
            {falta.map((p) => (
              <li key={p} class="guardada">
                <span class="nome">{TEXTO[p]}</span>
                {botoes[p]}
              </li>
            ))}
          </ul>
        </>
      )}
      {c.disponivel && (
        <>
          <h2>Wi-Fi privados</h2>
          <p class="detalhe">
            Marque só o Wi-Fi de casa ou outro em que você confia. {c.emWifi ? "" : "Agora o celular está nos dados móveis."}
          </p>
          <ul class="guardadas" aria-label="Wi-Fi privados">
            {c.privados.map((n) => (
              <li key={n} class="guardada">
                <span class="nome">{n}</span>
                <button disabled={fazendo} aria-label={`Tirar “${n}”`} onClick={() => privados(c.privados.filter((x) => x !== n))}>
                  Tirar
                </button>
              </li>
            ))}
          </ul>
          {c.privados.length === 0 && <p class="vazio">Nenhum: o controle abre só nos dados móveis.</p>}
          {c.emWifi && c.wifi && !c.privados.includes(c.wifi) && (
            <button disabled={fazendo} onClick={() => privados([...c.privados, c.wifi!])}>
              Marcar “{c.wifi}” como privado
            </button>
          )}
          {c.emWifi && !c.wifi && (
            <p class="detalhe">O Android não disse o nome deste Wi-Fi: permita a localização precisa e ligue a localização.</p>
          )}
        </>
      )}
      {c.chave && (
        <>
          <h2>Chave</h2>
          <p class="detalhe">
            {comChave
              ? `${comChave.nome} tem a chave deste celular.`
              : `${c.nomeDoComputador ?? "Um computador"} tem a chave deste celular, mas não está mais pareado aqui.`}
          </p>
          {!escolhendo && (
            <button disabled={fazendo || pareados.length === 0} onClick={() => setEscolhendo(true)}>
              Mandar uma chave nova
            </button>
          )}
        </>
      )}
    </>
  );
}
