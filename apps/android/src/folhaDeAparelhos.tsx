// The devices paired with the computer and its servers (docs/android.md, "Folhas"): what `keep host aparelhos` and
// `keep host ls` say there. Another device is paired by a one-use code shown here (parearOutro.tsx). A device other
// than this one can be let go (`keep host revogar`, by its key, after a
// confirmation): it gets in no more. A server is a computer it reaches by ssh, named there (`keep host add`), whose
// workspaces the computer's apps show; one is named here, and one taken off.

import { useEffect, useState } from "preact/hooks";
import * as api from "./api";
import { ParearOutro } from "./parearOutro";

const dito = (e: unknown) => (e instanceof Error ? e.message : String(e));

interface Aparelho {
  nome: string;
  impressao: string;
}
interface Servidor {
  nome: string;
  destino: string;
  windows: boolean;
}

/** The list a `keep host … --json` answer holds under `chave`, as the sheet reads it; the core's refusal, thrown. */
export function lista<T>(r: api.CoreAnswer, chave: string, item: (v: Record<string, unknown>) => T | null): T[] {
  if (r.ok !== true) throw new Error(r.detalhe || r.motivo || "o Keep de lá não respondeu");
  const v = r[chave];
  return Array.isArray(v) ? v.flatMap((x) => (x && typeof x === "object" ? [item(x as Record<string, unknown>)] : [])).filter((x): x is T => x !== null) : [];
}

const aparelho = (v: Record<string, unknown>): Aparelho | null =>
  typeof v.nome === "string" && typeof v.impressao === "string" ? { nome: v.nome, impressao: v.impressao } : null;
const servidor = (v: Record<string, unknown>): Servidor | null =>
  typeof v.nome === "string" && typeof v.destino === "string" ? { nome: v.nome, destino: v.destino, windows: v.windows === true } : null;

/** A name and a destination `keep host add` takes: letters, digits and ._@%+-, not starting with - (it says so too). */
export const nomeDeServidor = (s: string) => /^[A-Za-z0-9._@%+][A-Za-z0-9._@%+-]*$/.test(s);

