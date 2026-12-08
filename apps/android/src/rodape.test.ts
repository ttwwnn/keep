import { expect, test } from "vitest";
import { gigabytes, memoryOf, usageLines } from "@keep/ui/usage";
import { ligada, notaDaConta, pedeAutomacao, pedeLigar, pedeMover, problemasDoLua, rotuloDaJanela } from "./rodape";

const GB = 1024 ** 3;

test("a memória de lá: o usado é o total menos o disponível, e o aperto do núcleo vem junto", () => {
  const m = memoryOf({ leitura: { total: 8 * GB, disponivel: 2 * GB, pressao: 2 }, aperto: "pressão de memória em alerta", vivas: 11, teto: 11 });
  expect(m).toEqual({ used: 6 * GB, total: 8 * GB, percent: 75, tight: "pressão de memória em alerta", live: 11, ceiling: 11 });
  expect(memoryOf({ leitura: { total: 8 * GB, disponivel: 6 * GB }, aperto: null })?.tight).toBeNull();
  // Nothing measured, or an older core: no bar.
  expect(memoryOf({ ok: false })).toBeNull();
  expect(memoryOf({ leitura: { total: 0, disponivel: 0 } })).toBeNull();
});

test("a memória de lá: o usado é o do medidor do Mac, que acompanha os programas, e muda de uma leitura para a outra", () => {
  // Two readings 30 s apart as a Mac gave them (18:08:39 and 18:09:16 of 08/12): the total less the available barely
  // moved (5,1 → 5,3 GB) while the Mac's bar went from 4,8 to 6,1 GB.
  const primeira = memoryOf({ leitura: { total: 8 * GB, disponivel: 2.89 * GB, usado: 4.78 * GB } });
  const segunda = memoryOf({ leitura: { total: 8 * GB, disponivel: 2.66 * GB, usado: 6.05 * GB } });
  expect(primeira?.used).toBe(4.78 * GB);
  expect(segunda?.used).toBe(6.05 * GB);
  expect(primeira && gigabytes(primeira.used)).toBe("4,8 GB");
  expect(segunda && gigabytes(segunda.used)).toBe("6,1 GB");
  // Never past the total, never below nothing.
  expect(memoryOf({ leitura: { total: 8 * GB, disponivel: 0, usado: 9 * GB } })?.percent).toBe(100);
  expect(memoryOf({ leitura: { total: 8 * GB, disponivel: 0, usado: -1 } })?.used).toBe(0);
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

test("os interruptores pedem a forma única que o núcleo do app deixa passar (nucleo/src/ia.rs)", () => {
  expect(pedeLigar("claude:conta", false)).toEqual(["ia", "ordem", "desligar", "claude:conta", "--json"]);
  expect(pedeLigar("claude:conta", true, true)).toEqual(["ia", "ordem", "ligar", "claude:conta", "--fable", "--json"]);
  expect(pedeMover("gpt:principal", -1)).toEqual(["ia", "ordem", "mover", "gpt:principal", "cima", "--por=setas", "--json"]);
  expect(pedeMover("gpt:principal", 1)[4]).toBe("baixo");
  expect(pedeAutomacao("pr-agent", false)).toEqual(["ia", "automacao", "pr-agent", "desligar", "--json"]);
});

test("a conta ligada: o juízo do núcleo vale antes da chavinha", () => {
  const l = (desligada: boolean | undefined, off: boolean | undefined) =>
    ({ account: { off }, desligada }) as unknown as Parameters<typeof ligada>[0];
  expect(ligada(l(undefined, undefined))).toBe(true);
  expect(ligada(l(undefined, true))).toBe(false);
  expect(ligada(l(true, false))).toBe(false);
  expect(ligada(l(false, true))).toBe(true);
});

test("os problemas do config.lua só quando ele existe", () => {
  expect(problemasDoLua({ existe: true, problemas: ["linha 3: keep.ao recebe uma função", 7] })).toEqual(["linha 3: keep.ao recebe uma função"]);
  expect(problemasDoLua({ existe: false, problemas: ["x"] })).toEqual([]);
  expect(problemasDoLua({ ok: false })).toEqual([]);
});
