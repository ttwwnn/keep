// The e-mail accounts for the AI (pedido de 05/12/2026): what the core lists, how the form fills itself in for the
// services it knows, and what "Guardar" may send. The card is ui/Email.tsx; the macOS sheet is KeepWindow.askEmail,
// the core `keep ia email` (crates/keep-ia/src/email.rs), which checks every message, whatever the page did.

import type { CoreAnswer } from "./core";

/** An account the AI sends by, as the core lists it: never its password. */
export interface EmailAccount {
  name: string;
  address: string;
  display: string;
  server: string;
  port: number;
  /** "starttls" (the 587) or "tls" (the 465). */
  security: string;
  user: string;
  /** Addresses and "@domains" it may write to, besides its own. */
  allowed: string[];
  /** "Permitir qualquer destinatário". */
  anyone: boolean;
  perHour: number;
  perDay: number;
  sizeMB: number;
  on: boolean;
  isDefault: boolean;
  usedHour: number;
}

/** A mail service the form fills the server in for. */
export interface EmailProvider {
  id: string;
  name: string;
  server: string;
  port: number;
  security: string;
  domains: string[];
  hint: string;
}

/** One attempt from the core's record, which keeps no body and no attachment. */
export interface EmailSent {
  when: string;
  account: string;
  to: string[];
  result: string;
  detail: string;
}

export interface EmailBook {
  accounts: EmailAccount[];
  providers: EmailProvider[];
  sent: EmailSent[];
}

/** What the form holds. */
export interface EmailDraft {
  name: string;
  address: string;
  display: string;
  server: string;
  port: string;
  security: string;
  user: string;
  password: string;
  allowed: string;
  anyone: boolean;
  perHour: string;
  perDay: string;
  sizeMB: string;
}

export const emptyDraft = (): EmailDraft => ({
  name: "",
  address: "",
  display: "",
  server: "",
  port: "587",
  security: "starttls",
  user: "",
  password: "",
  allowed: "",
  anyone: false,
  perHour: "30",
  perDay: "100",
  sizeMB: "10",
});

const text = (v: unknown) => (typeof v === "string" ? v : "");
const number = (v: unknown) => (typeof v === "number" ? v : 0);
const texts = (v: unknown) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

/** The accounts, the services and the last attempts, from `keep ia email contas`. */
export function emailBook(answer: CoreAnswer): EmailBook {
  if (answer.ok !== true) throw new Error(answer.detalhe || "o keep ia não listou as contas de e-mail");
  const list = (v: unknown) => (Array.isArray(v) ? (v as Record<string, unknown>[]) : []);
  const accounts = list(answer.contas).flatMap((item) => {
    if (typeof item.nome !== "string") return [];
    const used = (item.usados ?? {}) as Record<string, unknown>;
    return [
      {
        name: item.nome,
        address: text(item.endereco),
        display: text(item.exibicao),
        server: text(item.servidor),
        port: number(item.porta),
        security: text(item.seguranca) || "starttls",
        user: text(item.usuario),
        allowed: texts(item.permitidos),
        anyone: item.qualquer === true,
        perHour: number(item.por_hora),
        perDay: number(item.por_dia),
        sizeMB: number(item.tamanho_mb),
        on: item.ligada !== false,
        isDefault: item.padrao === true,
        usedHour: number(used.hora),
      },
    ];
  });
  const providers = list(answer.provedores).flatMap((item) =>
    typeof item.id === "string" && typeof item.nome === "string"
      ? [
          {
            id: item.id,
            name: item.nome,
            server: text(item.servidor),
            port: number(item.porta),
            security: text(item.seguranca) || "starttls",
            domains: texts(item.dominios),
            hint: text(item.dica),
          },
        ]
      : [],
  );
  const sent = list(answer.enviados).map((item) => ({
    when: text(item.quando),
    account: text(item.conta),
    to: [...texts(item.para), ...texts(item.cc)],
    result: text(item.resultado),
    detail: text(item.detalhe),
  }));
  return { accounts, providers, sent };
}

/** The service of an address's domain, if the core knows it. */
export function providerFor(address: string, providers: EmailProvider[]): EmailProvider | null {
  const domain = address.trim().toLowerCase().split("@").pop() ?? "";
  return providers.find((p) => p.domains.includes(domain)) ?? null;
}

/** The form of a kept account, to be edited: the password field empty, which keeps the one kept. */
export function draftOf(a: EmailAccount): EmailDraft {
  return {
    name: a.name,
    address: a.address,
    display: a.display,
    server: a.server,
    port: String(a.port),
    security: a.security,
    user: a.user === a.address ? "" : a.user,
    password: "",
    allowed: a.allowed.join(", "),
    anyone: a.anyone,
    perHour: String(a.perHour),
    perDay: String(a.perDay),
    sizeMB: String(a.sizeMB),
  };
}

/** What "Guardar" still needs, said as the card says it; the core checks the rest (the address, the server). */
export function missing(d: EmailDraft, editing: string | null): string | null {
  const whole = (s: string) => (/^\d+$/.test(s.trim()) ? Number(s.trim()) : 0);
  if (!d.name.trim()) return "Dê um nome à conta: é por ele que a IA a escolhe.";
  if (!d.address.trim()) return "Diga o endereço do remetente.";
  if (!d.server.trim()) return "Diga o servidor SMTP (o provedor preenche sozinho).";
  const port = whole(d.port);
  if (port < 1 || port > 65535) return "Diga a porta: 587 com STARTTLS, 465 com TLS.";
  if (editing === null && !d.password) return "Digite a senha de aplicativo da conta.";
  if ([d.perHour, d.perDay, d.sizeMB].some((v) => whole(v) < 1)) return "Os limites são números a partir de 1.";
  return null;
}

/** The account as the core keeps it (`keep ia email guardar`, on standard input): the user is the address unless
 * another was typed. */
export function toCore(d: EmailDraft): Record<string, unknown> {
  const address = d.address.trim();
  return {
    nome: d.name.trim(),
    endereco: address,
    exibicao: d.display.trim(),
    servidor: d.server.trim(),
    porta: Number(d.port.trim()),
    seguranca: d.security === "tls" ? "tls" : "starttls",
    usuario: d.user.trim() || address,
    senha: d.password,
    permitidos: d.allowed,
    qualquer: d.anyone,
    por_hora: Number(d.perHour.trim()),
    por_dia: Number(d.perDay.trim()),
    tamanho_mb: Number(d.sizeMB.trim()),
  };
}

/** "05/12 14:03 · Trabalho → a@example.com: enviado", from a line of the record. */
export function describe(s: EmailSent): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}:\d{2})/.exec(s.when);
  const stamp = m ? `${m[3]}/${m[2]} ${m[4]}` : s.when;
  const how = s.result === "enviado" ? "enviado" : `${s.result}: ${s.detail}`;
  return `${stamp} · ${s.account} → ${s.to.join(", ")}: ${how}`;
}

/** Who the account may write to, in a line. */
export function rule(a: EmailAccount): string {
  const who = a.anyone ? "qualquer destinatário" : `para ${[a.address, ...a.allowed].join(", ")}`;
  return `${a.address} · ${who} · até ${a.perHour} por hora e ${a.perDay} por dia (${a.usedHour} na última hora)`;
}
