// Stand-ins for the AI layer in the end-to-end run (run.ps1), so the footer,
// the tabs' menu and the worktrees in the close question are exercised on a
// real Windows without anybody's account:
//
//   node ia-falso.mjs casa <dir>        a made-up home: two Claude logins (the
//                                       global one and a login folder of the
//                                       Keep's) and a GPT one
//   node ia-falso.mjs servidor <file>   the services the core asks — owners and
//                                       usage — on 127.0.0.1; the port goes in <file>
//   node ia-falso.mjs keep <args…>      `keep` for the app (KEEP_IA_BIN, through
//                                       keep-falso.cmd): the real core
//                                       (KEEP_E2E_REAL_KEEP) answers everything it
//                                       knows; this run's worktree, which no
//                                       conversation made, is added to its answer
//                                       for the tab the check names, so the move to
//                                       the Recycle Bin is exercised; a question the
//                                       core does not know yet (exit 2) is answered
//                                       as docs/ia.md says. State in
//                                       KEEP_E2E_FAKE_STATE, every call in
//                                       <state>.chamadas.log.
//
// The tokens are made up and the services answer only on this machine.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const [mode, ...rest] = process.argv.slice(2);
const DAY = 24 * 3600 * 1000;

function write(file, content) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, typeof content === "string" ? content : JSON.stringify(content, null, 2));
}

function home(dir) {
  fs.mkdirSync(path.join(dir, ".claude", "jev"), { recursive: true });
  const until = Date.now() + DAY;
  const login = (token) => ({
    claudeAiOauth: {
      accessToken: token,
      refreshToken: `r-${token}`,
      expiresAt: until,
      rateLimitTier: "default_claude_max_20x",
      subscriptionType: "max",
    },
  });
  write(path.join(dir, ".claude", ".credentials.json"), login("tok-ana"));
  const own = path.join(dir, ".claude", "contas", "fixas", "k-e2e0001");
  write(path.join(own, ".credentials.json"), login("tok-bia"));
  write(path.join(own, "keep.json"), { versao: 1, apelido: "trabalho", email: "bia@exemplo.com", uuid: "u-2", criadaEm: Date.now() });
  // An account the Keep knows with no login of its own yet: a tab put on it
  // makes the core open the login, and the switch waits for it.
  const pending = path.join(dir, ".claude", "contas", "fixas", "k-e2e0002");
  write(path.join(pending, "keep.json"), { versao: 1, apelido: "semlogin", email: "carla@exemplo.com", uuid: "u-3", criadaEm: Date.now() });
  const part = (o) => Buffer.from(JSON.stringify(o)).toString("base64url");
  const claims = {
    exp: Math.floor(until / 1000),
    "https://api.openai.com/profile": { email: "ana@exemplo.com" },
    "https://api.openai.com/auth": { chatgpt_account_id: "acct-1", chatgpt_plan_type: "pro" },
  };
  const token = `${part({ alg: "none" })}.${part(claims)}.x`;
  write(path.join(dir, ".codex", "auth.json"), { tokens: { access_token: token, id_token: token, account_id: "acct-1" } });
}

