// The passwords for the AI, the computer's (docs/android.md, "Folhas"): the ones kept there, by name, each with
// Editar and Apagar, and a new one, what it is for and the password, in a field that hides it. The computer's apps'
// card (apps/windows/src/ui/Passwords.tsx, the Mac's KeepWindow.askPassword): the core there keeps each in its own
// vault (`keep ia senha`), the password going on its standard input, never in a word. While the sheet is open, the
// screen is out of captures.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { keptPasswords, saveRequest, type KeptPassword } from "@keep/ui/passwords";
import * as api from "./api";

const dito = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The screen out of captures while the sheet that calls this is open. */
export function useForaDasCapturas() {
  useEffect(() => {
    const dono = {};
    void api.protege(dono, true).catch(() => {});
    return () => void api.protege(dono, false).catch(() => {});
  }, []);
}

export function FolhaDeSenhas({ computador, nomeDoComputador, fecha }: {
  computador: string;
  nomeDoComputador: string;
  fecha: () => void;
}) {
  const [guardadas, setGuardadas] = useState<KeptPassword[] | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [editando, setEditando] = useState<string | null>(null);
  const [nome, setNome] = useState("");
  const [senha, setSenha] = useState("");
  const [apagando, setApagando] = useState<string | null>(null);
  const [fazendo, setFazendo] = useState(false);
  const campoNome = useRef<HTMLInputElement>(null);
  const campoSenha = useRef<HTMLInputElement>(null);
  useForaDasCapturas();
  const le = () =>
    api.ia(computador, ["ia", "senha", "listar", "--json"]).then(
      (r) => setGuardadas(keptPasswords(r)),
      (e) => setErro(`Não deu para ler as senhas guardadas: ${dito(e)}`),
    );
  useEffect(() => void le(), [computador]);
  useLayoutEffect(() => campoNome.current?.focus(), []);

  const pedido = saveRequest(nome, senha, editando);
  const faz = async (o_que: () => Promise<api.CoreAnswer>, feito: string, falhou: string) => {
    if (fazendo) return;
    setFazendo(true);
    setErro(null);
    try {
      const r = await o_que();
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
  const guarda = async (e: Event) => {
    e.preventDefault();
    if (!pedido) return;
    const args = ["ia", "senha", "guardar", `--nome=${pedido.name}`, ...(pedido.editing ? [`--editar=${pedido.editing}`] : []), "--json"];
    const ok = await faz(() => api.ia(computador, args, `${pedido.password}\n`), `“${pedido.name}” guardada.`, "Não guardei a senha");
    if (ok) {
      setEditando(null);
      setNome("");
      setSenha("");
    }
  };
  const apaga = async (alvo: string) => {
    setApagando(null);
    await faz(() => api.ia(computador, ["ia", "senha", "apagar", `--nome=${alvo}`, "--json"]), `“${alvo}” foi apagada.`, "Não apaguei a senha");
    if (editando === alvo) {
      setEditando(null);
      setNome("");
    }
  };
  // The name goes to the field, to be changed or kept; the password field, empty, keeps the one kept.
  const edita = (alvo: string) => {
    setEditando(alvo);
    setNome(alvo);
    setSenha("");
    campoSenha.current?.focus();
  };

  return (
    <>
      <div class="folha-fundo" aria-hidden="true" onClick={fecha} />
      <section class="folha senhas-da-ia" role="dialog" aria-modal="true" aria-labelledby="folha-titulo">
        <h2 id="folha-titulo">Senhas para a IA</h2>
        <p class="detalhe">
          A IA de {nomeDoComputador} usa estas senhas pelo Keep, sem que passem pelo chat nem apareçam na tela. Cada uma
          fica no cofre de lá com o nome que diz de que é, até você apagá-la.
        </p>
        {aviso && <p class="detalhe" role="status">{aviso}</p>}
        {erro && (
          <p class="erro" role="alert">
            {erro}
          </p>
        )}
        {guardadas === null && !erro && <p class="detalhe">Lendo…</p>}
        {guardadas && guardadas.length > 0 && (
          <ul class="guardadas" aria-label="Guardadas">
            {guardadas.map((g) =>
              apagando === g.name ? (
                <li key={g.name} class="guardada">
                  <span class="nome">Apagar “{g.name}” de vez?</span>
                  <button class="perigo" disabled={fazendo} onClick={() => void apaga(g.name)}>
                    Apagar
                  </button>
                  <button disabled={fazendo} onClick={() => setApagando(null)}>
                    Manter
                  </button>
                </li>
              ) : (
                <li key={g.name} class="guardada">
                  <span class="nome">{g.name}</span>
                  {g.since && <span class="detalhe">desde {g.since}</span>}
                  <button disabled={fazendo} aria-label={`Editar “${g.name}”`} onClick={() => edita(g.name)}>
                    Editar
                  </button>
                  <button disabled={fazendo} aria-label={`Apagar “${g.name}”`} onClick={() => setApagando(g.name)}>
                    Apagar
                  </button>
                </li>
              ),
            )}
          </ul>
        )}
        <form class="formulario" onSubmit={(e) => void guarda(e)}>
          <h3>{editando ? `Editar “${editando}”` : "Nova senha"}</h3>
          <label class="campo">
            De que é esta senha
            <input
              ref={campoNome}
              value={nome}
              placeholder="serviço, servidor ou conta"
              onInput={(e) => setNome((e.target as HTMLInputElement).value)}
              autocomplete="off"
              autocapitalize="off"
              spellcheck={false}
              enterkeyhint="next"
            />
          </label>
          <label class="campo">
            Senha
            <input
              ref={campoSenha}
              type="password"
              value={senha}
              placeholder={editando ? "nova senha (vazia mantém a atual)" : "a senha"}
              onInput={(e) => setSenha((e.target as HTMLInputElement).value)}
              autocomplete="off"
              enterkeyhint="done"
            />
          </label>
          <button class="principal" type="submit" disabled={!pedido || fazendo}>
            {fazendo ? "Guardando…" : "Guardar"}
          </button>
        </form>
      </section>
    </>
  );
}
