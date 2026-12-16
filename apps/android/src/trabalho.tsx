// The sheet of what can be done to a tab, a pane or a workspace of a computer, from the list or from the tab on the
// screen (docs/android.md, "Trabalho nas abas"): each change is made there, by the Keep of that computer, and what
// came of it goes back to the list (`feito`), which reads the computer again and moves the screen if it must.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import * as api from "./api";
import type { Aba, Computador, Direcao, Workspace } from "./api";
import { comNumero } from "./estado";
import { IaDaAba } from "./iaDaAba";
import {
  type AcaoDaAba,
  type AcaoDoWorkspace,
  type Ordem,
  acoesDaAba,
  acoesDoWorkspace,
  alvosParaJuntar,
  antesDoPasso,
  emArvore,
  movida,
  nomeRecusado,
  pastaDaNova,
  raizesNaOrdem,
} from "./operacoes";

/** What the sheet was opened for. */
export type Pedido =
  /** `passo`: straight to naming or closing it (the palette's "Renomear a aba" and "Fechar a aba"). */
  | { tipo: "aba"; workspace: string; aba: number; passo?: "nome" | "fechar" }
  | { tipo: "workspace"; workspace: string }
  | { tipo: "novo-workspace" };

/** What came of it, for the list. */
export type Resultado =
  /** A tab or pane there now (made, split off, brought back): the screen goes to it. */
  | { tipo: "abrir"; workspace: string; aba: number; nome: string }
  /** Tabs closed (`abas`), or a whole workspace (null): a screen of one of them goes; for a minute they come back. */
  | { tipo: "fechou"; workspace: string; abas: number[] | null; texto: string }
  /** The files of the conversation in a tab, to show. */
  | { tipo: "arquivos"; workspace: string; aba: number }
  /** A tab that went to another workspace, under another number. */
  | { tipo: "moveu"; de: { workspace: string; aba: number }; para: { workspace: string; aba: number } }
  | { tipo: "mudou" };

interface Props {
  computador: Computador;
  /** In the order the list shows them: the computer's. */
  workspaces: Workspace[];
  pedido: Pedido;
  /** The tab on the screen, if any. */
  naTela: { workspace: string; aba: number } | null;
  ordem: Ordem;
  guardaOrdem: (o: Ordem) => void;
  /** Whether the computer keeps the workspaces' order (its Mac app does), and moves one in it there. */
  ordemDoApp: boolean;
  moveWorkspace: (nome: string, antes: string | null) => void;
  /** Close the sheet, as the back does. */
  fecha: () => void;
  feito: (r: Resultado) => void;
}

/** How a tab is called in the sheet: its name there, else what runs in it. */
export const rotuloDaAba = (a: Aba) => a.titulo || a.comando || `aba ${a.id}`;
/** How a workspace is called: the name the app there gave it, else its own. */
export const rotuloDoWorkspace = (w: Workspace) => w.dado || w.nome;

const ROTULO_DA_ACAO: Record<AcaoDaAba, string> = {
  renomear: "Renomear",
  "dividir-direita": "Dividir à direita",
  "dividir-abaixo": "Dividir abaixo",
  flutuar: "Flutuar sobre a aba",
  guardar: "Guardar numa cápsula",
  mostrar: "Mostrar sobre a aba",
  "voltar-a-divisao": "Voltar à divisão",
  soltar: "Soltar numa aba só dele",
  juntar: "Juntar a outro painel…",
  mover: "Mover para outro workspace…",
  subir: "Subir na lista",
  descer: "Descer na lista",
  arquivos: "Arquivos da conversa…",
  fechar: "Fechar…",
};

const ROTULO_DO_WORKSPACE: Record<AcaoDoWorkspace, string> = {
  "nova-aba": "Nova aba",
  renomear: "Renomear",
  subir: "Subir na lista",
  descer: "Descer na lista",
  fechar: "Fechar o workspace…",
};

type Passo = "acoes" | "nome" | "mover" | "juntar" | "fechar";