function serve(portFile) {
  const owners = { "tok-ana": ["u-1", "ana@exemplo.com"], "tok-bia": ["u-2", "bia@exemplo.com"] };
  const iso = (ms) => new Date(Date.now() + ms).toISOString();
  const usage = {
    "tok-ana": {
      five_hour: { utilization: 42, resets_at: iso(2 * 3600_000 + 13 * 60_000) },
      seven_day: { utilization: 63, resets_at: iso(3 * DAY) },
      limits: [{ kind: "weekly_scoped", percent: 18, resets_at: iso(3 * DAY), scope: { model: { display_name: "Fable" } } }],
    },
    "tok-bia": {
      five_hour: { utilization: 96, resets_at: iso(40 * 60_000) },
      seven_day: { utilization: 100, resets_at: iso(DAY + 5 * 3600_000) },
    },
  };
  const server = http.createServer((request, response) => {
    const token = (request.headers.authorization ?? "").replace(/^Bearer\s+/i, "");
    const send = (status, body) => {
      response.writeHead(status, { "Content-Type": "application/json" });
      response.end(body === undefined ? "" : JSON.stringify(body));
    };
    const route = (request.url ?? "").split("?")[0];
    if (route === "/openrouter/credits") return send(200, { data: { total_credits: 10, total_usage: 1 } });
    if (route === "/openrouter/key") return send(200, { data: { usage: 0.5, limit: 2 } });
    if (route.startsWith("/ptax/")) return send(200, { value: [{ cotacaoVenda: 5, dataHoraCotacao: iso(0).slice(0, 10) + " 13:00:00" }] });
    if (route.endsWith("/profile")) {
      const owner = owners[token];
      return owner ? send(200, { account: { uuid: owner[0], email_address: owner[1] } }) : send(401);
    }
    if (route.endsWith("/claude")) return usage[token] ? send(200, usage[token]) : send(401);
    if (route.endsWith("/codex")) {
      if (request.headers["chatgpt-account-id"] !== "acct-1") return send(403);
      const now = Math.floor(Date.now() / 1000);
      return send(200, {
        rate_limit: {
          limit_reached: false,
          primary_window: { used_percent: 30, limit_window_seconds: 18000, reset_at: now + 3 * 3600 },
          secondary_window: { used_percent: 12, limit_window_seconds: 604800, reset_at: now + 5 * 86400 },
        },
      });
    }
    send(404);
  });
  server.listen(0, "127.0.0.1", () => write(portFile, String(server.address().port)));
}

// ------------------------------------------------------------------ the stand-in core

/** The birth of the made-up worktree, past what a JavaScript number holds: it must come back exact. */
const BORN = "1791000000123456789";

function options(args) {
  const out = {};
  for (const a of args) {
    if (!a.startsWith("--")) continue;
    const [name, ...value] = a.slice(2).split("=");
    out[name] = value.join("=");
  }
  return out;
}

const label = (key) => (key === "claude:ordem" ? "Claude (ordem de prioridade)" : `${key.startsWith("gpt:") ? "GPT" : "Claude"} · ${key.split(":")[1]}`);

// The tabs put to sleep in this run, as the core lists them (`restauro adormecidas`).
const sleepers = (state) =>
  (state.dormentes ?? []).map((w) => ({ workspace: w.slice(0, w.lastIndexOf(":")), aba: Number(w.slice(w.lastIndexOf(":") + 1)) }));

