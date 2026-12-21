import { expect, test } from "vitest";
import { gigabytes, memoryLevel, memoryOf, usageLines } from "@keep/ui/usage";
import css from "./estilo.css?raw";
import { NomeDaConta, barraDaChave, contaDobrada, excluiConta, naColunaDasChaves, ondeALixeira, gastoDoJev, idadeDaConta, idadeDaMemoria, ligada, notaDaConta, pedeAutomacao, pedeLigar, pedeMover, problemasDoLua, rotuloDaJanela } from "./rodape";

const GB = 1024 ** 3;

test("a memória de lá: o usado é o total menos o disponível, e o aperto do núcleo vem junto", () => {
  const m = memoryOf({ leitura: { total: 8 * GB, disponivel: 2 * GB, pressao: 2 }, aperto: "pressão de memória em alerta", vivas: 11, teto: 11 });
  expect(m).toEqual({ used: 6 * GB, total: 8 * GB, percent: 75, tight: "pressão de memória em alerta", live: 11, ceiling: 11, pressure: 2 });
  expect(memoryOf({ leitura: { total: 8 * GB, disponivel: 6 * GB }, aperto: null })?.tight).toBeNull();
  // Nothing measured, or an older core: no bar.
  expect(memoryOf({ ok: false })).toBeNull();
  expect(memoryOf({ leitura: { total: 0, disponivel: 0 } })).toBeNull();
});

test("a cor da barra de RAM é a pressão do kernel, não a parte em uso", () => {
  const com = (pressao: number | undefined, usado: number) => memoryOf({ leitura: { total: 18 * GB, disponivel: 6 * GB, usado: usado * GB, pressao } })!;
  // 13,3 de 18 GB em uso (74%, quase tudo comprimido) com a pressão normal: sem cor.
  expect(memoryLevel(com(1, 14))).toBe("normal");
  expect(memoryLevel(com(2, 10))).toBe("attention");
  expect(memoryLevel(com(4, 10))).toBe("critical");
  // Sem pressão (Windows): a parte em uso, como antes.
  expect(memoryLevel(com(undefined, 14))).toBe("attention");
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
  // At 99% the core already holds it at its limit, as the service refuses there (07h53 de 10/12/2026).
  expect(notaDaConta(linha({ reading: { windows: [{ label: "7d", title: "", percent: 99, resetsAt: null }], limitReached: false }, noLimite: true }))).toBe("no limite");
  expect(notaDaConta(linha({}))).toBeNull();
});

