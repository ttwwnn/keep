// The passwords for the AI (pedidos de 04/12/2026): what the core lists, and what "Guardar" may ask for. The card is
// ui/Passwords.tsx; the macOS sheet is KeepWindow.askPassword, the core `keep ia senha` (crates/keep-ia/src/senha.rs).

import type { CoreAnswer } from "./api";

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