function answer(args, state) {
  const [area, command, ...more] = args;
  const opts = options(args);
  if (area === "ia" && command === "abas") {
    const ia = Object.entries(state.abas ?? {}).map(([where, tab]) => {
      const at = where.lastIndexOf(":");
      return { workspace: where.slice(0, at), aba: Number(where.slice(at + 1)), vinculo: "exato", pid: 0, conversa: null, ...tab };
    });
    return [0, { ok: true, keepd: { pid: 0, inicioMs: 0 }, exato: true, ia }];
  }
  if (area === "ia" && command === "trocar") {
    const where = `${opts.ws}:${opts.aba}`;
    state.ocupada ??= {};
    if (state.ocupada[where] && !("interromper" in opts)) {
      return [1, { ok: false, motivo: "ocupada", detalhe: "A aba está trabalhando." }];
    }
    delete state.ocupada[where];
    state.abas ??= {};
    const key = opts.para;
    state.abas[where] = {
      agente: key.startsWith("gpt:") ? "codex" : "claude",
      conta: key,
      atual: key === "claude:ordem" ? "claude:ana" : key,
    };
    return [0, { ok: true, feito: `retomou ${label(key)}` }];
  }
  if (area === "ia" && command === "entrar") {
    return [0, { ok: true, ws: opts.ws, aba: state.abaLogin ?? 1 }];
  }
  if (area === "ia" && command === "sincronizar") {
    return [0, { ok: true, estado: "feito", alvo: null, alteradas: [], pendentes: [] }];
  }
  if (area === "ia" && command === "renovar") {
    return [0, { ok: true, estado: "feito", renovados: [], falhas: [] }];
  }
  if (area === "worktrees" && command === "listar") {
    const targets = more.filter((a) => !a.startsWith("--") && a.includes(":"));
    const wanted = state.worktreeAlvo;
    const mine =
      wanted &&
      state.caminhoWorktree &&
      targets.some((t) => {
        const at = t.lastIndexOf(":");
        return t.slice(0, at) === wanted.workspace && t.slice(at + 1).split(",").map(Number).includes(wanted.aba);
      });
    const body = {
      ok: true,
      abas: targets.map((alvo) => ({ alvo, pids: [] })),
      lixeira: mine
        ? [{ caminho: state.caminhoWorktree, ramo: "e2e-wt", head: "abc1234", alteracoes: 1, commits_so_aqui: 1, processos: [], nasceu_ns: "@BORN@" }]
        : [],
      mantidas: [],
      avisos: [],
    };
    return [0, body];
  }
  if (area === "worktrees" && command === "preparar") {
    const at = args.indexOf("--nasceu");
    const born = at >= 0 ? args[at + 1] : "";
    if (born !== BORN) return [0, { ok: false, motivo: `nascimento diferente do listado: ${born}` }];
    state.preparado = more[0];
    return [0, { ok: true }];
  }
  if (area === "worktrees" && command === "concluir") {
    state.concluido = { caminho: more[0], destino: more[1] };
    return [0, { ok: true }];
  }
  if (area === "worktrees" && command === "indexar") return [0, { ok: true }];
  if (area === "restauro" && command === "adormecidas") return [0, { abas: sleepers(state) }];
  // The restart's tabs and the conversations a drop stopped, which the app asks of the core on their clocks: nothing
  // to bring back and nothing stopped, as an idle core says it.
  if (area === "restauro") return [0, { restaurar: { origem: null, abas: 0, conversas: 0, falhas: [], motivo: "nada a restaurar" } }];
  if (area === "continuar") return [0, { conversas: [], ignoradas: [], enviadas: 0, confirmadas: 0 }];
  return [2, { ok: false, motivo: "uso", detalhe: `keep (falso): pedido desconhecido: ${args.join(" ")}` }];
}

const samePath = (a, b) => !!a && !!b && a.replace(/\//g, "\\").toLowerCase() === b.replace(/\//g, "\\").toLowerCase();

/** `body`, holding `lock`: a file only one call can create. One a call that died left behind gives way after 2 s. */
function exclusive(lock, body) {
  for (;;) {
    try {
      fs.closeSync(fs.openSync(lock, "wx"));
      break;
    } catch (error) {
      if (error.code !== "EEXIST") throw error;
      try {
        if (Date.now() - fs.statSync(lock).mtimeMs > 2000) fs.rmSync(lock, { force: true });
      } catch {}
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 5);
    }
  }
  try {
    return body();
  } finally {
    fs.rmSync(lock, { force: true });
  }
}

