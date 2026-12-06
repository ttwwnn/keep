// The passwords for the AI (pedidos de 04/12/2026): the key at the top of the window opens a card that lists the ones
// kept, by name, each with Editar and Apagar, and asks for a new one: what it is for (required) and the password, in a
// field that hides it. The macOS sheet's twin (KeepWindow.askPassword). The core keeps each in the Windows Credential
// Manager and tells the Claude of every tab their names and how to use them (`keep ia senha`); the password goes to
// it on standard input (`iaSavePassword`), never on a command line.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import * as api from "../api";
import { HostAsks, hostAskNote, keptPasswords, saveRequest, type HostPasswordAsk, type KeptPassword } from "../passwords";
import { activeView } from "../store";
import * as icon from "./icons";
import { useMovable } from "./movable";

const open = signal(false);
/** The named host the card asks a password for (`askHostPasswords`): what it says, and the name its field holds. */
const forHost = signal<{ host: string; note: string; name: string } | null>(null);
const hostAsks = new HostAsks();

/** The hosts' asks the daemon has (docs/remoto.md): the next one shown, when the card is closed. */
function askHostPasswords(asks: HostPasswordAsk[]) {
  hostAsks.add(asks);
  const ask = hostAsks.next(open.value);
  if (!ask) return;
  forHost.value = { host: ask.host, ...hostAskNote(ask) };
  open.value = true;
}

const said = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** The key: beside the battery in the sidebar's top row, or in the title bar while the sidebar is hidden. */
export function PasswordKey() {
  return (
    <button
      class="round-button password-key"
      title="Digitar uma senha para a IA usar sem que ela passe pelo chat"
      aria-label="Senha para a IA"
      data-id="automation-senha"
      onClick={() => {
        forHost.value = null;
        open.value = true;
      }}
    >
      <icon.Key />
    </button>
  );
}

export function PasswordsDialog() {
  // The daemon's asks for a host's password, looked at as often as it is asked for the list.
  useEffect(() => {
    const timer = setInterval(() => void api.hostPasswordAsks().then(askHostPasswords, () => {}), 2000);
    return () => clearInterval(timer);
  }, []);
  return open.value ? <PasswordsCard /> : null;
}

function PasswordsCard() {
  const asked = forHost.value;
  const [kept, setKept] = useState<KeptPassword[]>([]);
  const [note, setNote] = useState<string | null>(asked?.note ?? null);
  const [editing, setEditing] = useState<string | null>(null);
  const [name, setName] = useState(asked?.name ?? "");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const nameField = useRef<HTMLInputElement>(null);
  const passwordField = useRef<HTMLInputElement>(null);
  const { card, grip } = useMovable<HTMLDivElement>("pergunta");
  const load = async () => {
    try {
      setKept(keptPasswords(await api.iaAsk(["ia", "senha", "listar", "--json"])));
    } catch (error) {
      setNote(`Não deu para ler as senhas guardadas: ${said(error)}`);
    }
  };
  useEffect(() => {
    void load();
    // A host's name is given: the keyboard goes to its password.
    (asked ? passwordField : nameField).current?.focus();
  }, []);
  const close = () => {
    open.value = false;
    forHost.value = null;
    requestAnimationFrame(() => activeView()?.focus());
  };
  const request = saveRequest(name, password, editing);
  const save = async () => {
    if (!request || busy) return;
    setBusy(true);
    try {
      const answer = await api.iaSavePassword(request.name, request.editing, request.password);
      if (answer.ok !== true) throw new Error(answer.detalhe || "o keep ia não guardou a senha");
      // Asked for a host: the password kept is linked to it, and the host is asked again with it.
      if (asked) {
        const linked = await api.linkHostPassword(asked.host, request.name);
        if (linked._saida !== 0) throw new Error(linked.detalhe || `o keep não ligou a senha a ${asked.host}`);
        hostAsks.answered(asked.host);
      }
      close();
    } catch (error) {
      setNote(`Não deu para guardar a senha: ${said(error)}`);
    } finally {
      setBusy(false);
    }
  };
  const remove = async (target: string) => {
    if (busy) return;
    setBusy(true);
    try {
      const answer = await api.iaAsk(["ia", "senha", "apagar", `--nome=${target}`, "--json"]);
      if (answer.ok !== true) throw new Error(answer.detalhe || "o keep ia não apagou a senha");
      setNote(`“${target}” foi apagada.`);
      if (editing === target) {
        setEditing(null);
        setName("");
      }
      await load();
    } catch (error) {
      setNote(`Não deu para apagar a senha: ${said(error)}`);
    } finally {
      setBusy(false);
    }
  };
  // The name goes to the field, to be changed or kept; the password field, empty, keeps the one kept.
  const edit = (target: string) => {
    setEditing(target);
    setName(target);
    setPassword("");
    passwordField.current?.focus();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Enter") void save();
  };
  return (
    <div class="modal-backdrop">
      <div
        ref={card}
        data-movable
        class="card dialog passwords"
        role="dialog"
        aria-label="Senhas para a IA"
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") close();
        }}
      >
        <div class="card-grip" aria-hidden="true" {...grip} />
        <h2 {...grip}>Senhas para a IA</h2>
        {note && <p class="passwords-note">{note}</p>}
        <p>
          A IA usa estas senhas pelo Keep, sem que passem pelo chat nem apareçam na tela. Cada uma fica no Gerenciador de
          Credenciais do Windows com o nome que diz de que é, até você apagá-la.
        </p>
        {kept.length > 0 && (
          <div class="passwords-kept" role="list" aria-label="Guardadas">
            <span class="hint">Guardadas</span>
            {kept.map((k) => (
              <div class="passwords-row" role="listitem" key={k.name}>
                <span class="passwords-name" title={k.name}>
                  {k.name}
                </span>
                {k.since && <span class="passwords-since">desde {k.since}</span>}
                <button disabled={busy} aria-label={`Editar “${k.name}”`} onClick={() => edit(k.name)}>
                  Editar
                </button>
                <button disabled={busy} aria-label={`Apagar “${k.name}”`} onClick={() => void remove(k.name)}>
                  Apagar
                </button>
              </div>
            ))}
          </div>
        )}
        <label class="dialog-field">
          <span>De que é esta senha</span>
          <input
            ref={nameField}
            value={name}
            placeholder="serviço, servidor ou conta"
            spellcheck={false}
            onInput={(e) => setName(e.currentTarget.value)}
            onKeyDown={onKey}
          />
        </label>
        <label class="dialog-field">
          <input
            ref={passwordField}
            type="password"
            value={password}
            autocomplete="off"
            placeholder={editing ? "Nova senha (vazia mantém a atual)" : "Senha"}
            aria-label="Senha para a IA"
            onInput={(e) => setPassword(e.currentTarget.value)}
            onKeyDown={onKey}
          />
        </label>
        <div class="card-buttons">
          <button onClick={close}>Cancelar</button>
          <button class="primary" disabled={!request || busy} onClick={() => void save()}>
            Guardar
          </button>
        </div>
      </div>
    </div>
  );
}