export function FolhaDeTrabalho({
  computador,
  workspaces,
  pedido,
  naTela,
  ordem,
  guardaOrdem,
  ordemDoApp,
  moveWorkspace,
  fecha,
  feito,
}: Props) {
  const [passo, setPasso] = useState<Passo>(
    pedido.tipo === "novo-workspace" ? "nome" : pedido.tipo === "aba" && pedido.passo ? pedido.passo : "acoes",
  );
  const [fazendo, setFazendo] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const folha = useRef<HTMLElement>(null);
  const id = computador.id;

  const workspace = pedido.tipo === "novo-workspace" ? undefined : workspaces.find((w) => w.nome === pedido.workspace);
  const aba = pedido.tipo === "aba" ? workspace?.abas.find((a) => a.id === pedido.aba) : undefined;
  const ordemDosWorkspaces = workspaces.map((w) => w.nome);
  // The tabs in the order the list shows them, the general one (in the header) apart.
  const raizes = workspace ? raizesNaOrdem(workspace.abas, workspace.geral, ordem.abas[workspace.nome]) : [];

  // The keyboard and the screen reader start on the sheet's first control, at each step.
  useLayoutEffect(() => {
    folha.current?.querySelector<HTMLElement>("input, button:not(:disabled)")?.focus();
  }, [passo]);

  // What it was opened for went away meanwhile (closed on the computer): nothing to do.
  const sumiu = pedido.tipo !== "novo-workspace" && (!workspace || (pedido.tipo === "aba" && !aba));

  const faz = async (acao: () => Promise<Resultado>) => {
    setFazendo(true);
    setErro(null);
    try {
      feito(await acao());
    } catch (e) {
      setErro(String(e));
      setFazendo(false);
    }
  };

  const titulo =
    pedido.tipo === "novo-workspace"
      ? "Novo workspace"
      : aba
        ? `${aba.painel_de !== null ? "Painel" : "Aba"} “${comNumero(aba.id, rotuloDaAba(aba), aba.id === workspace?.geral)}”`
        : workspace
          ? `Workspace “${rotuloDoWorkspace(workspace)}”`
          : "Já não está lá";

  let corpo;
  if (sumiu) {
    corpo = <p class="detalhe">Fechado no computador enquanto esta folha abria.</p>;
  } else if (passo === "nome") {
    corpo = (
      <Nome
        pedido={pedido}
        atual={pedido.tipo === "aba" ? aba!.titulo : pedido.tipo === "workspace" ? rotuloDoWorkspace(workspace!) : ""}
        fazendo={fazendo}
        confirma={(nome, pasta) =>
          faz(async () => {
            if (pedido.tipo === "aba") {
              // Saved as it was shown: the program's title is not made the tab's name.
              if (nome !== aba!.titulo) await api.renomeiaAba(id, pedido.workspace, pedido.aba, nome);
              return { tipo: "mudou" };
            }
            if (pedido.tipo === "workspace") {
              await api.renomeiaWorkspace(id, pedido.workspace, nome);
              return { tipo: "mudou" };
            }
            const nova = await api.novaAba(id, nome, pasta);
            return { tipo: "abrir", workspace: nova.workspace, aba: nova.aba, nome: nome };
          })
        }
      />
    );
  } else if (passo === "mover" && aba && workspace) {
    corpo = (
      <Mover
        workspaces={workspaces.filter((w) => w.nome !== workspace.nome)}
        fazendo={fazendo}
        confirma={(para) =>
          faz(async () => {
            const r = await api.moveAba(id, workspace.nome, aba.id, { para });
            return { tipo: "moveu", de: { workspace: workspace.nome, aba: aba.id }, para: { workspace: r.workspace, aba: r.aba } };
          })
        }
      />
    );
  } else if (passo === "juntar" && aba && workspace) {
    corpo = (
      <Juntar
        alvos={emArvore(alvosParaJuntar(aba, workspace.abas))}
        geral={workspace.geral}
        fazendo={fazendo}
        confirma={(junto, direcao) =>
          faz(async () => {
            await api.moveAba(id, workspace.nome, aba.id, { junto, direcao });
            return { tipo: "mudou" };
          })
        }
      />
    );
  } else if (passo === "fechar" && workspace) {
    const vivas = workspace.abas.filter((a) => !a.acabou).length;
    const doPainel = aba && aba.painel_de !== null;
    const paineis = aba ? workspace.abas.filter((a) => a.painel_de === aba.id && !a.acabou).length : 0;
    corpo = (
      <>
        <p>
          {aba
            ? doPainel
              ? "O painel sai da divisão, e o que roda nele termina daqui a um minuto."
              : `A aba${paineis > 0 ? " e os painéis dela saem" : " sai"} da lista, e o que roda ${paineis > 0 ? "neles" : "nela"} termina daqui a um minuto.`
            : `As ${vivas === 1 ? "uma aba" : `${vivas} abas`} dele saem da lista, e o que roda nelas termina daqui a um minuto.`}
        </p>
        <p class="detalhe">Até lá, Reabrir a traz de volta como estava, aqui ou no computador.</p>
        <button
          class="principal perigo-cheio"
          disabled={fazendo}
          onClick={() =>
            faz(async () => {
              if (aba) {
                const r = await api.fechaAba(id, workspace.nome, aba.id);
                const texto = doPainel ? "Painel fechado." : "Aba fechada.";
                return { tipo: "fechou", workspace: workspace.nome, abas: r.fechadas, texto };
              }
              await api.fechaWorkspace(id, workspace.nome);
              return { tipo: "fechou", workspace: workspace.nome, abas: null, texto: "Workspace fechado." };
            })
          }
        >
          {fazendo ? "Fechando…" : aba ? (doPainel ? "Fechar o painel" : "Fechar a aba") : "Fechar o workspace"}
        </button>
        <button disabled={fazendo} onClick={() => setPasso("acoes")}>
          Cancelar
        </button>
      </>
    );
  } else if (aba && workspace) {
    corpo = (
      <ul class="acoes-da-folha">
        {acoesDaAba(aba, workspace.abas, raizes).map((acao) => (
          <li key={acao}>
            <button
              class={acao === "fechar" ? "perigo" : ""}
              disabled={fazendo}
              onClick={() => {
                switch (acao) {
                  case "renomear":
                    return setPasso("nome");
                  case "mover":
                    return setPasso("mover");
                  case "juntar":
                    return setPasso("juntar");
                  case "fechar":
                    return setPasso("fechar");
                  case "dividir-direita":
                  case "dividir-abaixo":
                    return faz(async () => {
                      const direcao: Direcao = acao === "dividir-direita" ? "direita" : "abaixo";
                      const r = await api.divide(id, workspace.nome, aba.id, direcao);
                      return { tipo: "abrir", workspace: workspace.nome, aba: r.aba, nome: rotuloDaAba(aba) };
                    });
                  case "flutuar":
                  case "mostrar":
                    return faz(async () => {
                      await api.flutua(id, workspace.nome, aba.id, "mostrado", aba.flutua?.quadro);
                      return { tipo: "mudou" };
                    });
                  case "guardar":
                    return faz(async () => {
                      await api.flutua(id, workspace.nome, aba.id, "guardado", aba.flutua?.quadro);
                      return { tipo: "mudou" };
                    });
                  case "voltar-a-divisao":
                    return faz(async () => {
                      await api.flutua(id, workspace.nome, aba.id, "nao", aba.flutua?.quadro);
                      return { tipo: "mudou" };
                    });
                  case "arquivos":
                    return feito({ tipo: "arquivos", workspace: workspace.nome, aba: aba.id });
                  case "soltar":
                    return faz(async () => {
                      await api.moveAba(id, workspace.nome, aba.id, { solta: true });
                      return { tipo: "mudou" };
                    });
                  case "subir":
                  case "descer":
                    guardaOrdem({
                      ...ordem,
                      abas: { ...ordem.abas, [workspace.nome]: movida(raizes, aba.id, acao === "subir" ? -1 : 1) },
                    });
                    return feito({ tipo: "mudou" });
                }
              }}
            >
              {ROTULO_DA_ACAO[acao]}
            </button>
          </li>
        ))}
      </ul>
    );
  } else if (workspace) {
    const em = ordemDoApp ? ordemDosWorkspaces.indexOf(workspace.nome) : -1;
    // Every tab paused: the press resumes what the workspace's pause stopped (`keep retomar W`); else it pauses them all.
    const pausado = workspace.abas.length > 0 && workspace.abas.every((a) => a.pausada);
    corpo = (
      <ul class="acoes-da-folha">
        <li>
          <button disabled={fazendo}
            onClick={() => faz(async () => {
              const r = await api.ia(id, [pausado ? "retomar" : "pausar", workspace.nome]);
              const falhas = Array.isArray(r.falhas) ? (r.falhas as { erro?: unknown }[]).map((f) => String(f.erro)) : [];
              if (typeof r.erro === "string" || falhas.length > 0) throw new Error(typeof r.erro === "string" ? r.erro : falhas.join("; "));
              return { tipo: "mudou" };
            })}>
            {pausado ? "Retomar o workspace" : "Pausar o workspace"}
          </button>
        </li>
        <li>
          <button disabled={fazendo}
            onClick={() => faz(async () => {
              // The zzz of the computer's sidebar on the workspace: the general tab and the ones under it leave memory,
              // each back once it is opened; one at work or waiting for you stays.
              const r = await api.ia(id, ["restauro", "adormecer", "--agora", workspace.nome]);
              if (typeof r.erro === "string") throw new Error(r.erro);
              if (Number(r.adormecidas) > 0) return { tipo: "mudou" };
              const dita = Array.isArray(r.abas) ? (r.abas as { situacao?: unknown }[]).map((a) => a?.situacao).find((s) => typeof s === "string") : null;
              throw new Error(`Não deu para hibernar: ${typeof dita === "string" ? dita : "nenhuma conversa a hibernar neste workspace"}.`);
            })}>
            Hibernar o workspace
          </button>
        </li>
        {acoesDoWorkspace(em, ordemDosWorkspaces.length).map((acao) => (
          <li key={acao}>
            <button
              class={acao === "fechar" ? "perigo" : ""}
              disabled={fazendo}
              onClick={() => {
                switch (acao) {
                  case "renomear":
                    return setPasso("nome");
                  case "fechar":
                    return setPasso("fechar");
                  case "nova-aba":
                    return faz(async () => {
                      const naqui = naTela?.workspace === workspace.nome ? naTela.aba : null;
                      const r = await api.novaAba(id, workspace.nome, pastaDaNova(workspace.abas, naqui));
                      return { tipo: "abrir", workspace: r.workspace, aba: r.aba, nome: "" };
                    });
                  case "subir":
                  case "descer": {
                    // There, in the Mac's sidebar: the list shows it moved at once, and the computer's answer after.
                    const antes = antesDoPasso(ordemDosWorkspaces, workspace.nome, acao === "subir" ? -1 : 1);
                    if (antes !== undefined) moveWorkspace(workspace.nome, antes);
                    return feito({ tipo: "mudou" });
                  }
                }
              }}
            >
              {ROTULO_DO_WORKSPACE[acao]}
            </button>
          </li>
        ))}
      </ul>
    );
  }

  return (
    <>
      <div class="folha-fundo" aria-hidden="true" onClick={fazendo ? undefined : fecha} />
      <section class="folha" ref={folha} role="dialog" aria-modal="true" aria-labelledby="folha-titulo">
        <h2 id="folha-titulo">{titulo}</h2>
        {pedido.tipo !== "novo-workspace" && <p class="detalhe">em {computador.nome}</p>}
        {corpo}
        {aba && passo === "acoes" && <IaDaAba computador={id} workspace={workspace!.nome} aba={aba.id} />}
        {erro && (
          <p class="erro" role="alert">
            {erro}
          </p>
        )}
        {passo === "acoes" || sumiu ? (
          <button class="fechar-folha" disabled={fazendo} onClick={fecha}>
            Fechar
          </button>
        ) : passo !== "fechar" && pedido.tipo !== "novo-workspace" ? (
          <button class="fechar-folha" disabled={fazendo} onClick={() => setPasso("acoes")}>
            Voltar
          </button>
        ) : pedido.tipo === "novo-workspace" ? (
          <button class="fechar-folha" disabled={fazendo} onClick={fecha}>
            Cancelar
          </button>
        ) : null}
      </section>
    </>
  );
}

