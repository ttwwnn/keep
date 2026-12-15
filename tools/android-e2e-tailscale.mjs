// Tailscale on and off with the app in the emulator (tools/android-e2e-tailscale.sh gives the stand-in for it, the
// emulator with the app open and the code `keep host parear` showed): what Tailscale is asked as the app opens, goes
// out of sight and closes, and the list that comes by itself once it is up. Every step runs; the failures at the end.

import { execFileSync } from "node:child_process";

import { inspetor } from "./android-inspetor.mjs";

const { ADB, SERIAL, CODIGO, PORTA, TAILSCALE_APK } = process.env;
const PACOTE = "br.ttwwnn.keep";
const TAILSCALE = "com.tailscale.ipn";
const adb = (...args) => execFileSync(ADB, ["-s", SERIAL, ...args], { encoding: "utf8" });
const shell = (comando) => adb("shell", comando);
const dorme = (ms) => new Promise((ok) => setTimeout(ok, ms));

/** What the stand-in was asked, in order, since the log was last cleared. */
const pedidos = () =>
  (shell("logcat -d -v raw -s TailscaleDeMentira:I").match(/\w+_VPN$/gm) ?? []).map((p) => (p === "CONNECT_VPN" ? "liga" : "desliga"));
const ligado = () => shell("ip addr").includes("100.64.7.7/");
const vivo = () => shell(`pidof ${PACOTE} || true`).trim();
const abre = () => shell(`am start -W -n ${PACOTE}/.MainActivity`);
const sai = () => shell("input keyevent KEYCODE_HOME");
/** How long the stand-in takes to come up and to go down. */
const demora = (sobe, desce) => shell(`setprop debug.keep.sobe_ms ${sobe}; setprop debug.keep.desce_ms ${desce}`);
/** Out of the recents, as its screen asks Android to. */
function fecha() {
  const tarefa = shell("am stack list").match(/taskId=(\d+): br\.ttwwnn\.keep\//)?.[1];
  if (!tarefa) throw new Error("o app não está nos recentes");
  shell(`am stack remove ${tarefa}`);
}
/** The alarm that looks whether the app is still in the recents, come due now. */
const ronda = () => shell(`su 0 am broadcast --user 0 -n ${PACOTE}/.FechadoReceptor`);
async function ate(descricao, teste, segundos = 15) {
  for (const fim = Date.now() + segundos * 1000; Date.now() < fim; await dorme(250)) if (await teste()) return;
  throw new Error(`${segundos} s sem ${descricao} (pedidos: ${pedidos().join(", ") || "nenhum"}; ${ligado() ? "ligado" : "desligado"})`);
}
function confere(descricao, certo) {
  if (!certo) throw new Error(`${descricao} (pedidos: ${pedidos().join(", ") || "nenhum"}; ${ligado() ? "ligado" : "desligado"})`);
}

const falhas = [];
async function passo(descricao, faz) {
  try {
    shell("logcat -c");
    await faz();
    console.log(`    ${descricao}`);
  } catch (e) {
    falhas.push(descricao);
    console.log(`    FALHOU: ${descricao}: ${e.message}`);
    const registro = adb("logcat", "-d", "-v", "brief").split("\n")
      .filter((l) => /TailscaleDeMentira|br\.ttwwnn\.keep|AndroidRuntime/.test(l) && !/chromium|WindowManager|AppsFilter|ImeTracker/.test(l));
    console.log(registro.slice(-15).map((l) => `      ${l.slice(0, 220)}`).join("\n"));
  }
}
/** The app open with Tailscale on, long enough for nothing more to be asked of it. */
async function abertoELigado() {
  abre();
  await ate("o Tailscale ligado", ligado);
  await dorme(21_000);
}
async function desligado() {
  await ate("o Tailscale desligado", () => pedidos().at(-1) === "desliga" && !ligado());
}

const barreira = `OUTPUT -d 10.0.2.2 -p tcp --dport ${PORTA} -j REJECT --reject-with tcp-reset`;
console.log("==> o Tailscale com o app");
// One left by a round that was cut short: gone, and the app opened again without it.
shell(`pm uninstall ${TAILSCALE} || true; am force-stop ${PACOTE}`);
abre();
try {
  let pagina = await inspetor(adb, PACOTE);
  await passo("sem o Tailscale no celular, o app abre e pareia, sem vigiar o fechamento", async () => {
    const computador = await pagina.invoca("parear", { texto: CODIGO, senha: null });
    if (!computador?.id) throw new Error("não pareou");
    confere("um serviço do fechamento", !shell(`dumpsys activity services ${PACOTE}`).includes("FechadoServico"));
  });
  pagina.fecha();

  demora(1000, 1000);
  adb("install", "-r", TAILSCALE_APK);
  shell(`appops set ${TAILSCALE} ACTIVATE_VPN allow`);
  await passo("de volta à frente, liga o que estava desligado, uma vez só", async () => {
    sai();
    await dorme(1000);
    await abertoELigado();
    confere("pedidos a mais", pedidos().join() === "liga");
  });
  await passo("atrás de outro app e com a tela apagada, segue ligado", async () => {
    sai();
    await dorme(2000);
    shell("input keyevent KEYCODE_SLEEP");
    await dorme(5000);
    ronda();
    shell("input keyevent KEYCODE_WAKEUP");
    shell("wm dismiss-keyguard");
    abre();
    await dorme(3000);
    confere("pedido com o app nos recentes", pedidos().length === 0 && ligado());
  });
  await passo("fora dos recentes com os avisos desligados, desliga", async () => {
    sai();
    await dorme(1000);
    fecha();
    await desligado();
    await ate("o processo encerrado", () => !vivo());
  });
  await passo("fechado muito depois de sair da frente, já sem processo, desliga na ronda", async () => {
    await abertoELigado();
    sai();
    await dorme(6000);
    shell(`am make-uid-idle ${PACOTE}`);
    shell(`am kill ${PACOTE}`);
    await ate("o processo encerrado", () => !vivo());
    confere("a ronda sem alarme", shell("dumpsys alarm").includes("FechadoReceptor"));
    ronda();
    await dorme(2000);
    confere("desligou com o app nos recentes", !pedidos().includes("desliga") && ligado());
    fecha();
    ronda();
    await desligado();
  });
  await passo("fora dos recentes com os avisos ligados, desliga", async () => {
    shell(`pm grant ${PACOTE} android.permission.POST_NOTIFICATIONS`);
    await abertoELigado();
    pagina = await inspetor(adb, PACOTE);
    await pagina.invoca("vigia", { liga: true });
    pagina.fecha();
    await ate("o serviço dos avisos", () => shell(`dumpsys activity services ${PACOTE}`).includes("VigiaServico"));
    sai();
    await dorme(1000);
    fecha();
    await desligado();
  });
  await passo("fechado e reaberto em seguida, termina ligado", async () => {
    // The app is back well before the closing's request is done.
    demora(1000, 6000);
    await abertoELigado();
    sai();
    await dorme(500);
    fecha();
    await ate("o processo encerrado", () => !vivo());
    abre();
    confere("desligou antes de o app voltar: o passo não provou nada", ligado());
    await ate("a queda do fechamento", () => !ligado());
    await ate("o Tailscale ligado", ligado);
    await dorme(5000);
    confere("não ficou ligado", ligado());
  });
  await passo("com o Tailscale ainda subindo, nenhum erro, e a lista vem sozinha", async () => {
    sai();
    await dorme(500);
    fecha();
    await desligado();
    // Out of the computer's network: its other address refuses, until Tailscale is up.
    shell(`su 0 iptables -I ${barreira}`);
    demora(10_000, 1000);
    abre();
    pagina = await inspetor(adb, PACOTE);
    const texto = () => pagina.avalia("document.body.innerText");
    await ate("o computador na lista", () =>
      pagina.avalia(`(() => { const b = [...document.querySelectorAll("button")].find((x) => x.innerText.includes("computador-de-teste")); b?.click(); return !!b; })()`));
    await ate("o “Conectando a”", async () => (await texto()).includes("Conectando a"), 5);
    let vistos = 0;
    const semErro = async () => {
      const t = await texto();
      const erro = await pagina.avalia(`document.querySelector(".erro")?.innerText ?? ""`);
      if (erro || t.includes("sem conexão")) throw new Error(`um erro na tela: ${erro || t}`);
      vistos++;
      return t;
    };
    while (!ligado()) {
      await semErro();
      await dorme(300);
    }
    shell(`su 0 iptables -D ${barreira}`);
    const subiu = Date.now();
    await ate("a lista", async () => /controle-\d+/.test(await semErro()), 12);
    console.log(`      (${vistos} leituras da tela sem erro; a lista ${((Date.now() - subiu) / 1000).toFixed(1)} s depois de o Tailscale subir)`);
    pagina.fecha();
  });
} finally {
  shell(`su 0 iptables -D ${barreira} 2>/dev/null || true`);
  shell(`pm uninstall ${TAILSCALE} || true`);
}
if (falhas.length) {
  console.log(`FALHOU: ${falhas.length} passo(s)`);
  process.exit(1);
}