test("os interruptores pedem a forma única que o núcleo do app deixa passar (nucleo/src/ia.rs)", () => {
  expect(pedeLigar("claude:conta", false)).toEqual(["ia", "ordem", "desligar", "claude:conta", "--json"]);
  expect(pedeLigar("claude:conta", true, true)).toEqual(["ia", "ordem", "ligar", "claude:conta", "--fable", "--json"]);
  expect(pedeMover("gpt:principal", -1)).toEqual(["ia", "ordem", "mover", "gpt:principal", "cima", "--por=setas", "--json"]);
  expect(pedeMover("gpt:principal", 1)[4]).toBe("baixo");
  expect(pedeAutomacao("pr-agent", false)).toEqual(["ia", "automacao", "pr-agent", "desligar", "--json"]);
  expect(pedeAutomacao("fechar-abas", true)).toEqual(["ia", "automacao", "fechar-abas", "ligar", "--json"]);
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

test("cada leitura diz a idade: a RAM pela hora em que chegou, cada conta pela medição de lá (pedido de 10/12/2026)", () => {
  const agora = Date.UTC(2026, 11, 10, 10, 53);
  expect(idadeDaMemoria(agora - 3_000, agora)).toBe("lida agora");
  expect(idadeDaMemoria(agora - 12_000, agora)).toBe("lida há 12 s");
  expect(idadeDaMemoria(agora - 5 * 60_000, agora)).toBe("lida há 5 min");
  const linha = (measuredAt: number | null) =>
    ({ account: { engine: "claude", key: "k", alias: "a" }, reading: null, measuredAt, problem: null }) as unknown as Parameters<typeof idadeDaConta>[0];
  // The case of 07h53: a reading 0,7 min old says so, and one kept through an HTTP 429 says how old it is.
  expect(idadeDaConta(linha(agora / 1000 - 42), agora)).toBe("medido há 42 s");
  expect(idadeDaConta(linha(agora / 1000 - 11 * 60), agora)).toBe("medido há 11 min");
  expect(idadeDaConta(linha(null), agora)).toBeNull();
});

test("dobrada, cada conta é uma linha como a do Mac: o lugar e o nome do login, e as duas primeiras janelas, o Fable antes da semana (pedido de 11/12/2026)", () => {
  const janela = (label: string, percent: number) => ({ label, title: "", percent, resetsAt: null });
  const linha = (engine: "claude" | "codex", email: string | null, windows: ReturnType<typeof janela>[]) =>
    ({ account: { engine, key: "k", alias: "a", aliases: [], email, plan: null, isActive: false, isPreferred: false, warning: null, orderKey: "claude:a", hasToken: true }, reading: { windows, limitReached: false }, measuredAt: null, problem: null }) as Parameters<typeof contaDobrada>[0];
  const agora = Date.UTC(2026, 11, 11, 11, 0);
  const dobrada = (l: Parameters<typeof contaDobrada>[0], i: number) => {
    const { curto, janelas } = contaDobrada(l, i, agora);
    return [curto, janelas.map((j) => j.percent)];
  };
  expect(dobrada(linha("claude", "ana@x.com", [janela("7d", 63), janela("Fable", 0)]), 0)).toEqual(["1 · ana", [0, 63]]);
  expect(dobrada(linha("claude", "bia@y.com", [janela("5h", 12), janela("7d", 40), janela("Fable", 5)]), 1)).toEqual(["2 · bia", [12, 5]]);
  // Without an address, the service's name; without a reading, no figures.
  expect(dobrada(linha("codex", null, [janela("7d", 52)]), 2)).toEqual(["3 · GPT", [52]]);
  expect(dobrada({ ...linha("claude", null, []), reading: null }, 3)).toEqual(["4 · Claude", []]);
  // Measured 5 min ago: new. 20 min ago, never, or kept by a failure: old, faded with its age, as on the Mac.
  const medida = (minutos: number | null, problem: string | null = null) => {
    const { velha, idade } = contaDobrada({ ...linha("claude", "ana@x.com", []), measuredAt: minutos === null ? null : agora / 1000 - minutos * 60, problem }, 0, agora);
    return [velha, idade];
  };
  expect(medida(5)).toEqual([false, null]);
  expect(medida(20)).toEqual([true, "há 20 min"]);
  expect(medida(null)).toEqual([true, null]);
  expect(medida(1, "login vencido")).toEqual([true, "há 1 min"]);
  // The Jev: what it spent in 30 days, as the Mac folds it.
  const jev = { credit: null, measuredAt: null, problem: null, pending: null, spent30d: 1.49, cambio: null } as unknown as Parameters<typeof gastoDoJev>[0];
  expect(gastoDoJev(jev)).toMatch(/1[.,]49/);
  expect(gastoDoJev(null)).toBe("sem chave");
});

test("a idade de uma leitura velha fica numa linha pequena sob o nome da conta, que sai inteiro", () => {
  // Beside the figures, "há 39 min" took the name's room and the phone showed "1 ·…" (14/12).
  const nome = NomeDaConta({ curto: "1 · ana", idade: "há 39 min" }) as { props: { class: string; children: { props: { class?: string; children: string } }[] } };
  expect(nome.props.class).toBe("nome");
  expect(nome.props.children.map((f) => [f.props.class ?? null, f.props.children])).toEqual([[null, "1 · ana"], ["idade", "há 39 min"]]);
  const nova = NomeDaConta({ curto: "1 · ana", idade: null }) as { props: { children: unknown[] } };
  expect(nova.props.children.filter(Boolean)).toHaveLength(1);
});

test("aberta, a chave da conta fica na barra de todos os modelos, na coluna das chaves, como no Mac (pedido de 02/12/2026)", () => {
  const coluna = (rotulos: string[], motor: "claude" | "codex") => {
    const barra = barraDaChave(rotulos.map((label) => ({ label })));
    return rotulos.map((r) => naColunaDasChaves(r, barra, motor, rotulos.includes("Fable")));
  };
  // The week of all its models; Fable's switch by Fable's bar; the 5 h bar keeps the column empty.
  expect(coluna(["Fable", "5h", "7d"], "claude")).toEqual(["fable", "vazia", "conta"]);
  expect(coluna(["5h", "7d"], "codex")).toEqual(["vazia", "conta"]);
  // Without the week, the first bar that is not Fable's.
  expect(coluna(["Fable", "5h"], "claude")).toEqual(["fable", "conta"]);
  // Only Fable's bar: the account's switch stays on the name's line.
  expect(barraDaChave([{ label: "Fable" }])).toBeNull();
  expect(coluna(["Fable"], "claude")).toEqual(["fable"]);
  expect(barraDaChave([])).toBeNull();
});

test("a lixeira só com a conta aberta, e a conta só sai depois do sim à pergunta do núcleo (pedido de 04/12/2026)", async () => {
  expect(ondeALixeira(false, "ana@x.com")).toBeNull();
  expect(ondeALixeira(false, null)).toBeNull();
  expect(ondeALixeira(true, "ana@x.com")).toBe("email");
  expect(ondeALixeira(true, null)).toBe("nome");
  const pergunta = { titulo: "Excluir a conta IA·2 do Claude (ana@x.com)?", detalhe: "O Keep apaga o login…", acao: "Excluir Conta" };
  const pedidos: string[][] = [];
  const ia = (ultima: boolean) => async (args: string[]) => {
    pedidos.push(args);
    return args.includes("--seco")
      ? { ok: true, conta: "claude:ana", ultima, pergunta }
      : { ok: true, feito: "A IA·2 (ana@x.com) saiu do Keep." };
  };
  const vistas: unknown[] = [];
  // No: only the question was asked.
  expect(await excluiConta("claude:ana", ia(false), async (p) => (vistas.push(p), false))).toBeNull();
  expect(pedidos).toEqual([["ia", "contas", "excluir", "claude:ana", "--seco", "--json"]]);
  expect(vistas).toEqual([{ chave: "claude:ana", ...pergunta, ultima: false }]);
  // Yes: the deletion, the last of its service with the yes to that, and the core's sentence.
  pedidos.length = 0;
  expect(await excluiConta("claude:ana", ia(true), async () => true)).toBe("A IA·2 (ana@x.com) saiu do Keep.");
  expect(pedidos[1]).toEqual(["ia", "contas", "excluir", "claude:ana", "--ultima", "--json"]);
  // A question the core did not word: nothing asked, nothing deleted.
  pedidos.length = 0;
  const muda = async (args: string[]) => (pedidos.push(args), { ok: false, detalhe: "Não há a conta “claude:ana” no Keep." });
  await expect(excluiConta("claude:ana", muda, async () => true)).rejects.toThrow("Não há a conta");
  expect(pedidos).toHaveLength(1);
});

test("a linha da conta é uma só, aberta ou dobrada: o nome se corta com reticências, e números, chave e setas ficam inteiros (pedido de 15/12/2026)", () => {
  const regra = (seletor: string) => css.match(new RegExp(`(?:^|\\n)${seletor.replace(/[.*>]/g, "\\$&")} \\{([^}]*)\\}`))?.[1] ?? "";
  expect(regra(".rodape .linha-da-conta")).toContain("flex-wrap: nowrap");
  expect(regra(".rodape .linha-da-conta .nome")).toContain("min-width: 0");
  expect(regra(".rodape .linha-da-conta .nome > span")).toMatch(/text-overflow: ellipsis[^]*white-space: nowrap|white-space: nowrap[^]*text-overflow: ellipsis/);
  expect(regra(".rodape .linha-da-conta .controles")).toContain("flex: none");
});
