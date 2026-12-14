// The control of the phone by a computer in the emulator (tools/android-e2e-controle.sh gives the emulator, the code
// `keep host parear` showed and the test's folder): the app paired and its key sent there through the page's own
// commands, then `keep celular` here, as the Claude of a Mac uses it, on each network the phone can be on.

import { execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { readFileSync, statSync, writeFileSync } from "node:fs";

const { ADB, SERIAL, CODIGO, KEEP, PASTA } = process.env;
const PACOTE = "br.ttwwnn.keep";
const SERVICO = `${PACOTE}/${PACOTE}.ControleServico`;
const GUARDADO = `${PASTA}/config/keep/celular.json`;
const adb = (...args) => execFileSync(ADB, ["-s", SERIAL, ...args], { encoding: "utf8" });
const dorme = (ms) => new Promise((ok) => setTimeout(ok, ms));
const passo = (texto) => console.log(`    ${texto}`);

/** `keep celular …` here: its exit code, what it printed, and what it said on the error output. */
function celular(...args) {
  try {
    return { codigo: 0, saida: execFileSync(KEEP, ["celular", ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }), erro: "" };
  } catch (e) {
    return { codigo: e.status, saida: String(e.stdout ?? ""), erro: String(e.stderr ?? "") };
  }
}
function exige(descricao, r, codigo) {
  if (r.codigo !== codigo) throw new Error(`${descricao}: saída ${r.codigo}, não ${codigo}\n${r.saida}${r.erro}`);
  return r;
}

/** The activity in front, as the activity manager says it. */
function daFrente() {
  return adb("shell", "dumpsys", "activity", "activities").match(/ResumedActivity[:=]\s*ActivityRecord\{\S+ \S+ (\S+)/)?.[1] ?? "";
}

async function inspetor() {
  let pid = "";
  for (let i = 0; i < 60 && !pid; i++) {
    try {
      pid = adb("shell", "pidof", PACOTE).trim();
    } catch {}
    if (!pid) await dorme(500);
  }
  if (!pid) throw new Error("o app não está rodando");
  const porta = adb("forward", "tcp:0", `localabstract:webview_devtools_remote_${pid}`).trim();
  let pagina;
  for (let i = 0; i < 60 && !pagina; i++) {
    try {
      pagina = (await (await fetch(`http://127.0.0.1:${porta}/json`)).json()).find((p) => p.type === "page" && p.webSocketDebuggerUrl);
    } catch {}
    if (!pagina) await dorme(500);
  }
  if (!pagina) throw new Error("a WebView não abriu o inspetor (o APK é de depuração?)");
  const ws = new WebSocket(pagina.webSocketDebuggerUrl);
  await new Promise((ok, erro) => {
    ws.onopen = ok;
    ws.onerror = erro;
  });
  let n = 0;
  const pendentes = new Map();
  ws.onmessage = (m) => {
    const r = JSON.parse(m.data);
    if (r.id && pendentes.has(r.id)) {
      pendentes.get(r.id)(r);
      pendentes.delete(r.id);
    }
  };
  const avalia = (expressao) =>
    new Promise((ok, erro) => {
      const id = ++n;
      pendentes.set(id, (r) => {
        if (r.result?.exceptionDetails) erro(new Error(`${expressao}: ${JSON.stringify(r.result.exceptionDetails)}`));
        else ok(r.result?.result?.value);
      });
      ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression: expressao, awaitPromise: true, returnByValue: true } }));
    });
  return { avalia, fecha: () => ws.close() };
}

