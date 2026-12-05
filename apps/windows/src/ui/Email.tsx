// The e-mail accounts for the AI (pedido de 05/12/2026): the envelope beside the key at the top of the window opens a
// card that lists the accounts kept, each with its switch, the default, Testar, Editar and Apagar, the last attempts,
// and the form of an account, filled in for the services the core knows by the address's domain. The macOS sheet's
// twin (KeepWindow.askEmail). The core keeps each password in the Windows Credential Manager, checks every message
// against who the account may write to and how much, and tells the Claude of every tab their names
// (`keep ia email`); the account goes to it on standard input (`iaSaveEmail`), never on a command line.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import * as api from "../api";
import {
  describe,
  draftOf,
  emailBook,
  emptyDraft,
  missing,
  providerFor,
  rule,
  toCore,
  type EmailBook,
  type EmailDraft,
} from "../email";
import { activeView } from "../store";
import * as icon from "./icons";
import { useMovable } from "./movable";

const open = signal(false);

const said = (error: unknown) => (error instanceof Error ? error.message : String(error));
const OTHER = "outro";

/** The envelope: beside the key, in the sidebar's top row or in the title bar while the sidebar is hidden. */
export function EmailKey() {
  return (
    <button
      class="round-button password-key"
      title="Cadastrar uma conta de e-mail para a IA enviar sem pedir a você"
      aria-label="E-mail para a IA"
      data-id="automation-email"
      onClick={() => (open.value = true)}
    >
      <icon.Mail />
    </button>
  );
}

export function EmailDialog() {
  return open.value ? <EmailCard /> : null;
}