export function FolhaDeAparelhos({ computador, nomeDoComputador, fecha }: {
  computador: string;
  nomeDoComputador: string;
  fecha: () => void;
}) {
  const [aparelhos, setAparelhos] = useState<Aparelho[] | null>(null);
  const [servidores, setServidores] = useState<Servidor[] | null>(null);
  const [meu, setMeu] = useState<string | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [confirma, setConfirma] = useState<string | null>(null);
  const [nome, setNome] = useState("");
  const [destino, setDestino] = useState("");
  const [windows, setWindows] = useState(false);
  const [fazendo, setFazendo] = useState(false);
  const le = async () => {
    try {
      const [a, s] = await Promise.all([
        api.ia(computador, ["host", "aparelhos", "--json"]),
        api.ia(computador, ["host", "ls", "--json"]),
      ]);
      setAparelhos(lista(a, "aparelhos", aparelho));
      setServidores(lista(s, "hosts", servidor));
    } catch (e) {
      setErro(`Não deu para ler ${nomeDoComputador}: ${dito(e)}`);
    }
  };
  useEffect(() => {
    void le();
    void api.impressaoDoAparelho().then(setMeu, () => {});
  }, [computador]);

  const faz = async (args: string[], feito: string, falhou: string) => {
    if (fazendo) return false;
    setFazendo(true);
    setErro(null);
    setConfirma(null);
    try {
      const r = await api.ia(computador, [...args, "--json"]);
      if (r.ok !== true) throw new Error(r.detalhe || "o Keep de lá não fez o pedido");
      setAviso(feito);
      await le();
      return true;
    } catch (e) {
      setErro(`${falhou}: ${dito(e)}`);
      return false;
    } finally {
      setFazendo(false);
    }
  };
  const podeNomear = nomeDeServidor(nome.trim()) && nomeDeServidor(destino.trim());
  const nomeia = async (e: Event) => {
    e.preventDefault();
    if (!podeNomear) return;
    const args = ["host", "add", nome.trim(), destino.trim(), ...(windows ? ["--windows"] : [])];
    if (await faz(args, `${nome.trim()} → ${destino.trim()}`, "Não nomeei o servidor")) {
      setNome("");
      setDestino("");
      setWindows(false);
    }
  };
  const confirmar = (chave: string, pergunta: string, sim: () => void) =>
    confirma === chave ? (
      <span class="botoes">
        <span class="nome">{pergunta}</span>
        <button class="perigo" disabled={fazendo} onClick={sim}>
          Sim
        </button>
        <button disabled={fazendo} onClick={() => setConfirma(null)}>
          Não
        </button>
      </span>
    ) : null;

  return (
    <>
      <div class="folha-fundo" aria-hidden="true" onClick={fecha} />
      <section class="folha aparelhos-e-servidores" role="dialog" aria-modal="true" aria-labelledby="folha-titulo">
        <h2 id="folha-titulo">Aparelhos e servidores</h2>
        <p class="detalhe">De {nomeDoComputador}: os aparelhos pareados com ele e os servidores que ele alcança por ssh.</p>
        {aviso && <p class="detalhe" role="status">{aviso}</p>}
        {erro && (
          <p class="erro" role="alert">
            {erro}
          </p>
        )}
        <h3>Aparelhos pareados</h3>
        {aparelhos === null && !erro && <p class="detalhe">Lendo…</p>}
        {aparelhos?.length === 0 && <p class="detalhe">Nenhum.</p>}
        {aparelhos && aparelhos.length > 0 && (
          <ul class="guardadas" aria-label="Aparelhos pareados">
            {aparelhos.map((a) => (
              <li key={a.impressao} class="guardada aparelho">
                {confirmar(`a:${a.impressao}`, `Revogar “${a.nome}”? Ele não entra mais.`, () =>
                  void faz(["host", "revogar", a.impressao], `“${a.nome}” não entra mais em ${nomeDoComputador}.`, "Não revoguei"),
                ) ?? (
                  <>
                    <span class="nome">{a.nome}</span>
                    {a.impressao === meu ? (
                      <span class="detalhe">este aparelho</span>
                    ) : (
                      <button disabled={fazendo} aria-label={`Revogar “${a.nome}”`} onClick={() => setConfirma(`a:${a.impressao}`)}>
                        Revogar
                      </button>
                    )}
                    <span class="detalhe impressao">{a.impressao}</span>
                  </>
                )}
              </li>
            ))}
          </ul>
        )}
        <ParearOutro computador={computador} nomeDoComputador={nomeDoComputador}
          pareou={() => {
            setAviso(`Pareado: o aparelho novo já entra em ${nomeDoComputador}.`);
            void le();
          }} />
        <h3>Servidores</h3>
        {servidores?.length === 0 && <p class="detalhe">Nenhum.</p>}
        {servidores && servidores.length > 0 && (
          <ul class="guardadas" aria-label="Servidores">
            {servidores.map((s) => (
              <li key={s.nome} class="guardada">
                {confirmar(`s:${s.nome}`, `Tirar “${s.nome}”?`, () =>
                  void faz(["host", "rm", s.nome], `“${s.nome}” saiu dos servidores.`, "Não tirei o servidor"),
                ) ?? (
                  <>
                    <span class="nome">{s.nome}</span>
                    <span class="detalhe">
                      {s.destino}
                      {s.windows ? " (Windows)" : ""}
                    </span>
                    <button disabled={fazendo} aria-label={`Tirar “${s.nome}”`} onClick={() => setConfirma(`s:${s.nome}`)}>
                      Tirar
                    </button>
                  </>
                )}
              </li>
            ))}
          </ul>
        )}
        <form class="formulario" onSubmit={(e) => void nomeia(e)}>
          <h3>Novo servidor</h3>
          <label class="campo">
            Nome
            <input value={nome} placeholder="estudio" onInput={(e) => setNome((e.target as HTMLInputElement).value)}
              autocomplete="off" autocapitalize="off" spellcheck={false} enterkeyhint="next" />
          </label>
          <label class="campo">
            Destino ssh
            <input value={destino} placeholder="ana@estudio.local" onInput={(e) => setDestino((e.target as HTMLInputElement).value)}
              autocomplete="off" autocapitalize="off" spellcheck={false} inputMode="email" enterkeyhint="done" />
          </label>
          <label class="chave">
            <input type="checkbox" checked={windows} onChange={(e) => setWindows((e.target as HTMLInputElement).checked)} />
            É um Windows (o OpenSSH de lá roda o cmd)
          </label>
          <button class="principal" type="submit" disabled={!podeNomear || fazendo}>
            {fazendo ? "Guardando…" : "Guardar"}
          </button>
        </form>
      </section>
    </>
  );
}
