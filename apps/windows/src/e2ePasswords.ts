// The scripted check's steps for the passwords for the AI (see e2e.ts): the key at the top of the window, the card it
// opens and what each of its buttons and keys does, against the real core on the run's made-up home. The core keeps
// them in the test's vault (KEEP_IA_TESTE_CHAVEIRO, run.ps1; on macOS through the test's own `security`), never in
// anybody's Credential Manager or Keychain: in a test home without it the core refuses (`senha::cofre`). The macOS
// twin is the passwords part of tools/usage-footer-test.sh.

import * as api from "./api";
import { keptPasswords } from "./passwords";
import { activeView, gui, toggleSidebar } from "./store";

type Step = (name: string, run: () => Promise<string>) => Promise<void>;
type WaitFor = <T>(what: () => T | undefined | null | false, timeoutMs: number, everyMs?: number) => Promise<T>;

const NAME = "Servidor e2e";
const RENAMED = "Servidor e2e (renomeada)";
/** Made up for this run, and odd enough not to turn up in a page by chance. */
const PASSWORD = "s3nh@ e2e 7Qv%";
const KEEP_IT = "Nova senha (vazia mantém a atual)";

const card = () => document.querySelector<HTMLElement>('[role="dialog"][aria-label="Senhas para a IA"]');
const nameField = () => card()?.querySelector<HTMLInputElement>('input:not([type="password"])') ?? null;
const passwordField = () => card()?.querySelector<HTMLInputElement>('input[type="password"]') ?? null;
const saveButton = () => [...(card()?.querySelectorAll<HTMLButtonElement>(".card-buttons button") ?? [])].find((b) => b.textContent === "Guardar");
const rowOf = (name: string) =>
  [...(card()?.querySelectorAll<HTMLElement>(".passwords-row") ?? [])].find((r) => r.querySelector(".passwords-name")?.textContent === name);
const kept = async () => keptPasswords(await api.iaAsk(["ia", "senha", "listar", "--json"])).map((k) => k.name);
const forget = (name: string) => api.iaAsk(["ia", "senha", "apagar", `--nome=${name}`, "--json"]);

/** The key where it shows now: the sidebar's top row, or the title bar with the sidebar hidden. */
const key = (where: ".sidebar-head-items" | ".titlebar") =>
  document.querySelector<HTMLButtonElement>(`${where} button[data-id="automation-senha"]`);