function EmailCard() {
  const [book, setBook] = useState<EmailBook>({ accounts: [], providers: [], sent: [] });
  const [note, setNote] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState<EmailDraft>(emptyDraft());
  const [provider, setProvider] = useState(OTHER);
  const [pickedByHand, setPickedByHand] = useState(false);
  const [busy, setBusy] = useState(false);
  const nameField = useRef<HTMLInputElement>(null);
  const { card, grip } = useMovable<HTMLDivElement>("pergunta");
  const load = async () => {
    try {
      setBook(emailBook(await api.iaAsk(["ia", "email", "contas", "--json"])));
    } catch (error) {
      setNote(`Não deu para ler as contas de e-mail: ${said(error)}`);
    }
  };
  useEffect(() => {
    void load();
    nameField.current?.focus();
  }, []);
  const close = () => {
    open.value = false;
    requestAnimationFrame(() => activeView()?.focus());
  };
  const hint = book.providers.find((p) => p.id === provider)?.hint ?? "";
  const set = (field: keyof EmailDraft, value: string | boolean) => {
    const next = { ...draft, [field]: value };
    // The address typed: the service of its domain fills the server in, unless the person picked one.
    if (field === "address" && !pickedByHand) {
      const found = providerFor(String(value), book.providers);
      setProvider(found?.id ?? OTHER);
      if (found) Object.assign(next, { server: found.server, port: String(found.port), security: found.security });
    }
    if (field === "server") setProvider(book.providers.find((p) => p.server === String(value).trim().toLowerCase())?.id ?? OTHER);
    if (field === "security" && ["", "587", "465"].includes(draft.port)) next.port = value === "tls" ? "465" : "587";
    setDraft(next);
  };
  const pick = (id: string) => {
    setPickedByHand(true);
    setProvider(id);
    const found = book.providers.find((p) => p.id === id);
    if (found) setDraft({ ...draft, server: found.server, port: String(found.port), security: found.security });
  };
  const answerText = (answer: api.CoreAnswer) =>
    `Mensagem de teste enviada para ${Array.isArray(answer.aceitos) ? answer.aceitos.join(", ") : ""}; o servidor aceitou.`;
  const ask = async (args: string[], done: string) => {
    if (busy) return;
    setBusy(true);
    try {
      const answer = await api.iaAsk(["ia", "email", ...args, "--json"]);
      if (answer.ok !== true) throw new Error(answer.detalhe || "o keep ia não fez o pedido");
      setNote(done || answerText(answer));
      await load();
    } catch (error) {
      setNote(said(error));
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    const lacking = missing(draft, editing);
    if (lacking) {
      setNote(lacking);
      return;
    }
    if (busy) return;
    setBusy(true);
    try {
      const answer = await api.iaSaveEmail(toCore(draft), editing);
      if (answer.ok !== true) throw new Error(answer.detalhe || "o keep ia não guardou a conta");
      setNote(`“${draft.name.trim()}” guardada.`);
      setEditing(null);
      setDraft(emptyDraft());
      setProvider(OTHER);
      setPickedByHand(false);
      await load();
    } catch (error) {
      setNote(`Não guardei: ${said(error)}`);
    } finally {
      setBusy(false);
    }
  };
  const edit = (name: string) => {
    const account = book.accounts.find((a) => a.name === name);
    if (!account) return;
    setEditing(name);
    setDraft(draftOf(account));
    setPickedByHand(true);
    setProvider(book.providers.find((p) => p.server === account.server)?.id ?? OTHER);
    setNote(null);
    nameField.current?.focus();
  };
  const remove = async (name: string) => {
    await ask(["apagar", `--conta=${name}`], `“${name}” foi apagada, e a senha dela saiu do Gerenciador de Credenciais.`);
    if (editing === name) {
      setEditing(null);
      setDraft(emptyDraft());
    }
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Enter") void save();
  };
  const field = (key: keyof EmailDraft, label: string, placeholder: string, extra: Record<string, unknown> = {}) => (
    <label class="dialog-field email-field">
      <span>{label}</span>
      <input
        ref={key === "name" ? nameField : undefined}
        value={String(draft[key])}
        placeholder={placeholder}
        spellcheck={false}
        aria-label={label}
        onInput={(e) => set(key, e.currentTarget.value)}
        onKeyDown={onKey}
        {...extra}
      />
    </label>
  );
  return (
    <div class="modal-backdrop">
      <div
        ref={card}
        data-movable
        class="card dialog passwords email"
        role="dialog"
        aria-label="E-mail para a IA"
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") close();
        }}
      >
        <div class="card-grip" aria-hidden="true" {...grip} />
        <h2 {...grip}>E-mail para a IA</h2>
        <p class="passwords-note" role="status" data-id="email-situacao">
          {note}
        </p>
        <p>
          A IA envia por estas contas sem pedir a você, só para quem cada uma permite e dentro dos limites dela. A senha
          (a de aplicativo do provedor) fica no Gerenciador de Credenciais do Windows.
        </p>
        {book.accounts.length > 0 && (
          <div class="passwords-kept" role="list" aria-label="Contas">
            <span class="hint">Contas</span>
            {book.accounts.map((a) => (
              <div class="email-account" role="listitem" key={a.name}>
                <div class="passwords-row">
                  <input
                    type="checkbox"
                    role="switch"
                    checked={a.on}
                    disabled={busy}
                    aria-label={`Ligar “${a.name}”`}
                    onChange={(e) =>
                      void ask(
                        [e.currentTarget.checked ? "ligar" : "desligar", `--conta=${a.name}`],
                        `“${a.name}” ${e.currentTarget.checked ? "ligada" : "desligada"}.`,
                      )
                    }
                  />
                  <span class="passwords-name" title={a.name}>
                    {a.name}
                  </span>
                  <button
                    disabled={busy || a.isDefault}
                    aria-label={`Usar “${a.name}” como padrão`}
                    onClick={() => void ask(["padrao", `--conta=${a.name}`], `“${a.name}” é a conta padrão.`)}
                  >
                    {a.isDefault ? "Padrão" : "Usar como padrão"}
                  </button>
                  <button
                    disabled={busy}
                    aria-label={`Testar “${a.name}”`}
                    onClick={() => {
                      setNote(`Testando “${a.name}”: uma mensagem para ${a.address}…`);
                      void ask(["testar", `--conta=${a.name}`], "");
                    }}
                  >
                    Testar
                  </button>
                  <button disabled={busy} aria-label={`Editar “${a.name}”`} onClick={() => edit(a.name)}>
                    Editar
                  </button>
                  <button disabled={busy} aria-label={`Apagar “${a.name}”`} onClick={() => void remove(a.name)}>
                    Apagar
                  </button>
                </div>
                <span class="passwords-since email-rule">{rule(a)}</span>
              </div>
            ))}
          </div>
        )}
        {book.sent.length > 0 && (
          <div class="passwords-kept" role="list" aria-label="Últimos envios">
            <span class="hint">Últimos envios</span>
            {book.sent.map((s, i) => (
              <span class="passwords-since email-rule" role="listitem" key={i}>
                {describe(s)}
              </span>
            ))}
          </div>
        )}
        <h3 class="email-heading">{editing ? `Editar “${editing}”` : "Nova conta"}</h3>
        <label class="dialog-field email-field">
          <span>Provedor</span>
          <select value={provider} aria-label="Provedor" onChange={(e) => pick(e.currentTarget.value)}>
            {book.providers.map((p) => (
              <option value={p.id} key={p.id}>
                {p.name}
              </option>
            ))}
            <option value={OTHER}>Outro servidor</option>
          </select>
        </label>
        {hint && <p class="passwords-since email-hint">{hint}</p>}
        {field("name", "Nome da conta", "Trabalho, Pessoal…")}
        {field("address", "Endereço do remetente", "voce@example.com", { type: "email" })}
        {field("display", "Nome de exibição", "como o destinatário vê (opcional)")}
        <div class="email-line">
          {field("server", "Servidor SMTP", "smtp.example.com")}
          {field("port", "Porta", "587", { inputMode: "numeric", class: "email-short" })}
          <label class="dialog-field email-field">
            <span>Segurança</span>
            <select value={draft.security} aria-label="Segurança" onChange={(e) => set("security", e.currentTarget.value)}>
              <option value="starttls">STARTTLS</option>
              <option value="tls">TLS</option>
            </select>
          </label>
        </div>
        {field("user", "Usuário", "o mesmo do remetente")}
        {field("password", "Senha de aplicativo", editing ? "nova senha (vazia mantém a guardada)" : "a senha de app do provedor", {
          type: "password",
          autocomplete: "off",
        })}
        {field("allowed", "Pode escrever para", "a@example.com, @example.org (além do próprio)")}
        <label class="email-check">
          <input type="checkbox" checked={draft.anyone} onChange={(e) => set("anyone", e.currentTarget.checked)} />
          Permitir qualquer destinatário
        </label>
        <div class="email-line">
          {field("perHour", "Por hora", "30", { inputMode: "numeric", class: "email-short" })}
          {field("perDay", "Por dia", "100", { inputMode: "numeric", class: "email-short" })}
          {field("sizeMB", "MB por mensagem", "10", { inputMode: "numeric", class: "email-short" })}
        </div>
        <div class="card-buttons">
          <button onClick={close}>Cancelar</button>
          <button class="primary" disabled={busy} onClick={() => void save()}>
            Guardar
          </button>
        </div>
      </div>
    </div>
  );
}
