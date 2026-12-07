// The e-mail accounts for the AI, the computer's (docs/android.md, "Folhas"): each with its switch, the default, a
// test to its own address, Editar and Apagar; the last messages sent; and the form, which fills the server in for the
// services the core knows. The computer's apps' card (apps/windows/src/ui/Email.tsx, the Mac's KeepWindow.askEmail):
// the core there keeps the account and its password, which goes on its standard input with it (`keep ia email`), and
// checks every message the AI sends, whatever the page did. While the sheet is open, the screen is out of captures.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import {
  describe,
  draftOf,
  emptyDraft,
  emailBook,
  missing,
  providerFor,
  rule,
  toCore,
  type EmailBook,
  type EmailDraft,
} from "@keep/ui/email";
import * as api from "./api";
import { useForaDasCapturas } from "./folhaDeSenhas";

const dito = (e: unknown) => (e instanceof Error ? e.message : String(e));
const OUTRO = "outro";

export function FolhaDeEmail({ computador, nomeDoComputador, fecha }: {
  computador: string;
  nomeDoComputador: string;
  fecha: () => void;
}) {
  const [livro, setLivro] = useState<EmailBook | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [editando, setEditando] = useState<string | null>(null);
  const [rascunho, setRascunho] = useState<EmailDraft>(emptyDraft());
  const [provedor, setProvedor] = useState(OUTRO);
  const [escolhidoAMao, setEscolhidoAMao] = useState(false);
  const [apagando, setApagando] = useState<string | null>(null);
  const [fazendo, setFazendo] = useState(false);
  const campoNome = useRef<HTMLInputElement>(null);
  useForaDasCapturas();
  const le = () =>
    api.ia(computador, ["ia", "email", "contas", "--json"]).then(
      (r) => setLivro(emailBook(r)),
      (e) => setErro(`Não deu para ler as contas de e-mail: ${dito(e)}`),
    );
  useEffect(() => void le(), [computador]);
  useLayoutEffect(() => campoNome.current?.focus(), []);

  const provedores = livro?.providers ?? [];
  const dica = provedores.find((p) => p.id === provedor)?.hint ?? "";
  const muda = (campo: keyof EmailDraft, valor: string | boolean) => {
    const novo = { ...rascunho, [campo]: valor };
    // The address typed: the service of its domain fills the server in, unless one was picked.
    if (campo === "address" && !escolhidoAMao) {
      const achado = providerFor(String(valor), provedores);
      setProvedor(achado?.id ?? OUTRO);
      if (achado) Object.assign(novo, { server: achado.server, port: String(achado.port), security: achado.security });
    }
    if (campo === "server") setProvedor(provedores.find((p) => p.server === String(valor).trim().toLowerCase())?.id ?? OUTRO);
    if (campo === "security" && ["", "587", "465"].includes(rascunho.port)) novo.port = valor === "tls" ? "465" : "587";
    setRascunho(novo);
  };
  const escolhe = (id: string) => {
    setEscolhidoAMao(true);
    setProvedor(id);
    const achado = provedores.find((p) => p.id === id);
    if (achado) setRascunho({ ...rascunho, server: achado.server, port: String(achado.port), security: achado.security });
  };
  const faz = async (o_que: () => Promise<api.CoreAnswer>, feito: (r: api.CoreAnswer) => string, falhou: string) => {
    if (fazendo) return false;
    setFazendo(true);
    setErro(null);
    try {
      const r = await o_que();
      if (r.ok !== true) throw new Error(r.detalhe || "o Keep de lá não fez o pedido");
      setAviso(feito(r));
      await le();
      return true;
    } catch (e) {
      setErro(`${falhou}: ${dito(e)}`);
      return false;
    } finally {
      setFazendo(false);
    }
  };
  const pede = (args: string[], feito: (r: api.CoreAnswer) => string, falhou = "Não deu") =>
    faz(() => api.ia(computador, ["ia", "email", ...args, "--json"]), feito, falhou);
  const guarda = async (e: Event) => {
    e.preventDefault();
    const falta = missing(rascunho, editando);
    if (falta) return setErro(falta);
    const nome = rascunho.name.trim();
    const args = ["ia", "email", "guardar", ...(editando ? [`--editar=${editando}`] : []), "--json"];
    const ok = await faz(() => api.ia(computador, args, JSON.stringify(toCore(rascunho))), () => `“${nome}” guardada.`, "Não guardei a conta");
    if (ok) {
      setEditando(null);
      setRascunho(emptyDraft());
      setProvedor(OUTRO);
      setEscolhidoAMao(false);
    }
  };
  const edita = (nome: string) => {
    const conta = livro?.accounts.find((a) => a.name === nome);
    if (!conta) return;
    setEditando(nome);
    setRascunho(draftOf(conta));
    setEscolhidoAMao(true);
    setProvedor(provedores.find((p) => p.server === conta.server)?.id ?? OUTRO);
    setAviso(null);
    campoNome.current?.focus();
  };
  const apaga = async (nome: string) => {
    setApagando(null);
    await pede(["apagar", `--conta=${nome}`], () => `“${nome}” foi apagada, e a senha dela saiu do cofre de lá.`, "Não apaguei a conta");
    if (editando === nome) {
      setEditando(null);
      setRascunho(emptyDraft());
    }
  };
  const campo = (chave: keyof EmailDraft, rotulo: string, exemplo: string, mais: Record<string, unknown> = {}) => (
    <label class="campo">
      {rotulo}
      <input
        ref={chave === "name" ? campoNome : undefined}
        value={String(rascunho[chave])}
        placeholder={exemplo}
        onInput={(e) => muda(chave, (e.target as HTMLInputElement).value)}
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        {...mais}
      />
    </label>
  );

  return (
    <>
      <div class="folha-fundo" aria-hidden="true" onClick={fecha} />
      <section class="folha email-da-ia" role="dialog" aria-modal="true" aria-labelledby="folha-titulo">
        <h2 id="folha-titulo">E-mail para a IA</h2>
        <p class="detalhe">
          A IA de {nomeDoComputador} envia por estas contas sem pedir a você, só para quem cada uma permite e dentro dos
          limites dela. A senha (a de aplicativo do provedor) fica no cofre de lá.
        </p>
        {aviso && <p class="detalhe" role="status">{aviso}</p>}
        {erro && (
          <p class="erro" role="alert">
            {erro}
          </p>
        )}
        {livro === null && !erro && <p class="detalhe">Lendo…</p>}
        {livro && livro.accounts.length > 0 && (
          <ul class="guardadas" aria-label="Contas">
            {livro.accounts.map((a) =>
              apagando === a.name ? (
                <li key={a.name} class="guardada">
                  <span class="nome">Apagar “{a.name}” de vez?</span>
                  <button class="perigo" disabled={fazendo} onClick={() => void apaga(a.name)}>
                    Apagar
                  </button>
                  <button disabled={fazendo} onClick={() => setApagando(null)}>
                    Manter
                  </button>
                </li>
              ) : (
                <li key={a.name} class="guardada conta-de-email">
                  <label class="chave">
                    <input
                      type="checkbox"
                      role="switch"
                      checked={a.on}
                      disabled={fazendo}
                      aria-label={`Ligar “${a.name}”`}
                      onChange={(e) => {
                        const liga = (e.target as HTMLInputElement).checked;
                        void pede([liga ? "ligar" : "desligar", `--conta=${a.name}`], () => `“${a.name}” ${liga ? "ligada" : "desligada"}.`);
                      }}
                    />
                    <span class="nome">{a.name}</span>
                  </label>
                  <span class="detalhe">{rule(a)}</span>
                  <span class="botoes">
                    <button
                      disabled={fazendo || a.isDefault}
                      aria-label={`Usar “${a.name}” como padrão`}
                      onClick={() => void pede(["padrao", `--conta=${a.name}`], () => `“${a.name}” é a conta padrão.`)}
                    >
                      {a.isDefault ? "Padrão" : "Usar como padrão"}
                    </button>
                    <button
                      disabled={fazendo}
                      aria-label={`Testar “${a.name}”`}
                      onClick={() => {
                        setAviso(`Testando “${a.name}”: uma mensagem para ${a.address}…`);
                        void pede(
                          ["testar", `--conta=${a.name}`],
                          (r) => `Mensagem de teste enviada para ${Array.isArray(r.aceitos) ? r.aceitos.join(", ") : a.address}; o servidor aceitou.`,
                          "O teste não passou",
                        );
                      }}
                    >
                      Testar
                    </button>
                    <button disabled={fazendo} aria-label={`Editar “${a.name}”`} onClick={() => edita(a.name)}>
                      Editar
                    </button>
                    <button disabled={fazendo} aria-label={`Apagar “${a.name}”`} onClick={() => setApagando(a.name)}>
                      Apagar
                    </button>
                  </span>
                </li>
              ),
            )}
          </ul>
        )}
        {livro && livro.sent.length > 0 && (
          <section aria-label="Últimos envios">
            <h3>Últimos envios</h3>
            <ul class="enviados">
              {livro.sent.map((s, i) => (
                <li key={i} class="detalhe">
                  {describe(s)}
                </li>
              ))}
            </ul>
          </section>
        )}
        <form class="formulario" onSubmit={(e) => void guarda(e)}>
          <h3>{editando ? `Editar “${editando}”` : "Nova conta"}</h3>
          <label class="campo">
            Provedor
            <select value={provedor} onChange={(e) => escolhe((e.target as HTMLSelectElement).value)}>
              {provedores.map((p) => (
                <option value={p.id} key={p.id}>
                  {p.name}
                </option>
              ))}
              <option value={OUTRO}>Outro servidor</option>
            </select>
          </label>
          {dica && <p class="detalhe">{dica}</p>}
          {campo("name", "Nome da conta", "Trabalho, Pessoal…")}
          {campo("address", "Endereço do remetente", "voce@example.com", { type: "email", inputMode: "email" })}
          {campo("display", "Nome de exibição", "como o destinatário vê (opcional)")}
          {campo("server", "Servidor SMTP", "smtp.example.com", { inputMode: "url" })}
          <div class="linha-de-campos">
            {campo("port", "Porta", "587", { inputMode: "numeric" })}
            <label class="campo">
              Segurança
              <select value={rascunho.security} onChange={(e) => muda("security", (e.target as HTMLSelectElement).value)}>
                <option value="starttls">STARTTLS</option>
                <option value="tls">TLS</option>
              </select>
            </label>
          </div>
          {campo("user", "Usuário", "o mesmo do remetente")}
          {campo("password", "Senha de aplicativo", editando ? "nova senha (vazia mantém a guardada)" : "a senha de app do provedor", {
            type: "password",
          })}
          {campo("allowed", "Pode escrever para", "a@example.com, @example.org (além do próprio)")}
          <label class="chave">
            <input type="checkbox" checked={rascunho.anyone} onChange={(e) => muda("anyone", (e.target as HTMLInputElement).checked)} />
            Permitir qualquer destinatário
          </label>
          <div class="linha-de-campos">
            {campo("perHour", "Por hora", "30", { inputMode: "numeric" })}
            {campo("perDay", "Por dia", "100", { inputMode: "numeric" })}
            {campo("sizeMB", "MB por mensagem", "10", { inputMode: "numeric" })}
          </div>
          <button class="principal" type="submit" disabled={fazendo}>
            {fazendo ? "Guardando…" : "Guardar"}
          </button>
        </form>
      </section>
    </>
  );
}