function core(args) {
  const stateFile = process.env.KEEP_E2E_FAKE_STATE;
  const log = (line) => stateFile && fs.appendFileSync(`${stateFile}.chamadas.log`, `${line}\n`);
  log(args.join(" "));
  const load = () => {
    try {
      return JSON.parse(fs.readFileSync(stateFile, "utf8"));
    } catch {
      return {};
    }
  };
  const state = load();
  const before = Object.fromEntries(Object.entries(state).map(([key, value]) => [key, JSON.stringify(value)]));
  const reply = (code, body) => {
    // Only what this call changed, onto the file as it is now, swapped in whole: the app asks several things of the
    // core at once, and a call that wrote back all it had read undid another's (27/10: an `acordar` took away the
    // `concluido` that the `concluir` just before it had written).
    const changed = Object.keys(state).filter((key) => JSON.stringify(state[key]) !== before[key]);
    if (stateFile && changed.length > 0) {
      exclusive(`${stateFile}.lock`, () => {
        const now = load();
        for (const key of changed) now[key] = state[key];
        const temp = `${stateFile}.${process.pid}`;
        fs.writeFileSync(temp, JSON.stringify(now, null, 2));
        fs.renameSync(temp, stateFile);
      });
    }
    process.stdout.write(JSON.stringify({ versao: 1, ...body }).replace('"@BORN@"', BORN) + "\n");
    process.exit(code);
  };
  // This run's worktree is the stand-in's own: preparing and concluding it
  // is recorded here, whatever the core knows.
  const [area, command, subject] = args;
  if (area === "worktrees" && ["preparar", "concluir"].includes(command) && samePath(subject, state.caminhoWorktree)) {
    return reply(...answer(args, state));
  }
  // The stand-ins' conversations have no transcript for the real core to close: a tab put to sleep on the person's word
  // (the zzz) and woken (the tab shown) are recorded here, and the real core's list of the sleeping gets them added.
  const value = (flag) => args[args.indexOf(flag) + 1];
  const sleeper = (ws, aba) => `${ws}:${aba}`;
  if (area === "restauro" && command === "adormecer" && args.includes("--agora")) {
    const where = sleeper(value("--agora"), value("--aba"));
    state.dormentes = [...new Set([...(state.dormentes ?? []), where])];
    return reply(0, { adormecidas: 1, abas: [{ aba: where.replace(":", "#"), situacao: "adormecida (parada há 0 h)" }] });
  }
  if (area === "restauro" && command === "acordar") {
    const where = sleeper(value("--workspace"), value("--aba"));
    if ((state.dormentes ?? []).includes(where)) {
      state.dormentes = state.dormentes.filter((w) => w !== where);
      return reply(0, { acordadas: 1, falhas: [] });
    }
  }
  const real = process.env.KEEP_E2E_REAL_KEEP;
  // What the app hands on standard input (a password for `ia senha guardar`, an account for `ia email guardar`) goes
  // on to the real core as it came, and nowhere else: the log above has the arguments only.
  const input = area === "ia" && args[2] === "guardar" ? fs.readFileSync(0) : undefined;
  const run = real && fs.existsSync(real)
    ? spawnSync(real, args, {
        input,
        stdio: [input === undefined ? "ignore" : "pipe", "pipe", "pipe"],
        env: process.env,
        windowsHide: true,
        encoding: "utf8",
      })
    : { status: 2, stdout: "", stderr: "sem o keep de verdade" };
  if (run.status !== 0) log(`  -> ${run.status}: ${(run.stderr ?? "").trim().slice(0, 400)}`);
  if (run.status === 2) return reply(...answer(args, state));
  if (area === "worktrees" && command === "listar" && run.status === 0) {
    // The core's answer, with this run's worktree among the ones that go when
    // the check closes the tab it names.
    try {
      const real = JSON.parse(run.stdout.trim().split("\n").pop());
      const [, canned] = answer(args, state);
      real.lixeira = [...(real.lixeira ?? []), ...(canned.lixeira ?? [])];
      return reply(0, real);
    } catch {
      /* the core's own answer, as it came */
    }
  }
  if (area === "restauro" && command === "adormecidas" && run.status === 0) {
    // The core's list (its own command, on this daemon), with the stand-ins' sleepers among them.
    try {
      const listed = JSON.parse(run.stdout.trim().split("\n").pop());
      return reply(0, { ...listed, abas: [...(listed.abas ?? []), ...sleepers(state)] });
    } catch {
      /* the core's own answer, as it came */
    }
  }
  process.stdout.write(run.stdout ?? "");
  process.exit(run.status ?? 1);
}

if (mode === "casa") home(rest[0]);
else if (mode === "servidor") serve(rest[0]);
else if (mode === "keep") core(rest);
else {
  console.error("uso: node ia-falso.mjs casa <dir> | servidor <arquivo> | keep <args…>");
  process.exit(2);
}