/** A name for the tab or the workspace, or a new workspace's name and folder. */
function Nome({ pedido, atual, fazendo, confirma }: {
  pedido: Pedido;
  atual: string;
  fazendo: boolean;
  confirma: (nome: string, pasta?: string) => void;
}) {
  const [nome, setNome] = useState(atual);
  const [pasta, setPasta] = useState("");
  const novo = pedido.tipo === "novo-workspace";
  const recusa = nomeRecusado(nome) ?? (novo ? nomeRecusado(pasta) : null);
  const vazio = novo && !nome.trim();
  const envia = (e: Event) => {
    e.preventDefault();
    if (!recusa && !vazio && !fazendo) confirma(nome.trim(), pasta.trim() || undefined);
  };
  return (
    <form class="formulario" onSubmit={envia}>
      <label class="campo">
        {novo ? "Nome do workspace" : "Nome"}
        <input
          value={nome}
          onInput={(e) => setNome((e.target as HTMLInputElement).value)}
          autocomplete="off"
          autocapitalize="off"
          spellcheck={false}
          enterkeyhint="done"
          aria-invalid={recusa ? "true" : undefined}
        />
      </label>
      {!novo && <p class="detalhe">Vazio, volta ao nome de sempre.</p>}
      {novo && (
        <label class="campo">
          Pasta da primeira aba (vazio: a pasta pessoal de lá)
          <input
            value={pasta}
            onInput={(e) => setPasta((e.target as HTMLInputElement).value)}
            autocomplete="off"
            autocapitalize="off"
            spellcheck={false}
            enterkeyhint="done"
            placeholder="~/projetos/novo"
          />
        </label>
      )}
      {recusa && <p class="erro">{recusa}</p>}
      <button class="principal" type="submit" disabled={!!recusa || vazio || fazendo}>
        {fazendo ? "Salvando…" : novo ? "Criar" : "Salvar"}
      </button>
    </form>
  );
}

