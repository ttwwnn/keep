// The control of the phone by a computer in the emulator (tools/android-e2e-controle.sh gives the emulator, the code
// `keep host parear` showed and the test's folder): the app paired and its key sent there through the page's own
// commands, then `keep celular` here, as the Claude of a Mac uses it, on each network the phone can be on.

import { execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { readFileSync, statSync, writeFileSync } from "node:fs";

import { inspetor } from "./android-inspetor.mjs";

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

const { avalia, invoca, fecha } = await inspetor(adb, PACOTE);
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
/** The control's notification in the drawer, as Android keeps it: its importance, when it was last posted, and its
 *  buttons; null without one. */
function aviso() {
  const registros = adb("shell", "dumpsys", "notification", "--noredact").split(/(?=NotificationRecord\()/);
  const r = registros.find((x) => x.startsWith("NotificationRecord(") && x.includes(`pkg=${PACOTE} `) && x.includes(" tag=controle "));
  return r && { importancia: r.match(/ importance=(\d)/)?.[1], posto: r.match(/mUpdateTimeMs=(\d+)/)?.[1], desliga: r.includes('"Desligar"') };
}
/** The notification there (or gone) within `segundos`. */
async function avisoAte(descricao, ha, segundos) {
  const fim = Date.now() + segundos * 1000;
  while (Boolean(aviso()) !== ha) {
    if (Date.now() > fim) throw new Error(`${segundos} s e ${descricao}`);
    await dorme(300);
  }
}
/** What went wrong with the notification, all told at the end: each rule of it is checked on its own. */
const falhas = [];
async function confere(descricao, f) {
  try {
    await f();
    passo(descricao);
  } catch (e) {
    falhas.push(`${descricao}: ${e.message}`);
    console.log(`    FALHOU: ${falhas.at(-1)}`);
  }
}
function exigeAviso(certo, texto) {
  if (!certo) throw new Error(texto);
}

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
if (aviso()) throw new Error("um aviso do controle com ele fechado");
passo(`fechado no Wi-Fi “${noWifi.wifi}”, fora da lista`);

await invoca("privados_do_controle", { privados: [noWifi.wifi] });
await controleAte("o controle aberto no Wi-Fi privado", (c) => c.aberto);
const estado = exige("no Wi-Fi privado", celular("estado"), 0);
if (!estado.saida.includes("Controle aberto") || !estado.saida.includes("(privado)")) throw new Error(`o estado: ${estado.saida}`);
passo("aberto no Wi-Fi privado");
await confere("aberto e sem uso, também com o estado pedido, nenhum aviso", async () => {
  await dorme(2000);
  exigeAviso(!aviso(), "há um aviso na gaveta");
});

adb("shell", "input", "keyevent", "KEYCODE_WAKEUP");
const tela = exige("a tela", celular("tela"), 0).saida;
if (!tela.includes(`== app ${PACOTE}`)) throw new Error(`a tela sem o app do Keep: ${tela.slice(0, 600)}`);
passo(`a tela em texto (${tela.split("\n").length} linhas)`);
let primeiro;
await confere("em uso, um aviso sem som nem pop-up (importância baixa), com Desligar", async () => {
  await avisoAte("nenhum aviso", true, 5);
  primeiro = aviso();
  exigeAviso(primeiro.importancia === "2" && primeiro.desliga, JSON.stringify(primeiro));
});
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
exige("um toque fora da tela", celular("tocar", "99999", "5"), 1);
exige("um toque", celular("tocar", "540", "1200"), 0);
const ultimo = Date.now();
passo("um toque, e um fora da tela recusado");
await confere("os pedidos seguintes do mesmo uso não refazem o aviso", async () => {
  await dorme(1000);
  exigeAviso(aviso()?.posto === primeiro?.posto, "o aviso foi posto de novo");
});
await confere("o estado pedido não refaz o aviso nem o prolonga: ele sai 1 min depois do último uso", async () => {
  await dorme(ultimo + 45_000 - Date.now());
  const antes = aviso()?.posto;
  exige("o estado", celular("estado"), 0);
  await dorme(1000);
  exigeAviso(antes && aviso()?.posto === antes, "o aviso saiu antes de 1 min ou foi posto de novo");
  await avisoAte("o aviso segue na gaveta", false, (ultimo + 75_000 - Date.now()) / 1000);
});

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

exige("a tela, antes de fechar", celular("tela"), 0);
await confere("um uso novo avisa de novo", () => avisoAte("nenhum aviso", true, 5));
await invoca("privados_do_controle", { privados: [] });
await controleAte("o controle fechado sem Wi-Fi privado", (c) => !c.aberto);
await confere("o controle que fecha tira o aviso na hora", () => avisoAte("o aviso ficou com o controle fechado", false, 5));
exige("o Wi-Fi tirado da lista", celular("estado"), 4);
await invoca("privados_do_controle", { privados: [noWifi.wifi] });
await controleAte("o controle aberto de novo", (c) => c.aberto);

await confere("o aviso bloqueado nos ajustes do Android: nada lê nem toca", async () => {
  adb("shell", "am", "start", "-a", "android.settings.CHANNEL_NOTIFICATION_SETTINGS",
    "--es", "android.provider.extra.APP_PACKAGE", PACOTE, "--es", "android.provider.extra.CHANNEL_ID", "controle");
  await dorme(3000);
  const ajustes = exige("os ajustes do aviso", celular("tela"), 0).saida;
  const chave = ajustes.match(/^- \[chave\].* @(\d+),(\d+)$/m)?.slice(1);
  exigeAviso(chave, `sem a chave do aviso na tela:\n${ajustes}`);
  exige("bloquear o aviso", celular("tocar", ...chave), 0);
  await dorme(1500);
  const r = celular("tela");
  adb("shell", "input", "tap", ...chave);
  await dorme(1500);
  // Refused, or the channel already closed: a change of the network weighs it again, and finds the notice blocked.
  exigeAviso((r.codigo === 1 && r.erro.includes("estão desligadas")) || r.codigo === 4, `a tela lida sem aviso: saída ${r.codigo} ${r.erro}`);
  await controleAte("o controle aberto com o aviso permitido", (c) => c.aberto);
  exige("a tela, com o aviso permitido", celular("tela"), 0);
  await avisoAte("permitido de novo, nenhum aviso", true, 5);
});
adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);

// The app's own screen says it is open, with no notification needed, and turns it off there.
await avalia(`[...document.querySelectorAll("button")].find((b) => b.textContent === "Controle pelo computador").click()`);
let dita = "";
for (let i = 0; i < 20 && !dita.startsWith("Aberto: "); i++) {
  await dorme(300);
  dita = (await avalia(`document.querySelector("p[role=status]")?.textContent ?? ""`)) ?? "";
}
if (!dita.startsWith("Aberto: ")) throw new Error(`a tela do app não diz que o controle está aberto: ${dita}`);
passo(`a tela do app diz: ${dita}`);
exige("a tela, antes de desligar", celular("tela"), 0);
await avisoAte("nenhum aviso", true, 5);
await avalia(`document.querySelector("button.chave[role=switch][aria-checked=true]").click()`);
await controleAte("o controle desligado", (c) => !c.ligado && !c.aberto);
if (adb("shell", "settings", "get", "secure", "enabled_accessibility_services").includes("ControleServico")) {
  throw new Error("o serviço seguiu na Acessibilidade");
}
exige("desligado", celular("estado"), 4);
await avisoAte("o aviso ficou depois de desligar", false, 6);
passo("desligado pelo app: fora da Acessibilidade, sem aviso, sem resposta");
fecha();
if (falhas.length) throw new Error(`o aviso do controle:\n${falhas.join("\n")}`);
