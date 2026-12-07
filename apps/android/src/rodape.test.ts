import { expect, test } from "vitest";
import { memoryOf, usageLines } from "@keep/ui/usage";
import { notaDaConta, rotuloDaJanela } from "./rodape";

const GB = 1024 ** 3;

test("a memória de lá: o usado é o total menos o disponível, e o aperto do núcleo vem junto", () => {
  const m = memoryOf({ leitura: { total: 8 * GB, disponivel: 2 * GB, pressao: 2 }, aperto: "pressão de memória em alerta", vivas: 11, teto: 11 });
  expect(m).toEqual({ used: 6 * GB, total: 8 * GB, percent: 75, tight: "pressão de memória em alerta", live: 11, ceiling: 11 });
  expect(memoryOf({ leitura: { total: 8 * GB, disponivel: 6 * GB }, aperto: null })?.tight).toBeNull();
  // Nothing measured, or an older core: no bar.
  expect(memoryOf({ ok: false })).toBeNull();
  expect(memoryOf({ leitura: { total: 0, disponivel: 0 } })).toBeNull();
});

test("as contas na ordem de lá, sem as linhas que não se leem", () => {
  const conta = (alias: string, engine = "claude") => ({ account: { engine, key: alias, alias }, reading: null, measuredAt: null, problem: null });
  const r = { versao: 1, _saida: 0, ok: true, linhas: [conta("a"), { account: { engine: "outro", key: "x", alias: "x" } }, null, conta("b", "codex")] };
  expect(usageLines(r).map((l) => l.account.alias)).toEqual(["a", "b"]);
  expect(usageLines({ versao: 1, _saida: 1, ok: false, linhas: [conta("a")] })).toEqual([]);
});

test("a janela diz quanto e quando reinicia; a conta diz por que não roda", () => {
  const agora = Date.UTC(2026, 11, 7, 18, 0);
  expect(rotuloDaJanela("5h", 42.4, agora / 1000 + 2 * 3600 + 10 * 60, agora)).toBe("5h 42%, reinicia em 2h10");
  expect(rotuloDaJanela("7d", 100, null, agora)).toBe("7d 100%");
  const linha = (extra: object, account: object = {}) =>
    ({ account: { engine: "claude", key: "k", alias: "a", aliases: [], email: null, plan: null, isActive: false, isPreferred: false, warning: null, orderKey: "claude:a", hasToken: true, ...account }, reading: null, measuredAt: null, problem: null, ...extra }) as Parameters<typeof notaDaConta>[0];
  expect(notaDaConta(linha({ desligada: true }))).toBe("desligada");
  expect(notaDaConta(linha({}, { off: true }))).toBe("desligada");
  expect(notaDaConta(linha({ problem: "login vencido" }))).toBe("login vencido");
  expect(notaDaConta(linha({ reading: { windows: [], limitReached: true } }))).toBe("no limite");
  expect(notaDaConta(linha({}))).toBeNull();
});