/** Typed as a person types: the value, then the event the card listens to. */
function type(field: HTMLInputElement, text: string) {
  field.value = text;
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

const press = (target: HTMLElement, key: string) =>
  target.dispatchEvent(new KeyboardEvent("keydown", { key, code: key, bubbles: true, cancelable: true }));

/** The card closed after a save; when it stays, what it says (the core's refusal) goes with the failure. */
const closed = (waitFor: WaitFor) =>
  waitFor(() => !card(), 20000).catch((error) => {
    throw new Error(`${error instanceof Error ? error.message : error}; o cartão diz "${card()?.querySelector(".passwords-note")?.textContent ?? ""}"`);
  });

/** Time for the card to draw what was typed: a key pressed before it would answer the card as it was. */
const drawn = () => new Promise((resolve) => setTimeout(resolve, 100));

export async function passwordSteps(step: Step, waitFor: WaitFor): Promise<void> {
  await step("senhas: a chave fica à direita da hora, na barra lateral e, escondida ela, na barra de título", async () => {
    if (!(await api.iaInfo()).testHome) throw new Error("as senhas só se guardam aqui numa casa de teste");
    const seen: string[] = [];
    for (const where of [".sidebar-head-items", ".titlebar"] as const) {
      if ((where === ".titlebar") === gui.value.sidebar.visible) toggleSidebar();
      const button = await waitFor(() => key(where), 3000);
      if (button.getAttribute("aria-label") !== "Senha para a IA") throw new Error(`a chave se diz "${button.getAttribute("aria-label")}"`);
      if (!button.title.includes("sem que ela passe pelo chat")) throw new Error(`a dica da chave é "${button.title}"`);
      // The battery with the time stands right before it when it shows (full screen, a battery); else nothing of it.
      const battery = button.parentElement?.querySelector(".battery");
      if (battery && button.previousElementSibling !== battery) throw new Error("a bateria não está logo antes da chave");
      const time = battery?.querySelector(".battery-clock")?.textContent ?? "";
      if (battery && !/^\d\d:\d\d$/.test(time)) throw new Error(`a hora ao lado da bateria é "${time}"`);
      seen.push(`${where}: ${battery ? `logo depois da bateria e das ${time}` : "sem bateria à vista (fora da tela cheia)"}`);
    }
    if (!gui.value.sidebar.visible) toggleSidebar();
    await waitFor(() => key(".sidebar-head-items"), 3000);
    return seen.join("; ");
  });

  await step("senhas: a chave abre o cartão, com o teclado no nome, e Guardar só vale com o nome e a senha", async () => {
    // What a run that fell halfway left behind.
    for (const name of await kept()) if (name === NAME || name === RENAMED) await forget(name);
    key(".sidebar-head-items")?.click();
    const name = await waitFor(() => nameField(), 3000);
    await waitFor(() => document.activeElement === name, 3000);
    if (!passwordField() || saveButton()?.disabled !== true) throw new Error("sem o campo da senha, ou Guardar valendo sem nada");
    type(name, NAME);
    await drawn();
    if (saveButton()?.disabled !== true) throw new Error("Guardar valeu só com o nome");
    type(passwordField()!, PASSWORD);
    await waitFor(() => saveButton()?.disabled === false, 2000);
    if (passwordField()!.type !== "password") throw new Error("a senha aparece no campo");
    return "o nome com o teclado; Guardar desligado sem a senha, ligado com os dois; a senha mascarada";
  });

  await step("senhas: Enter guarda, o cartão fecha, o teclado volta ao terminal e a senha não fica na página", async () => {
    press(passwordField()!, "Enter");
    await closed(waitFor);
    const names = await kept();
    if (!names.includes(NAME)) throw new Error(`o núcleo lista ${JSON.stringify(names)}`);
    await waitFor(() => document.activeElement === activeView()?.term.textarea, 3000);
    if (document.body.innerHTML.includes(PASSWORD)) throw new Error("a senha ficou na página");
    return `o núcleo lista ${JSON.stringify(names)}; o terminal tem o teclado`;
  });

  await step("senhas: a guardada aparece pelo nome, com a data, Editar e Apagar; Editar renomeia e mantém a senha", async () => {
    key(".sidebar-head-items")?.click();
    const row = await waitFor(() => rowOf(NAME), 10000);
    const since = row.querySelector(".passwords-since")?.textContent ?? "";
    if (!/^desde \d\d\/\d\d \d\d:\d\d$/.test(since)) throw new Error(`a data diz "${since}"`);
    const edit = row.querySelector<HTMLButtonElement>(`button[aria-label="Editar “${NAME}”"]`);
    if (!edit || !row.querySelector(`button[aria-label="Apagar “${NAME}”"]`)) throw new Error("a linha sem Editar ou Apagar");
    edit.click();
    const password = await waitFor(() => (passwordField()?.placeholder === KEEP_IT ? passwordField() : null), 3000);
    if (document.activeElement !== password) throw new Error("editar não levou o teclado à senha");
    if (nameField()?.value !== NAME || password.value !== "") throw new Error(`editar deixou "${nameField()?.value}" e ${password.value.length} letras`);
    if (saveButton()?.disabled !== false) throw new Error("editando, o nome sozinho não bastou");
    type(nameField()!, RENAMED);
    await drawn();
    press(nameField()!, "Enter");
    await closed(waitFor);
    // Renamed with the password empty: the core reads the kept one back from the vault to move it, or refuses.
    const names = await kept();
    if (!names.includes(RENAMED) || names.includes(NAME)) throw new Error(`o núcleo lista ${JSON.stringify(names)}`);
    return `"${NAME}" (${since}) → "${RENAMED}", com a senha lida do cofre de teste`;
  });

  await step("senhas: Apagar tira a senha e diz; Esc fecha o cartão", async () => {
    key(".sidebar-head-items")?.click();
    const remove = await waitFor(() => rowOf(RENAMED)?.querySelector<HTMLButtonElement>(`button[aria-label="Apagar “${RENAMED}”"]`), 10000);
    remove.click();
    const note = await waitFor(() => card()?.querySelector(".passwords-note")?.textContent, 20000);
    if (note !== `“${RENAMED}” foi apagada.`) throw new Error(`o cartão diz "${note}"`);
    await waitFor(() => !rowOf(RENAMED), 5000);
    const names = await kept();
    if (names.includes(RENAMED)) throw new Error(`o núcleo ainda lista ${JSON.stringify(names)}`);
    press(card()!, "Escape");
    await waitFor(() => !card(), 3000);
    await waitFor(() => document.activeElement === activeView()?.term.textarea, 3000);
    return `"${note}"; o núcleo lista ${JSON.stringify(names)}; Esc fechou e o terminal tem o teclado`;
  });
}