/** Another workspace of the computer, or a new one by name. */
function Mover({ workspaces, fazendo, confirma }: {
  workspaces: Workspace[];
  fazendo: boolean;
  confirma: (para: string) => void;
}) {
  const [novo, setNovo] = useState("");
  const recusa = nomeRecusado(novo);
  return (
    <>
      {workspaces.length > 0 && (
        <ul class="acoes-da-folha">
          {workspaces.map((w) => (
            <li key={w.nome}>
              <button disabled={fazendo} onClick={() => confirma(w.nome)}>
                {rotuloDoWorkspace(w)}
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        class="formulario"
        onSubmit={(e) => {
          e.preventDefault();
          if (novo.trim() && !recusa && !fazendo) confirma(novo.trim());
        }}
      >
        <label class="campo">
          Ou um workspace novo
          <input
            value={novo}
            onInput={(e) => setNovo((e.target as HTMLInputElement).value)}
            autocomplete="off"
            autocapitalize="off"
            spellcheck={false}
            enterkeyhint="done"
          />
        </label>
        {recusa && <p class="erro">{recusa}</p>}
        <button class="principal" type="submit" disabled={!novo.trim() || !!recusa || fazendo}>
          Mover para o novo
        </button>
      </form>
    </>
  );
}

/** A pane of the same workspace to go beside, and on which side. */
function Juntar({ alvos, geral, fazendo, confirma }: {
  alvos: { aba: Aba; nivel: number }[];
  /** The workspace's general tab, named without its number. */
  geral: number | null;
  fazendo: boolean;
  confirma: (junto: number, direcao: Direcao) => void;
}) {
  const [direcao, setDirecao] = useState<Direcao>("direita");
  return (
    <>
      <div class="segmentos" role="radiogroup" aria-label="De que lado">
        {(["direita", "abaixo"] as const).map((d) => (
          <button key={d} role="radio" aria-checked={direcao === d} class={direcao === d ? "ligado" : ""} onClick={() => setDirecao(d)}>
            {d === "direita" ? "À direita" : "Abaixo"}
          </button>
        ))}
      </div>
      <ul class="acoes-da-folha">
        {alvos.map(({ aba, nivel }) => (
          <li key={aba.id} style={{ paddingInlineStart: `${nivel * 20}px` }}>
            <button disabled={fazendo} onClick={() => confirma(aba.id, direcao)}>
              {comNumero(aba.id, rotuloDaAba(aba), aba.id === geral)}
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

/** For a minute after a close, the way back: Reabrir brings the tabs closed last there back where they were.
 *  Without it (`reabrir` false), a word about what did not come back, for a few seconds. */
export function Reabrir({ texto, reabrir, ocupado, reabre, some }: {
  texto: string;
  reabrir: boolean;
  /** A Reopen on its way, from here or from the list's foot. */
  ocupado: boolean;
  reabre: () => Promise<void>;
  some: () => void;
}) {
  // A new one comes with a new key (main.tsx, Lembrete): its own minute.
  useEffect(() => {
    // The daemon holds closed tabs for a minute (CLOSED_HOLD): past it there is nothing to bring back.
    const t = window.setTimeout(some, reabrir ? 60_000 : 6_000);
    return () => clearTimeout(t);
  }, []);
  return (
    <div class="lembrete" role="status">
      <span>{texto}</span>
      {reabrir && (
        <button disabled={ocupado} onClick={() => void reabre()}>
          Reabrir
        </button>
      )}
      <button class="dispensa" aria-label="Dispensar" onClick={some}>
        ×
      </button>
    </div>
  );
}