const { avalia, fecha } = await inspetor();
// The page up, with Tauri's bridge in it: the inspector may come before it.
for (let i = 0; !(await avalia(`typeof window.__TAURI_INTERNALS__?.invoke === "function"`).catch(() => false)); i++) {
  if (i >= 120) throw new Error("a página do app não carregou");
  await dorme(500);
}
/** A command of the app (src-tauri/src/lib.rs), as the page calls it. */
const invoca = (comando, args = {}) =>
  avalia(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(comando)}, ${JSON.stringify(args)})`);
async function controleAte(descricao, teste, segundos = 30) {
  const fim = Date.now() + segundos * 1000;
  let c;
  while (Date.now() < fim) {
    c = await invoca("controle");
    if (teste(c)) return c;
    await dorme(500);
  }
  throw new Error(`${segundos} s sem ${descricao}: ${JSON.stringify(c)}`);
}
/** Whether the notification that says the control is open is in the drawer. */
const avisado = () => adb("shell", "dumpsys", "notification", "--noredact").includes("Controle pelo computador aberto");

console.log("==> o controle pelo computador");
// The emulator's network may still be coming up after the boot: a refused connection is tried again.
let computador;
for (let i = 1; !computador; i++) {
  try {
    computador = await invoca("parear", { texto: CODIGO, senha: null });
  } catch (e) {
    if (i >= 10 || !String(e).includes("sem conexão")) throw e;
    await dorme(3000);
  }
}
passo(`pareado: ${computador.nome}`);
for (const p of ["POST_NOTIFICATIONS", "ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"]) {
  adb("shell", "pm", "grant", PACOTE, `android.permission.${p}`);
}
adb("shell", "cmd", "location", "set-location-enabled", "true");

await invoca("liga_controle", { id: computador.id });
const guardado = JSON.parse(readFileSync(GUARDADO, "utf8")).aparelho;
if (guardado.endereco !== "127.0.0.1" || guardado.porta !== 27185 || Buffer.from(guardado.chave, "base64").length !== 32) {
  throw new Error(`o computador guardou outra coisa: ${JSON.stringify({ ...guardado, chave: "…" })}`);
}
if ((statSync(GUARDADO).mode & 0o777) !== 0o600) throw new Error("a chave do computador não é só do dono");
passo("a chave foi ao computador, num arquivo só do dono");
adb("forward", `tcp:${guardado.porta}`, `tcp:${guardado.porta}`);
exige("com o serviço desligado", celular("estado"), 4);

adb("shell", "settings", "put", "secure", "enabled_accessibility_services", SERVICO);
adb("shell", "settings", "put", "secure", "accessibility_enabled", "1");
// Android binds the service a moment after the setting: until then the screen says it is off.
const noWifi = await controleAte("o serviço ligado e fechado no Wi-Fi fora da lista", (c) =>
  c.ligado && c.emWifi && c.wifi && c.motivo?.includes("não está entre os privados"));
if (noWifi.aberto) throw new Error(`aberto num Wi-Fi fora da lista: ${JSON.stringify(noWifi)}`);
exige("num Wi-Fi fora da lista", celular("estado"), 4);
if (avisado()) throw new Error("o aviso do controle aberto com ele fechado");
passo(`fechado no Wi-Fi “${noWifi.wifi}”, fora da lista`);

await invoca("privados_do_controle", { privados: [noWifi.wifi] });
await controleAte("o controle aberto no Wi-Fi privado", (c) => c.aberto);
const estado = exige("no Wi-Fi privado", celular("estado"), 0);
if (!estado.saida.includes("Controle aberto") || !estado.saida.includes("(privado)")) throw new Error(`o estado: ${estado.saida}`);
if (!avisado()) throw new Error("sem o aviso do controle aberto");
passo("aberto no Wi-Fi privado, com o aviso na gaveta");

adb("shell", "input", "keyevent", "KEYCODE_WAKEUP");
const tela = exige("a tela", celular("tela"), 0).saida;
if (!tela.includes(`== app ${PACOTE}`)) throw new Error(`a tela sem o app do Keep: ${tela.slice(0, 600)}`);
passo(`a tela em texto (${tela.split("\n").length} linhas)`);
const png = `${PASTA}/captura.png`;
exige("a captura", celular("captura", png), 0);
if (readFileSync(png).subarray(0, 8).toString("hex") !== "89504e470d0a1a0a") throw new Error("a captura não é um PNG");
passo(`a captura (${statSync(png).size} bytes)`);
exige("a tecla início", celular("tecla", "inicio"), 0);
for (let i = 0; i < 20 && daFrente().includes(PACOTE); i++) await dorme(300);
if (daFrente().includes(PACOTE)) throw new Error("o início não tirou o Keep da frente");
const aberto = exige("abrir o Keep", celular("abrir", "Keep"), 0);
if (!aberto.saida.includes(PACOTE)) throw new Error(`abriu outro: ${aberto.saida}`);
for (let i = 0; i < 20 && !daFrente().includes(PACOTE); i++) await dorme(300);
if (!daFrente().includes(PACOTE)) throw new Error(`o Keep não voltou à frente: ${daFrente()}`);
passo("o início e o Keep aberto de novo pelo nome");
exige("um toque", celular("tocar", "540", "1200"), 0);
exige("um toque fora da tela", celular("tocar", "99999", "5"), 1);
passo("um toque, e um fora da tela recusado");

const certa = guardado.chave;
writeFileSync(GUARDADO, JSON.stringify({ aparelho: { ...guardado, chave: randomBytes(32).toString("base64") } }), { mode: 0o600 });
const outra = exige("com outra chave", celular("estado"), 1);
if (!outra.erro.includes("não confere")) throw new Error(`outra chave: ${outra.erro}`);
writeFileSync(GUARDADO, JSON.stringify({ aparelho: { ...guardado, chave: certa } }), { mode: 0o600 });
passo("um pedido com outra chave recusado");

adb("shell", "svc", "wifi", "disable");
await controleAte("o controle aberto nos dados móveis", (c) => !c.emWifi && c.aberto && c.rede === "dados móveis");
exige("nos dados móveis", celular("estado"), 0);
adb("shell", "svc", "wifi", "enable");
await controleAte("o Wi-Fi de volta", (c) => c.emWifi && c.wifi && c.aberto);
passo("aberto nos dados móveis");

await invoca("privados_do_controle", { privados: [] });
await controleAte("o controle fechado sem Wi-Fi privado", (c) => !c.aberto);
exige("o Wi-Fi tirado da lista", celular("estado"), 4);
await invoca("privados_do_controle", { privados: [noWifi.wifi] });
await controleAte("o controle aberto de novo", (c) => c.aberto);

if (!(await invoca("desliga_controle"))) throw new Error("o desligar não achou o serviço ligado");
await controleAte("o controle desligado", (c) => !c.ligado && !c.aberto);
if (adb("shell", "settings", "get", "secure", "enabled_accessibility_services").includes("ControleServico")) {
  throw new Error("o serviço seguiu na Acessibilidade");
}
exige("desligado", celular("estado"), 4);
for (let i = 0; i < 20 && avisado(); i++) await dorme(300);
if (avisado()) throw new Error("o aviso ficou depois de desligar");
passo("desligado pelo app: fora da Acessibilidade, sem aviso, sem resposta");
fecha();
