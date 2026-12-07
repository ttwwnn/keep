// The passwords for the AI (pedidos de 04/12/2026): what the core lists, and what "Guardar" may ask for. The card is
// ui/Passwords.tsx; the macOS sheet is KeepWindow.askPassword, the core `keep ia senha` (crates/keep-ia/src/senha.rs).

import type { CoreAnswer } from "./core";

/** A password kept for the AI: what it is for and since when. Never its value. */
export interface KeptPassword {
  name: string;
  since: string;
}

/** The kept ones, from `keep ia senha listar`. */
export function keptPasswords(answer: CoreAnswer): KeptPassword[] {
  if (answer.ok !== true) throw new Error(answer.detalhe || "o keep ia não listou as senhas");
  const list = Array.isArray(answer.senhas) ? answer.senhas : [];
  return list.flatMap((item) => {
    const entry = item as { nome?: unknown; desde?: unknown };
    return typeof entry.nome === "string" ? [{ name: entry.nome, since: typeof entry.desde === "string" ? entry.desde : "" }] : [];
  });
}

/**
 * What "Guardar" asks for, or null while it cannot be pressed: a name, and a password — editing, the name alone, an
 * empty password keeping the one kept.
 */
export function saveRequest(
  name: string,
  password: string,
  editing: string | null,
): { name: string; editing: string | null; password: string } | null {
  const typed = name.trim();
  if (!typed || (editing === null && !password)) return null;
  return { name: typed, editing, password };
}

/** A named host whose server takes only a password the Keep has none for, or that refused the one linked (docs/remoto.md). */
export interface HostPasswordAsk {
  host: string;
  /** The password of the Keep's linked to the host, when one is. */
  linked: string | null;
}

/** What the card says of a host's ask, and the name its field holds: the refused one's, or the host's. */
export function hostAskNote(ask: HostPasswordAsk): { note: string; name: string } {
  if (ask.linked) {
    return {
      note: `${ask.host} recusou a senha “${ask.linked}”. Guarde a certa com o mesmo nome para o Keep tentar de novo.`,
      name: ask.linked,
    };
  }
  return {
    note: `O servidor ${ask.host} só entra com senha. Guarde-a aqui: o Keep a entrega ao ssh ao entrar lá, sem linha de comando nem log.`,
    name: ask.host,
  };
}

/**
 * The hosts' asks, one at a time: each host asked once a run, until a password is given for it (`answered`) — a
 * Cancelar is an answer too — and none while the card is up (`next`).
 */
export class HostAsks {
  private waiting: HostPasswordAsk[] = [];
  private asked = new Set<string>();

  add(asks: HostPasswordAsk[]): void {
    for (const ask of asks) {
      if (!this.asked.has(ask.host) && !this.waiting.some((w) => w.host === ask.host)) this.waiting.push(ask);
    }
  }

  /** The next to ask, now taken as asked; none while `cardUp`. */
  next(cardUp: boolean): HostPasswordAsk | null {
    if (cardUp) return null;
    const ask = this.waiting.shift() ?? null;
    if (ask) this.asked.add(ask.host);
    return ask;
  }

  /** A password was given for `host`: a later refusal asks again. */
  answered(host: string): void {
    this.asked.delete(host);
  }
}
