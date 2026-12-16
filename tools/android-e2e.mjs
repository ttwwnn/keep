// The Android app driven as a person would drive it (tools/android-e2e.sh gives the emulator, the code `keep host
// parear` showed, the fingerprint, the workspace and a file of the test's): taps on what the person sees, the keys
// through the WebView's input and through Android's, and what the screen shows read back.
//
// MODO=debug drives the page through the WebView's inspector. MODO=release, for the signed APK, which has none,
// reads the screen as Android's accessibility reads it; xterm.js keeps its rows out of that, so what is typed there
// shows by what it does on the computer: a file written by the tab.

import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { loadavg } from "node:os";
import { basename, dirname, join } from "node:path";

const { ADB, SERIAL, APK, CODIGO, IMPRESSAO, WORKSPACE, MARCA, ANEXO_NOME, ANEXO_LOCAL, KEEP, MODO = "debug" } = process.env;
/** The dex that puts an image in Android's clipboard (tools/CopiaImagem.java), on the emulator. */
const { COPIA_IMAGEM } = process.env;
/** How long the computer has been idle, as the bridges there read it (tools/android-e2e.sh): somebody at it. */
/** The computer whose sshd takes only a password (tools/android-e2e.sh): its port, host key, authorized_keys and
 *  password, the test's own. */
const { PORTA_SENHA, CHAVE_SENHA, CHAVES_SENHA, SENHA_TESTE } = process.env;
/** What the Mac app's stand-in (tools/android-e2e.sh) got from `keep ia senha aprovar`: the asks, and the closings. */
const { PERGUNTAS } = process.env;
const PACOTE = "br.ttwwnn.keep";
/** While the history slides, the most of the frames that may miss their time (dumpsys gfxinfo's "Janky frames") and the
 *  time 90% of them must be drawn in: measured with the Mac's GPU (before the fix, 55% and 117 ms; after, 31% and
 *  34 ms). With a software GPU (KEEP_E2E_GPU=swiftshader_indirect) every frame is late, and only the slide counts. */
const COM_GPU = (process.env.KEEP_E2E_GPU ?? "host") === "host";
const LENTOS_MAX = COM_GPU ? 45 : 100;
const P90_MAX = COM_GPU ? 80 : Infinity;
const adb = (...args) => execFileSync(ADB, ["-s", SERIAL, ...args], { encoding: "utf8" });
const dorme = (ms) => new Promise((ok) => setTimeout(ok, ms));
const passo = (texto) => console.log(`    ${texto}`);

/** Whether the app's window is kept from captures: FLAG_SECURE, as the window manager says it. */
function protegida() {
  const janelas = adb("shell", "dumpsys", "window", "windows");
  const blocos = janelas.split(/\n(?=  Window #)/).filter((b) => b.includes(`${PACOTE}/`));
  return blocos.some((b) => {
    // Samsung's window dump uses a hexadecimal mask instead of names.
    const hex = b.match(/\bfl=(?:0x)?([0-9a-f]+)\b/i)?.[1];
    return /fl=[^\n]*\bSECURE\b/.test(b) || (parseInt(hex ?? "0", 16) & 0x2000) !== 0;
  });
}
async function esperaProtecao(descricao, quer, segundos = 10) {
  const fim = Date.now() + segundos * 1000;
  while (Date.now() < fim) {
    if (protegida() === quer) return;
    await dorme(300);
  }
  throw new Error(`${descricao}: FLAG_SECURE ${quer ? "desligado" : "ligado"}`);
}

/** The activity in front, as the activity manager says it. */
function daFrente() {
  const atividades = adb("shell", "dumpsys", "activity", "activities");
  return atividades.match(/ResumedActivity[:=]\s*ActivityRecord\{\S+ \S+ (\S+)/)?.[1] ?? "";
}
async function esperaFrente(descricao, parte, segundos = 20) {
  const fim = Date.now() + segundos * 1000;
  while (Date.now() < fim) {
    if (daFrente().includes(parte)) return;
    await dorme(300);
  }
  throw new Error(`${segundos} s sem ${descricao}: na frente está ${daFrente() || "nada"}`);
}

/** The app's process, or "" with none. */
function pidDoApp() {
  try {
    return adb("shell", "pidof", PACOTE).trim();
  } catch {
    return "";
  }
}

/** Whether the service that keeps the app watching the tabs runs in the foreground (VigiaServico.kt). */
function servicoDePe() {
  return /VigiaServico[\s\S]*?isForeground=true/.test(adb("shell", "dumpsys", "activity", "services", PACOTE));
}
async function esperaServico(descricao, quer, segundos = 30) {
  const fim = Date.now() + segundos * 1000;
  while (Date.now() < fim) {
    if (servicoDePe() === quer) return;
    await dorme(300);
  }
  throw new Error(`${descricao}: o serviço dos avisos ${quer ? "não subiu" : "não parou"}`);
}

/** Turned on, the notifications ask for Android's permission (the system's dialog, allowed as a person allows it),
 *  and the foreground service comes up. */
async function ligaOsAvisos(tocaNaChave) {
  await tocaNaChave();
  const permitir = (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && /^(allow|permitir)$/i.test(n.texto));
  tocaEm(await esperaTela("o pedido de permissão para notificar", permitir, 30));
  await esperaServico("ligados os avisos", true);
  passo("ligados os avisos, o Android pediu a permissão de notificar, e o serviço em primeiro plano está de pé");
}

/** With the app out of sight, the tab says it waits on the person (as a Claude's question would be read); the
 *  notification comes with the tab's name and what happened, never what the tab said, and tapped, opens the tab. */
async function oAvisoAbreAAba(abriu) {
  // The general tab answers the other tabs' waits, and only a workspace without one tells the phone of them (vigia.rs).
  const geral = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas
    .find((a) => a.workspace === WORKSPACE && a.nome === "Geral de teste");
  if (geral) execFileSync(KEEP, ["aba", "fechar", WORKSPACE, String(geral.aba)]);
  // The first look of the watching is only a baseline: what is so when it starts is no news.
  await dorme(5000);
  // Out of sight by the back on the first screen, as a person leaves an app: it goes behind (MainActivity), and its
  // process and the notices stay; the activity ended would take them with it.
  const processo = pidDoApp();
  for (let i = 0; i < 3 && daFrente().includes(PACOTE); i++) {
    await voltar();
    await dorme(1500);
  }
  if (daFrente().includes(PACOTE)) throw new Error(`o voltar da tela inicial não tirou o app da frente: ${daFrente()}`);
  if (!processo || pidDoApp() !== processo || !servicoDePe()) {
    throw new Error(`o voltar da tela inicial acabou com o processo do app (${processo} → ${pidDoApp() || "nenhum"}) ou com os avisos`);
  }
  const aba = abaDoTeste();
  await ocupa(aba.aba);
  // Named by what runs in it, when it has no name of its own: by then, the sleep.
  const ocupada = abaDoTeste();
  const nome = [ocupada.nome, ocupada.titulo, ocupada.comando].map((t) => (t ?? "").trim()).find(Boolean) ?? `aba ${aba.aba}`;
  execFileSync(KEEP, ["estado", "aprovar o plano", "--nivel", "bloqueado", "--workspace", WORKSPACE, "--aba", String(aba.aba)]);
  adb("shell", "cmd", "statusbar", "expand-notifications");
  const aviso = await esperaTela("a notificação da aba", (ns) => ns.find((n) => n.texto === "Espera você."), 150);
  const textos = nos().map((n) => n.texto);
  if (textos.some((t) => t.includes("aprovar o plano"))) throw new Error("a notificação mostrou o que a aba disse");
  if (!textos.includes(nome)) throw new Error(`a notificação não tem o nome da aba (${nome}): ${JSON.stringify(textos)}`);
  passo(`com o app atrás pelo voltar da tela inicial (o processo e o serviço de pé), a aba que espera você virou notificação: “${nome}”, “Espera você.”`);
  tocaEm(aviso);
  await esperaFrente("o app de volta pela notificação", "MainActivity");
  await abriu();
  desocupa(aba.aba);
  passo("tocada, a notificação abriu a aba");
}

/** A question in a tab of its own (the test's script draws the Claude's), with the app out of sight by the Home key
 *  and the tab saying it waits: the notification has "Responder", which opens the question's sheet over the
 *  computer's list (`abriu`, the tab's screen and the options there, answered with Yes), never the tab; and the
 *  notification goes. */
async function oResponderDoAviso(abriu) {
  const nome = "responder-e2e";
  execFileSync(KEEP, ["aba", "nova", WORKSPACE, "--pasta", dirname(MARCA), "--nome", nome]);
  const aba = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas.find((a) => a.workspace === WORKSPACE && a.nome === nome);
  if (!aba) throw new Error(`a aba ${nome} não apareceu no computador`);
  execFileSync(KEEP, ["enviar", WORKSPACE, String(aba.aba), "--texto", `bash ${scriptDaPergunta("aviso")}`, "--tecla", "enter"]);
  await esperaArquivo("o script da pergunta na aba nova", `${MARCA}.aviso.iniciou`, "", 30);
  adb("shell", "input", "keyevent", "KEYCODE_HOME");
  for (let i = 0; i < 40 && daFrente().includes(PACOTE); i++) await dorme(250);
  if (daFrente().includes(PACOTE)) throw new Error(`o Home não tirou o app da frente: ${daFrente()}`);
  // The tab seen as it is before it waits: what is so when it comes is no news.
  await dorme(3000);
  execFileSync(KEEP, ["estado", "escolha", "--nivel", "bloqueado", "--workspace", WORKSPACE, "--aba", String(aba.aba)]);
  adb("shell", "cmd", "statusbar", "expand-notifications");
  const responder = await esperaTela("o Responder na notificação da aba",
    (ns) => ns.some((n) => n.texto === nome) && ns.find((n) => n.classe.endsWith("Button") && n.ativo && /^responder$/i.test(n.texto)), 150);
  if (nos().some((n) => n.texto.includes("Do you want to proceed?"))) throw new Error("a notificação mostrou o que a aba disse");
  tocaEm(responder);
  await esperaFrente("o app pelo Responder da notificação", "MainActivity");
  await abriu(nome);
  await esperaArquivo("o que a pergunta do aviso recebeu", `${MARCA}.aviso`, "escolheu:", 30);
  const ficou = adb("shell", "dumpsys", "notification", "--noredact")
    .split("\n")
    .filter((l) => /^\s*NotificationRecord\(/.test(l) && l.includes(`pkg=${PACOTE} `) && l.includes(` id=${aba.aba} `) && l.includes(`/${WORKSPACE}`));
  if (ficou.length) throw new Error(`a notificação ficou depois do Responder: ${ficou.join(" | ")}`);
  passo("com o app atrás pelo Home, o Responder da notificação abriu a folha da pergunta sobre a lista (a tela da aba e as opções, sem entrar nela); Yes, escolhido lá, foi como o Enter, e a notificação saiu");
  execFileSync(KEEP, ["aba", "fechar", WORKSPACE, String(aba.aba)]);
}

/** A password of the Keep's asked for on the computer (`keep ia senha usar`, as an AI would, here outside the tabs),
 *  with the app out of sight by the Home key: the notification says the password's name and the command, never the
 *  password nor the 15 min (they are for a tab), and "Permitir uma vez" there lets the command run, the decision signed
 *  by the phone's key, and the Mac's window is told to close. Then, with the app in front, the same ask on the app's
 *  own sheet (`nega`, given the command), denied there: the command does not run, and the notification goes. */
async function aSenhaPeloCelular(nega) {
  const nome = "teste-1";
  const senha = `s3nh@-${Math.random().toString(36).slice(2)}`;
  execFileSync(KEEP, ["ia", "senha", "guardar", "--nome", nome], { input: senha });
  const usa = (marca) => new Promise((pronto) => {
    const p = spawn(KEEP, ["ia", "senha", "usar", "--nome", nome, "--", "sh", "-c", `echo ${marca}`]);
    let saida = "";
    p.stdout.on("data", (d) => (saida += d));
    p.stderr.on("data", (d) => (saida += d));
    p.on("close", (codigo) => pronto({ codigo, saida }));
  });
  const fechadas = () => readFileSync(PERGUNTAS, "utf8").split("\n").filter((l) => l.includes('"fechar"')).length;
  const avisada = () => adb("shell", "dumpsys", "notification", "--noredact").split("\n")
    .some((l) => /^\s*NotificationRecord\(/.test(l) && l.includes(`pkg=${PACOTE} `) && l.includes(" tag=senha/"));
  const esperaSemAviso = async (descricao) => {
    for (let i = 0; i < 60 && avisada(); i++) await dorme(250);
    if (avisada()) throw new Error(`a notificação do pedido de senha ficou ${descricao}`);
  };

  adb("shell", "input", "keyevent", "KEYCODE_HOME");
  for (let i = 0; i < 40 && daFrente().includes(PACOTE); i++) await dorme(250);
  if (daFrente().includes(PACOTE)) throw new Error(`o Home não tirou o app da frente: ${daFrente()}`);
  const fechadasAntes = fechadas();
  const primeiro = usa("rodou-pelo-aviso");
  adb("shell", "cmd", "statusbar", "expand-notifications");
  const permitir = await esperaTela("o pedido de senha na notificação",
    (ns) => ns.some((n) => n.texto === `Usar a senha “${nome}”?`) && ns.find((n) => n.classe.endsWith("Button") && n.ativo && /^permitir uma vez$/i.test(n.texto)), 60);
  const textos = nos().map((n) => n.texto);
  if (!textos.some((t) => t.includes("rodou-pelo-aviso"))) throw new Error(`a notificação não mostra o comando: ${JSON.stringify(textos)}`);
  if (textos.some((t) => t.includes(senha))) throw new Error("a notificação mostrou a senha");
  if (textos.some((t) => /15 min/i.test(t))) throw new Error("a notificação ofereceu os 15 min a um pedido de fora das abas");
  tocaEm(permitir);
  await esperaFrente("o app pelo Permitir da notificação", "MainActivity");
  const permitido = await primeiro;
  if (permitido.codigo !== 0 || !permitido.saida.includes("rodou-pelo-aviso")) {
    throw new Error(`Permitir uma vez não deixou o comando rodar: saiu ${permitido.codigo} com ${JSON.stringify(permitido.saida)}`);
  }
  if (permitido.saida.includes(senha)) throw new Error("a senha apareceu na saída do comando");
  if (fechadas() !== fechadasAntes + 1) throw new Error("a janela do Mac não foi mandada fechar depois da resposta do celular");
  await esperaSemAviso("depois do Permitir");
  passo(`com o app atrás pelo Home, o pedido da senha “${nome}” virou notificação com o comando (sem a senha nem os 15 min, de fora das abas); Permitir uma vez, assinado pela chave do celular, deixou o comando rodar, a janela do Mac foi mandada fechar e a notificação saiu`);

  const segundo = usa("rodou-pela-folha");
  await nega("rodou-pela-folha");
  const negado = await segundo;
  if (negado.codigo === 0 || negado.saida.includes("rodou-pela-folha")) {
    throw new Error(`Negar na folha deixou o comando rodar: saiu ${negado.codigo} com ${JSON.stringify(negado.saida)}`);
  }
  if (fechadas() !== fechadasAntes + 2) throw new Error("a janela do Mac não foi mandada fechar depois do Negar do celular");
  await esperaSemAviso("depois do Negar na folha");
  passo("com o app na frente, o mesmo pedido na folha do app, negado lá: o comando não rodou, a janela do Mac foi mandada fechar e a notificação saiu");
}

/** A command left running in the test's tab `aba`, so that a waiting state said of it from outside stays: at its
 *  prompt, keepd ends a working or blocked state within seconds (Tab::state, STATE_QUIET_MS), and the computer's
 *  `keep ls --seguir` tells only what holds for two of its looks. `desocupa` gives the prompt back. */
async function ocupa(aba) {
  execFileSync(KEEP, ["enviar", WORKSPACE, String(aba), "--texto", "sleep 900", "--tecla", "enter"]);
  const fim = Date.now() + 15_000;
  const estado = () => JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas.find((a) => a.workspace === WORKSPACE && a.aba === aba)?.estado;
  while (estado() !== "running") {
    if (Date.now() > fim) throw new Error(`a aba ${aba} não ficou ocupada com o sleep (${estado()})`);
    await dorme(200);
  }
}
function desocupa(aba) {
  execFileSync(KEEP, ["enviar", WORKSPACE, String(aba), "--tecla", "ctrl-c"]);
}

/** The tab's notification posted (AparelhoPlugin.avisa: tagged with its computer and workspace, numbered by the tab),
 *  as the notification manager lists it. */
function notificacaoDaAba(aba) {
  return adb("shell", "dumpsys", "notification", "--noredact")
    .split("\n")
    .some((l) => /^\s*NotificationRecord\(/.test(l) && l.includes(`pkg=${PACOTE} `) && l.includes(` id=${aba} `) && new RegExp(`tag=\\S*/${WORKSPACE} `).test(l));
}

/** The watching's wake locks ("keep:vigia", VigiaServico.kt) held now, with how long ago each was taken ("ACQ=-1m2s345ms"). */
function travasDoVigia() {
  const unidade = { d: 86400, h: 3600, m: 60, s: 1, ms: 0.001 };
  return adb("shell", "dumpsys", "power").split("\n")
    .filter((l) => l.includes("'keep:vigia'") && l.includes("ACQ=-"))
    .map((l) => {
      const acq = l.match(/ACQ=-(\S+)/)?.[1] ?? "";
      const segundos = [...acq.matchAll(/(\d+)(ms|d|h|m|s)/g)].reduce((t, [, n, u]) => t + Number(n) * unidade[u], 0);
      return { linha: l.trim(), segundos };
    });
}

/** The notices without asking (0.3.244): with the screen off and Android in Doze (forced, as a still phone gets after
 *  a while), a tab that starts waiting still becomes a notification, told by the computer over the connection the
 *  service keeps (its `keep ls --json --seguir`, running there), and the CPU is not held in between: no wake lock of
 *  the watching older than a round's 30 s (until 0.3.243 one was held for as long as the notices were on), and the
 *  round's alarm set. */
async function oAvisoComOAndroidEmRepouso() {
  const nome = "repouso-e2e";
  execFileSync(KEEP, ["aba", "nova", WORKSPACE, "--pasta", dirname(MARCA), "--nome", nome]);
  const aba = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas.find((a) => a.workspace === WORKSPACE && a.nome === nome);
  if (!aba) throw new Error(`a aba ${nome} não apareceu no computador`);
  await ocupa(aba.aba);
  adb("shell", "input", "keyevent", "KEYCODE_HOME");
  for (let i = 0; i < 40 && daFrente().includes(PACOTE); i++) await dorme(250);
  // The tab seen as it is before it waits (a line goes once two looks of 3 s agree): what is so then is no news.
  await dorme(9000);
  // The emulator's image ships with Doze off (config_enableAutoPowerModes), and dumpsys answers 0 even to a refusal:
  // turned on for the test, as it is on a phone, and back as it was.
  const dozeAntes = adb("shell", "dumpsys", "deviceidle", "enabled", "deep").trim() === "1";
  if (!dozeAntes) adb("shell", "dumpsys", "deviceidle", "enable", "deep");
  adb("shell", "dumpsys", "battery", "unplug");
  adb("shell", "input", "keyevent", "KEYCODE_SLEEP");
  try {
    const apagada = () => /mWakefulness=(Asleep|Dozing)/.test(adb("shell", "dumpsys", "power"));
    for (let i = 0; i < 40 && !apagada(); i++) await dorme(250);
    if (!apagada()) throw new Error("a tela não apagou");
    const fundo = () => adb("shell", "dumpsys", "deviceidle", "get", "deep").trim();
    // Forced, or step by step as the Android documentation tests Doze, while a step still moves it.
    const passos = [adb("shell", "dumpsys", "deviceidle", "force-idle", "deep").trim()];
    for (let i = 0; i < 8 && fundo() !== "IDLE"; i++) passos.push(adb("shell", "dumpsys", "deviceidle", "step", "deep").trim());
    if (fundo() !== "IDLE") {
      const estado = adb("shell", "dumpsys", "deviceidle").split("\n")
        .filter((l) => /^\s*m(State|ForceIdle|ScreenOn|Charging|DeepEnabled|LightEnabled)=/.test(l)).map((l) => l.trim()).join(" ");
      throw new Error(`o Android não entrou em repouso (${fundo()}): ${passos.join(" | ")}; ${estado}`);
    }
    // What the last line held (5 s) gone: nothing holds the CPU for longer than a round.
    await dorme(8000);
    const presas = travasDoVigia().filter((t) => t.segundos > 35);
    if (presas.length) throw new Error(`o processador ficou seguro sem nada chegar: ${presas.map((t) => t.linha).join(" | ")}`);
    if (!adb("shell", "dumpsys", "alarm").includes(`${PACOTE}/.RondaReceptor`)) throw new Error("a ronda dos avisos não está marcada");
    execFileSync(KEEP, ["estado", "repouso", "--nivel", "bloqueado", "--workspace", WORKSPACE, "--aba", String(aba.aba)]);
    // The wait is told once it stands for 90 s (nucleo/src/vigia.rs, PRAZO_DA_ESPERA).
    const fim = Date.now() + 130_000;
    while (!notificacaoDaAba(aba.aba)) {
      if (Date.now() > fim) throw new Error("em repouso, a aba que espera não virou notificação em 130 s");
      await dorme(500);
    }
    if (adb("shell", "dumpsys", "deviceidle", "get", "deep").trim() !== "IDLE") throw new Error("o Android saiu do repouso antes do aviso");
  } finally {
    adb("shell", "dumpsys", "deviceidle", "unforce");
    if (!dozeAntes) adb("shell", "dumpsys", "deviceidle", "disable", "deep");
    adb("shell", "dumpsys", "battery", "reset");
    adb("shell", "input", "keyevent", "KEYCODE_WAKEUP");
    adb("shell", "wm", "dismiss-keyguard");
  }
  passo("com a tela apagada e o Android em repouso, a aba que espera virou notificação pelo keep ls --json --seguir de lá, sem trava do processador entre as linhas e com a ronda marcada");
  execFileSync(KEEP, ["aba", "fechar", WORKSPACE, String(aba.aba)]);
}

/** An open tab out of sight (the app behind the launcher) lets its connection go after a minute, so that what it
 *  writes does not keep the phone awake: the computer stops counting the phone among its viewers. Back on the screen,
 *  it attaches again, with what the tab wrote meanwhile. `abre` opens the test's tab from the list; `mostra` waits for
 *  a text on its screen. */
async function aAbaDescansaForaDaTela(abre, mostra) {
  const clientes = () => abaDoTeste().clientes;
  adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);
  await abre();
  const fim = Date.now() + 20_000;
  while (clientes() < 1) {
    if (Date.now() > fim) throw new Error("a aba aberta no celular não aparece entre os que a veem no computador");
    await dorme(300);
  }
  adb("shell", "input", "keyevent", "KEYCODE_HOME");
  for (let i = 0; i < 40 && daFrente().includes(PACOTE); i++) await dorme(250);
  await dorme(50_000);
  if (clientes() < 1) throw new Error("a aba soltou a conexão antes de um minuto fora da tela");
  const solta = Date.now() + 30_000;
  while (clientes() > 0) {
    if (Date.now() > solta) throw new Error(`fora da tela por mais de um minuto, a aba segue anexada (${clientes()} a veem)`);
    await dorme(500);
  }
  const marca = `descansou-${Date.now() % 100000}`;
  execFileSync(KEEP, ["enviar", WORKSPACE, String(abaDoTeste().aba), "--texto", `echo ${marca}`, "--tecla", "enter"]);
  adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);
  await mostra(marca);
  if (clientes() < 1) throw new Error("de volta à tela, a aba não se anexou de novo");
  passo("fora da tela por um minuto, a aba soltou a conexão (o computador deixou de contar o celular); de volta, anexou de novo com o que ela escreveu nesse meio-tempo");
}

/** A question at the bottom of the tab, drawn as the Claude draws one (the pointer on the first of two numbered
 *  options, and the hint under them), under a screen full of lines unlike each other, as a conversation: the buttons,
 *  shown, make the terminal shorter, and its top scrolls into the history with nothing written. By a script that
 *  reads the keys as they come, raw, up to Enter (the tty makes
 *  it a newline), and draws the question again at each arrow with the pointer moved, erased and drawn in one write,
 *  as the Claude does. Then it writes what came before the Enter to a file (`^[[B` when the pointer was taken one
 *  down), and takes the question off the screen, as the Claude does once it is answered: up over its five lines, and
 *  cleared. */
function scriptDaPergunta(nome = "pergunta") {
  const script = `${MARCA}.${nome}.sh`;
  writeFileSync(
    script,
    [
      `: > ${MARCA}.${nome}.iniciou`,
      "velho=$(stty -g)",
      "esc=$(printf '\\033')",
      "p=1",
      "desenha() {",
      "  if [ $p = 1 ]; then a='❯'; b=' '; else a=' '; b='❯'; fi",
      `  printf '%sDo you want to proceed?\\n%s 1. Yes\\n%s 2. No\\n\\nEsc to cancel\\n' "$1" "$a" "$b"`,
      "}",
      "printf '%s\\n' alfa bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november oscar papa \\",
      "    quebec romeo sierra tango uniform victor whiskey xray yankee zulu",
      "desenha ''",
      "stty -icanon -echo min 1",
      "recebido=",
      'while IFS= read -r -n 1 k && [ -n "$k" ]; do',
      '  recebido="$recebido$k"',
      "  case $recebido in",
      `    *"$esc[B") p=2; desenha "$esc[5A$esc[J" ;;`,
      `    *"$esc[A") p=1; desenha "$esc[5A$esc[J" ;;`,
      "  esac",
      "done",
      'stty "$velho"',
      `printf 'escolheu:%s' "$recebido" | cat -v > ${MARCA}.${nome}`,
      "printf '\\033[5A\\033[J'",
      "",
    ].join("\n"),
  );
  return script;
}

/** A bash named claude, which makes its tab one with an AI to the computer's keep: "Responder" is only for those. A copy
 *  of a system program keeps its signature for its old place, and the Mac kills it: signed again. */
function bashComoClaude() {
  const copia = join(dirname(MARCA), "como-ia", "claude");
  if (!existsSync(copia)) {
    mkdirSync(dirname(copia), { recursive: true });
    copyFileSync("/bin/bash", copia);
    execFileSync("codesign", ["-f", "-s", "-", copia], { stdio: "ignore" });
  }
  return copia;
}

/** The question's script run in the tab, typed with Android's keyboard as a person types. Right after the
 *  composition box closes, the keyboard starts over with the terminal and can drop what is typed, also part of it
 *  ("bash /", and no Enter): typed again, over the line erased with Ctrl-U, while the script does not start. */
async function rodaAPergunta() {
  const script = scriptDaPergunta();
  const iniciou = `${MARCA}.pergunta.iniciou`;
  for (let vez = 1; !existsSync(iniciou); vez++) {
    if (vez > 3) throw new Error("o script da pergunta não começou, digitado três vezes");
    if (vez > 1) console.log(`    o comando da pergunta não chegou inteiro à aba: digitado de novo (${vez}ª vez)`);
    adb("shell", "input", "keycombination", "KEYCODE_CTRL_LEFT", "KEYCODE_U");
    await dorme(300);
    adb("shell", "input", "text", `'bash%s${script}'`);
    adb("shell", "input", "keyevent", "66");
    for (let i = 0; i < 40 && !existsSync(iniciou); i++) await dorme(250);
  }
}

/** Enter from Android's keyboard in a tab with an AI breaks the line, the bar's Enviar sends, and with a question on the
 *  screen Enter is Enter. The AI is a program of the test's called claude, which is a Claude to the computer's keep: it
 *  writes each key it gets to a file (`^[^M` for ESC CR), asks a question at the first Enter, and ends at the second. */
async function oEnterNaIa() {
  const claude = join(dirname(MARCA), "claude");
  const recebido = `${MARCA}.enter`;
  writeFileSync(`${claude}.c`, `#include <stdio.h>
#include <termios.h>
#include <unistd.h>
int main(void) {
  struct termios antes, crua;
  tcgetattr(0, &antes); crua = antes; cfmakeraw(&crua); tcsetattr(0, TCSANOW, &crua);
  FILE *f = fopen("${recebido}", "w");
  char c, anterior = 0;
  int enviadas = 0;
  while (enviadas < 2 && read(0, &c, 1) == 1) {
    fprintf(f, c < 32 ? "^%c" : "%c", c < 32 ? c + 64 : c); fflush(f);
    if (c == '\\r' && anterior != 27 && ++enviadas == 1) {
      printf("Do you want to proceed?\\r\\n❯ 1. Yes\\r\\n  2. No\\r\\n\\r\\nEsc to cancel\\r\\n"); fflush(stdout);
    }
    anterior = c;
  }
  printf("\\033[2J\\033[H"); fflush(stdout);
  tcsetattr(0, TCSANOW, &antes);
  return 0;
}
`);
  execFileSync("cc", ["-o", claude, `${claude}.c`]);
  // The phone's list says which AI is in the tab, read again every 5 s (main.tsx, ATUALIZA_MS).
  const aListaDiz = async (programa) => {
    for (let i = 0; i < 40 && (abaDoTeste().ia?.programa ?? null) !== programa; i++) await dorme(500);
    if ((abaDoTeste().ia?.programa ?? null) !== programa) throw new Error(`o computador não viu ${programa ?? "o claude sair"}: ${JSON.stringify(abaDoTeste().ia)}`);
    await dorme(8000);
  };
  adb("shell", "input", "text", `'${claude}'`);
  adb("shell", "input", "keyevent", "66");
  await aListaDiz("claude");
  adb("shell", "input", "text", "a");
  adb("shell", "input", "keyevent", "66");
  adb("shell", "input", "text", "b");
  await esperaArquivo("a linha nova, sem envio", recebido, "a^[^Mb");
  await tocaParado("o Enviar da barra", (ns) => ns.find((n) => n.texto === "Enviar" && n.ativo));
  await esperaArquivo("o Enter do Enviar", recebido, "a^[^Mb^M");
  await esperaTela("a pergunta em botões", (ns) => ns.some((n) => n.classe.endsWith("Button") && n.texto === "Yes"));
  adb("shell", "input", "keyevent", "66");
  await esperaArquivo("o Enter na pergunta", recebido, "a^[^Mb^M^M");
  await aListaDiz(null);
  passo("numa aba de IA, o Enter do teclado quebra a linha (^[^M), o Enviar da barra envia (^M), e com uma pergunta na tela o Enter responde (^M); no shell, antes, o Enter rodou o comando");
}

/** A conversation of the real Claude Code (the test's script for it, with no account) in the configuration `casa`: one
 *  message of the person's and its answer, as it keeps them. The script that opens it again, and what the Claude got
 *  since. */
function conversaDoClaude(casa, sid, pedido, resposta, ajustes = {}) {
  const { CLAUDE_DE_VERDADE } = process.env;
  const base = dirname(CLAUDE_DE_VERDADE);
  const pasta = realpathSync(join(base, "pasta-claude"));
  const projeto = join(casa, "projects", pasta.replace(/[^a-zA-Z0-9]/g, "-"));
  mkdirSync(projeto, { recursive: true });
  writeFileSync(join(casa, ".claude.json"), JSON.stringify({
    theme: "dark", hasCompletedOnboarding: true, projects: { [pasta]: { hasTrustDialogAccepted: true, hasCompletedProjectOnboarding: true } },
  }));
  writeFileSync(join(casa, "settings.json"), JSON.stringify(ajustes));
  const transcrito = join(projeto, `${sid}.jsonl`);
  const comum = { isSidechain: false, userType: "external", cwd: pasta, sessionId: sid, version: "2.1.347", gitBranch: "" };
  const [a, b] = ["00000000-0000-4000-8000-000000000001", "00000000-0000-4000-8000-000000000002"];
  writeFileSync(transcrito, [
    { ...comum, parentUuid: null, timestamp: "2026-12-01T10:00:00.000Z", type: "user", uuid: a, message: { role: "user", content: pedido } },
    { ...comum, parentUuid: a, timestamp: "2026-12-01T10:00:05.000Z", type: "assistant", uuid: b, requestId: "req_1", message: {
      id: "msg_1", type: "message", role: "assistant", model: "claude-opus-5-5", content: [{ type: "text", text: resposta }],
      stop_reason: "end_turn", stop_sequence: null, usage: { input_tokens: 1, output_tokens: 1 } } },
  ].map((l) => JSON.stringify(l)).join("\n") + "\n");
  const script = join(base, `claude-${sid.slice(0, 8)}.sh`);
  writeFileSync(script, `${readFileSync(CLAUDE_DE_VERDADE, "utf8").trimEnd().replaceAll(join(base, "claude-real"), casa)} --resume ${sid} --effort xhigh --name conversa-e2e\n`);
  const recebidas = () => readFileSync(transcrito, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l))
    .filter((l) => l.type === "user" && typeof l.message?.content === "string" && l.uuid !== a)
    // The Claude wraps in a tag what comes as a paste of many lines: 2.1.348.
    .map((l) => l.message.content.replace(/^\s*<pasted_content[^>]*>\n([\s\S]*)\n<\/pasted_content[^>]*>\s*$/, "$1"));
  /** What the Claude would say last, with no account to say it: what `keep geral espera` reads. */
  const fala = (texto) => appendFileSync(transcrito, JSON.stringify({ ...comum, parentUuid: b, timestamp: new Date().toISOString(),
    type: "assistant", uuid: crypto.randomUUID(), requestId: "req_2", message: { id: "msg_2", type: "message", role: "assistant",
      model: "claude-opus-5-5", content: [{ type: "text", text: texto }], stop_reason: "end_turn", stop_sequence: null,
      usage: { input_tokens: 1, output_tokens: 1 } } }) + "\n");
  return { script, recebidas, fala };
}

/** A tab with the Claude Code of this Mac in its whole screen, a conversation made here in it (no account, no token):
 *  what is written goes in the box under the keys, a field of Android's, and is chosen, written over and erased there
 *  with the keyboard up, also after a tap on the screen (until 0.3.322 that tap made the long press choose the screen's
 *  text, the keyboard gone); and text of the conversation chosen by a finger held at the screen's edge rolls all of it,
 *  each line copied once. Through the WebView's inspector, which the emulator's image opens in the signed APK too. */
async function aCaixaDaIa(abreAAba) {
  const { CLAUDE_DE_VERDADE } = process.env;
  if (!CLAUDE_DE_VERDADE) return console.log("    (sem o Claude Code neste Mac: a caixa da IA não é conferida)");
  if (adb("shell", "getprop", "ro.debuggable").trim() !== "1") return console.log("    (sem o inspetor: a caixa da IA não é conferida)");
  // The conversation: numbered lines, every seventh of them the same, one message.
  const sid = "11111111-2222-4333-8444-555555555555";
  const verdade = Array.from({ length: 240 }, (_, i) => (i % 7 === 6 ? "igual" : `linha ${i + 1}`));
  const { script, recebidas } = conversaDoClaude(join(dirname(CLAUDE_DE_VERDADE), "claude-conversa"), sid, "conte as linhas", verdade.join("\n"));
  const aba = String(abaDoTeste().aba);
  const naAba = (...args) => execFileSync(KEEP, ["enviar", WORKSPACE, aba, ...args]);
  // Left in the Claude's box, as typed on the computer: `keep enviar` presses Enter after a text for an AI.
  const noComputador = (texto) => execFileSync(KEEP, ["ia", "aba", "digitar", `--ws=${WORKSPACE}`, `--aba=${aba}`], { input: texto });

  let i = await inspetor();
  const avalia = async (expressao) => {
    const r = await i.manda("Runtime.evaluate", { expression: expressao, awaitPromise: true, returnByValue: true });
    if (r.result?.exceptionDetails) throw new Error(`${expressao}: ${JSON.stringify(r.result.exceptionDetails).slice(0, 400)}`);
    return r.result?.result?.value;
  };
  // The rows as they are seen: one of the Claude's own box, not drawn, is not among them.
  const tela = () => avalia(`[...document.querySelectorAll(".xterm-rows > div")].filter((d) => d.offsetHeight > 0).map((d) => d.textContent.trimEnd()).join("\\n")`);
  const espera = async (descricao, sim, segundos = 20) => {
    for (const fim = Date.now() + segundos * 1000; Date.now() < fim; await dorme(200)) {
      const v = await (typeof sim === "string" ? avalia(sim) : sim()).catch(() => null);
      if (v) return v;
    }
    const campo = await avalia(`(() => { const c = ${CAMPO}; return c && JSON.stringify({ valor: c.value, de: c.selectionStart, ate: c.selectionEnd, foco: document.activeElement === c, copia: !!document.querySelector(".copy-mode-selection") }); })()`).catch(() => "?");
    throw new Error(`${segundos} s sem ${descricao}; o campo: ${campo}; o teclado: ${tecladoNaTela()}; a tela:\n${await tela().catch(() => "?")}`);
  };
  const tecladoNaTela = () => adb("shell", "dumpsys", "input_method").includes("mInputShown=true");
  // The box, or, in a version without it, the hidden field what is typed goes by.
  const CAMPO = `(document.querySelector(".caixa-fixa textarea") ?? document.querySelector(".xterm-helper-textarea"))`;
  const campo = async () => JSON.parse(await avalia(`(() => { const c = ${CAMPO}; return JSON.stringify({ valor: c.value, de: c.selectionStart, ate: c.selectionEnd }); })()`));
  const noAparelho = async (p) => {
    const pg = await esperaTela("a página do Keep", (ns) => ns.find((n) => n.pacote === PACOTE && n.classe === "android.webkit.WebView"));
    const [r, w, h] = await avalia(`[devicePixelRatio, innerWidth, innerHeight]`);
    return [Math.round(pg.x + (p.x - w / 2) * r), Math.round(pg.y + (p.y - h / 2) * r)].map(String);
  };
  const tocaEmP = async (p) => adb("shell", "input", "tap", ...(await noAparelho(p)));
  const seguraEmP = async (p) => {
    const q = await noAparelho(p);
    adb("shell", "input", "swipe", ...q, ...q, "1000");
    await dorme(1200);
  };
  const meio = (elemento) => avalia(`(() => { const r = ${elemento}.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  /** Where the word of the text in the box is drawn; on the terminal, without the box. */
  const ondeEsta = (palavra) => avalia(`(() => {
    const c = document.querySelector(".caixa-fixa textarea");
    const alvo = c ? document.body.appendChild(document.createElement("div")) :
      [...document.querySelectorAll(".xterm-rows > div")].findLast((d) => d.textContent.includes(${JSON.stringify(palavra)}));
    if (c) {
      const css = getComputedStyle(c), r = c.getBoundingClientRect();
      for (const p of ["font", "padding", "width", "whiteSpace", "overflowWrap", "boxSizing", "letterSpacing"]) alvo.style[p] = css[p];
      Object.assign(alvo.style, { position: "fixed", left: r.x + "px", top: r.y - c.scrollTop + "px", visibility: "hidden" });
      alvo.textContent = c.value;
    }
    const passos = document.createTreeWalker(alvo, NodeFilter.SHOW_TEXT);
    let em = alvo.textContent.indexOf(${JSON.stringify(palavra)}) + 1, n;
    while ((n = passos.nextNode()) && em >= n.length) em -= n.length;
    const f = document.createRange();
    f.setStart(n, em); f.setEnd(n, em + 1);
    const q = f.getBoundingClientRect();
    if (c) alvo.remove();
    return { x: q.x + q.width / 2, y: q.y + q.height / 2 };
  })()`);
  /** Where the last row in sight that has the word is drawn, at its start. */
  const ondeNaConversa = (palavra) => avalia(`(() => {
    const d = [...document.querySelectorAll(".xterm-rows > div")].filter((d) => d.offsetHeight > 0 && d.textContent.includes(${JSON.stringify(palavra)})).at(-3);
    const r = d.getBoundingClientRect();
    return { x: r.x + 40, y: r.y + r.height / 2 };
  })()`);
  const escreve = async (texto) => i.manda("Input.insertText", { text: texto });
  // Android's menu over the chosen text is a window of its own, which a plain look does not see.
  const menu = (nome) => () => nos(true).find((n) => nome.test(n.texto));
  const enviar = () => tocaParado("o Enviar", (ns) => ns.find((n) => n.texto === "Enviar" && n.ativo));

  // The letters big, some 35 columns, as on the phone of who asked for it.
  const letra = (px) => avalia(`(() => { ${px ? `localStorage.setItem("keep.fonte", "${px}")` : `localStorage.removeItem("keep.fonte")`}; window.dispatchEvent(new Event("keep-aparencia")); })()`);
  await letra(19);
  naAba("--texto", `sh ${script}`, "--tecla", "enter");
  await espera("a conversa do Claude na tela", async () => (await tela()).includes("linha 240"), 60);
  // The list says which AI is in the tab every 5 s.
  await espera("a caixa sob as teclas", `!!document.querySelector(".caixa-fixa textarea")`, 15).catch((e) => {
    if (!process.env.KEEP_E2E_SEM_CAIXA) throw e;
    console.log("    (esta versão não tem a caixa: o que se digita vai pelo campo do terminal)");
  });

  // The box under the keys is the only one: the Claude's, with the name and the effort over it and the blanks under it,
  // is not drawn, and the conversation has its room, down to the keys.
  const soUma = async (quando, naGrade = false) => {
    let v;
    const sim = async () => {
      v = await avalia(`(() => {
        const t = document.querySelector(".terminal").getBoundingClientRect();
        const l = [...document.querySelectorAll(".xterm-rows > div")];
        const vistas = l.filter((d) => d.offsetHeight > 0), alta = Math.min(...vistas.map((d) => d.getBoundingClientRect().height));
        const pe = vistas.at(-1).getBoundingClientRect().bottom, topo = vistas[0].getBoundingClientRect().top;
        return { vistas: vistas.length, grade: l.length, colunas: Math.max(...l.map((d) => d.textContent.length)),
          daCaixa: vistas.map((d) => d.textContent).filter((x) => /^❯.?\\s*$|^[─ ].*─\\s*$|\\/effort/.test(x)),
          ultima: vistas.at(-1).textContent.trim(), sobra: t.bottom - pe, emCima: topo - t.top, alta };
      })()`);
      return v.daCaixa.length === 0 && v.ultima !== "" && Math.abs(v.sobra) < v.alta && (naGrade || Math.abs(v.emCima) < v.alta);
    };
    await espera(`a caixa do Claude fora da tela, ${quando}`, sim, 10).catch((e) => {
      throw new Error(`${quando}, há duas caixas na tela, ou a conversa não vai até as teclas: ${JSON.stringify(v)}\n${e.message}`);
    });
    return `${v.vistas} linhas à vista de ${v.grade}, ${v.colunas} colunas`;
  };
  const fechaOTeclado = async () => {
    if (tecladoNaTela()) adb("shell", "input", "keyevent", "4");
    await espera("o teclado fechado", async () => !tecladoNaTela());
  };
  if (!process.env.KEEP_E2E_SEM_CAIXA) {
    await fechaOTeclado();
    const fechado = await soUma("com o teclado fechado");
    const alturaDaAba = () => avalia(`document.querySelector(".terminal").clientHeight`);
    const semTeclado = await alturaDaAba();
    await tocaEmP(await meio(`document.querySelector(".caixa-fixa textarea")`));
    await espera("o teclado do Android", async () => tecladoNaTela());
    await espera("a aba mais baixa, com o teclado", async () => (await alturaDaAba()) < semTeclado - 100);
    const aberto = await soUma("com o teclado aberto");
    await fechaOTeclado();
    await soUma("fechado o teclado de novo");
    // The box is always there: no key of the bar's puts it away (pedido de 16/12/2026).
    const daBarra = await avalia(`[...document.querySelectorAll(".teclas .tecla")].map((b) => b.textContent)`);
    if (!daBarra.includes("Copiar") || daBarra.some((t) => /caixa|Compor/i.test(t))) throw new Error(`a barra da aba do Claude: ${JSON.stringify(daBarra)}`);
    // Everything chosen on the screen: the rows not drawn are not in it.
    await seguraEmP(await ondeNaConversa("linha"));
    await avalia(`[...document.querySelectorAll(".copy-mode-toolbar button")].find((b) => b.textContent === "Selecionar tudo").click()`);
    await dorme(300);
    await avalia(`[...document.querySelectorAll(".copy-mode-toolbar button")].find((b) => b.textContent === "Copiar").click()`);
    await espera("o texto largado", `!document.querySelector(".copy-mode-selection")`);
    const tudo = await avalia(`window.__TAURI_INTERNALS__.invoke("cola").then((c) => c.texto)`);
    if (!/linha \d+/.test(tudo) || /─|\/effort|❯/.test(tudo.split("\n").slice(-6).join("\n"))) throw new Error(`Selecionar tudo na conversa trouxe a caixa do Claude: ${JSON.stringify(tudo.slice(-200))}`);
    // The computer's window on the tab: its box goes from the phone's drawing alone, the tab as wide and as tall as there.
    const janela = spawn("python3", [new URL("./android-e2e-cliente.py", import.meta.url).pathname, KEEP, WORKSPACE, aba, "100", "30"], { stdio: "ignore" });
    try {
      await espera("o celular na grade do computador", `!!document.querySelector(".terminal.na-grade")`, 15);
      await soUma("na grade do computador", true);
      const { colunas, linhas } = abaDoTeste().tamanho;
      if (`${colunas}x${linhas}` !== "100x30") throw new Error(`com a caixa do Claude fora da tela do celular, a aba no computador passou a ${colunas}x${linhas}`);
    } finally {
      janela.kill();
    }
    await espera("o celular no tamanho dele", `!document.querySelector(".terminal.na-grade")`, 15);
    await soUma("de volta ao tamanho do celular");
    passo(`com a caixa sob as teclas, a do Claude não aparece, e a conversa vai até as teclas (teclado fechado: ${fechado}; aberto: ${aberto}); sem a de baixo, ela volta; Selecionar tudo não a traz; e na grade do computador (100x30, que não muda) ela também some`);
  }

  // Written, the screen tapped, and then held: what is written is what is chosen.
  await tocaEmP(await meio(`(document.querySelector(".caixa-fixa textarea") ?? document.querySelector(".xterm-rows").lastElementChild)`));
  await espera("o teclado do Android", async () => tecladoNaTela());
  await escreve("uma frase para apagar");
  await dorme(800);
  await tocaEmP(await meio(`document.querySelector(".xterm-rows").children[2]`));
  await dorme(1500);
  const escolheTudo = async () => {
    await seguraEmP(await ondeEsta("frase"));
    const tudo = await esperaTela("Selecionar tudo, do Android", menu(/^(Select all|Selecionar tudo)$/i), 8).catch(() => null);
    if (tudo) tocaEm(tudo);
    await dorme(600);
    const c = await campo();
    if (!tudo || !tecladoNaTela() || c.valor.slice(c.de, c.ate) !== "uma frase para apagar" || (await avalia(`!!document.querySelector(".copy-mode-selection")`))) {
      throw new Error(`tocada a tela e segurado o que se escreveu, Selecionar tudo não pegou só ele, com o teclado aberto: ${JSON.stringify({ ...c, menu: !!tudo, teclado: tecladoNaTela(), naTela: await avalia(`!!document.querySelector(".copy-mode-selection")`) })}`);
    }
  };
  await escolheTudo();
  adb("shell", "input", "keyevent", "67");
  await espera("a caixa vazia", async () => (await campo()).valor === "", 5);
  if (!tecladoNaTela()) throw new Error("apagado o texto, o teclado fechou");
  passo("no Claude em tela cheia, tocada a tela antes, Selecionar tudo pega só o que está na caixa, com o teclado aberto, e o Backspace o apaga");

  await escreve("manda isto agora");
  await dorme(300);
  await seguraEmP(await ondeEsta("isto"));
  let c = await campo();
  if (c.valor.slice(c.de, c.ate) !== "isto" || !tecladoNaTela()) throw new Error(`segurada uma palavra, não foi ela a escolhida com o teclado aberto: ${JSON.stringify(c)}`);
  await escreve("aquilo");
  c = await campo();
  if (c.valor !== "manda aquilo agora") throw new Error(`escrito por cima do escolhido, ficou ${JSON.stringify(c.valor)}`);
  // Enter breaks the line; what was typed on the computer, in the Claude's own box, is not sent with it and comes back.
  noComputador("do computador");
  await espera("o texto do computador na caixa do Claude", async () => /❯.do computador/.test(await tela()));
  await avalia(`(() => { const c = ${CAMPO}; c.focus(); c.setSelectionRange(c.value.length, c.value.length); })()`);
  adb("shell", "input", "keyevent", "66");
  await espera("a linha quebrada pelo Enter", async () => (await campo()).valor === "manda aquilo agora\n", 10);
  // By the keyboard's keys: the keyboard composes the word the cursor was put on, and text the inspector puts in
  // would take that word's place, which a person typing never sees.
  adb("shell", "input", "text", "segunda%slinha");
  await espera("a segunda linha na caixa", async () => (await campo()).valor === "manda aquilo agora\nsegunda linha", 10);
  await enviar();
  await espera("a mensagem com o Claude", async () => recebidas().length === 1);
  if (recebidas()[0] !== "manda aquilo agora\nsegunda linha") throw new Error(`o Claude recebeu ${JSON.stringify(recebidas())}`);
  const trazido = (texto) => espera(`no campo, o que está na caixa do Claude (${JSON.stringify(texto.slice(0, 30))})`, async () => (await campo()).valor === texto);
  await trazido("do computador");
  if (!process.env.KEEP_E2E_SEM_CAIXA) await soUma("com o texto do computador trazido ao campo");
  passo("parte do texto escolhida e trocada pelo que se escreve; o Enter quebra a linha; e o Enviar manda só a mensagem, sem o que estava na caixa do Claude, que volta e aparece no campo");

  // What is in the Claude's box, whoever wrote it, is in the field (pedido de 16/12/2026): as it stands, gone on with or
  // rewritten, what goes is what the field shows, once; erased here or sent there, it leaves the other too.
  const mandou = async (texto) => {
    await enviar();
    await espera(`com o Claude, ${JSON.stringify(texto.slice(0, 30))}`, async () => recebidas().at(-1) === texto);
    await trazido("");
  };
  const noFim = (de = "c.value.length") => avalia(`(() => { const c = ${CAMPO}; c.focus(); c.setSelectionRange(${de}, c.value.length); })()`);
  const antes = recebidas().length;
  await mandou("do computador");
  noComputador("recado de outra aba que ficou preso");
  await trazido("recado de outra aba que ficou preso");
  await noFim();
  // By the keyboard's keys, as "segunda linha" above: it composes the word the cursor is on.
  adb("shell", "input", "text", ",%se%ssegue");
  await espera("o texto continuado no campo", async () => (await campo()).valor === "recado de outra aba que ficou preso, e segue", 10);
  await mandou("recado de outra aba que ficou preso, e segue");
  noComputador("texto para trocar");
  await trazido("texto para trocar");
  await noFim("0");
  await escreve("outro no lugar dele");
  await mandou("outro no lugar dele");
  // Taller than the Claude's box with the keyboard up: whatever of it is in sight, all of it goes.
  const longo = Array.from({ length: 24 }, (_, n) => `palavra${n + 1}`).join(" ");
  noComputador(longo);
  await espera("o fim do texto comprido no campo", async () => (await campo()).valor.endsWith("palavra24"));
  const visto = (await campo()).valor;
  await mandou(longo);
  noComputador("para apagar");
  await trazido("para apagar");
  await noFim("0");
  adb("shell", "input", "keyevent", "67");
  await trazido("");
  await espera("apagado no campo, o texto fora da caixa do Claude", async () => !execFileSync(KEEP, ["ver", WORKSPACE, aba], { encoding: "utf8" }).includes("para apagar"), 10);
  noComputador("vai pelo computador");
  await trazido("vai pelo computador");
  naAba("--tecla", "enter");
  await trazido("");
  await dorme(1500);
  if (recebidas().length !== antes + 5 || (await campo()).valor !== "") throw new Error(`cada texto da caixa do Claude devia ir uma vez: ${JSON.stringify(recebidas().slice(antes))}`);
  // Between tabs, the Enter goes with the text, also when it is not asked for.
  naAba("--texto", "recado entre abas");
  await espera("o recado entre abas com o Claude, com o Enter", async () => recebidas().at(-1) === "recado entre abas");
  if (!process.env.KEEP_E2E_SEM_CAIXA) await soUma("enviado tudo");
  passo(`o que está na caixa do Claude aparece no campo do celular, e o Enviar manda: como está, continuado, trocado e mais alto que a caixa (no campo, ${visto === longo ? "inteiro" : "o fim dele"}); apagado no campo, sai de lá; enviado no computador, sai do campo; e o keep enviar sem tecla aperta o Enter`);

  // A command of the Claude's is typed in the tab, its window takes the bar's keys, and the box comes back after.
  await dorme(1000);
  await avalia(`${CAMPO}.focus()`);
  await escreve("/");
  await espera("a lista dos comandos do Claude, sem a caixa", async () => !(await avalia(`!!document.querySelector(".caixa-fixa")`)) && /❯.\/[\s\S]*$/.test(await tela()) && (await avalia(`document.activeElement?.className.includes("xterm-helper-textarea")`)));
  await escreve("model");
  await espera("o comando na caixa do Claude", async () => /❯.\/model/.test(await tela()));
  await dorme(500);
  await enviar();
  await espera("a janela do comando", async () => (await tela()).includes("Select model"));
  await tocaParado("o Esc da barra", (ns) => ns.find((n) => n.texto === "Esc" && n.ativo));
  await espera("a caixa de volta, com o teclado nela", `document.activeElement === document.querySelector(".caixa-fixa textarea")`);
  passo("a barra digitada primeiro leva o comando direto à aba, com a lista do Claude; fechada a janela dele, a caixa volta com o teclado");

  // Text of the conversation, held and taken to the edge: up, and down. The copied lines are the conversation's own.
  const confereOCopiado = async (para, minimo) => {
    await tocaParado("Copiar, sobre o texto", (ns) => ns.find((n) => n.texto === "Copiar" && n.classe.endsWith("Button") && n.ativo));
    await espera("o texto largado", `!document.querySelector(".copy-mode-selection")`);
    const linhas = (await avalia(`window.__TAURI_INTERNALS__.invoke("cola").then((c) => c.texto)`)).split("\n").map((l) => l.replace(/^⏺/, "").trim());
    const de = verdade.indexOf(linhas.find((l) => /^linha \d+$/.test(l))) - linhas.findIndex((l) => /^linha \d+$/.test(l));
    // The stretch begins and ends at the finger's letter, which may be in the middle of a line.
    const quer = verdade.slice(de, de + linhas.length);
    if (quer[0]?.endsWith(linhas[0])) quer[0] = linhas[0];
    if (quer.at(-1)?.startsWith(linhas.at(-1))) quer[quer.length - 1] = linhas.at(-1);
    if (linhas.length < minimo || JSON.stringify(linhas) !== JSON.stringify(quer)) {
      const n = linhas.findIndex((l, k) => l !== quer[k]);
      throw new Error(`${para}, o copiado não é a conversa (${linhas.length} linhas, a ${n}ª difere): ${JSON.stringify(linhas.slice(Math.max(0, n - 3), n + 4))} em vez de ${JSON.stringify(quer.slice(Math.max(0, n - 3), n + 4))}`);
    }
    return linhas.length;
  };
  const fileiras = `[...document.querySelectorAll(".xterm-rows > div")]`;
  const levaABorda = async (para) => {
    const de = await avalia(`(() => { const l = ${fileiras}.filter((d) => /^\\s*linha \\d+\\s*$/.test(d.textContent)); const r = l[l.length >> 1].getBoundingClientRect(); const t = document.querySelector(".terminal").getBoundingClientRect(); return { x: r.x + 34, y: r.y + r.height / 2, topo: t.top, pe: t.bottom }; })()`);
    const dedo = (y) => [{ x: de.x, y, id: 0 }];
    await i.manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: dedo(de.y) });
    await espera("a palavra escolhida pelo dedo", `!!document.querySelector(".copy-mode-selection")`, 5);
    const ate = para < 0 ? de.topo + 6 : de.pe - 4;
    for (const f of [0.25, 0.5, 0.75, 1]) {
      await i.manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: dedo(de.y + (ate - de.y) * f) });
      await dorme(60);
    }
  };
  const visiveis = await avalia(`${fileiras}.length`);
  // What was sent above stands under the numbered lines: the finger rolls back to them.
  for (let n = 0; n < 15 && (await avalia(`${fileiras}.filter((d) => /^\\s*linha \\d+\\s*$/.test(d.textContent)).length`)) < visiveis / 2; n++) {
    const t = await avalia(`(() => { const t = document.querySelector(".terminal").getBoundingClientRect(); return { x: t.x + t.width / 2, y: t.top + 20, alto: t.height - 60 }; })()`);
    const dedo = (f) => [{ x: t.x, y: t.y + t.alto * f, id: 0 }];
    await i.manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: dedo(0) });
    for (const f of [0.2, 0.4, 0.6, 0.8, 1]) await i.manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: dedo(f) });
    await i.manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await dorme(1000);
  }
  await levaABorda(-1);
  await espera("a conversa rolada até perto do começo pelo dedo na borda", async () => /linha 1?\d\n/.test(await tela()), 40);
  await i.manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  const subindo = await confereOCopiado("para cima", visiveis * 2);
  await dorme(800);
  await levaABorda(1);
  await espera("a conversa rolada para baixo pelo dedo na borda", async () => /linha 1[5-9]\d\n/.test(await tela()), 40);
  await i.manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  const descendo = await confereOCopiado("para baixo", visiveis * 2);
  passo(`com o dedo na borda, a conversa do Claude rola para cima e para baixo, e o copiado é ela inteira, sem linha repetida nem faltando (${subindo} e ${descendo} linhas, ${visiveis} na tela)`);

  // Written with no connection, it does not go and stays; and it is there with the app ended and opened again.
  await dorme(800);
  await avalia(`${CAMPO}.focus()`);
  await escreve("rascunho que fica");
  adb("shell", "cmd", "connectivity", "airplane-mode", "enable");
  await espera("o aviso de que a conexão caiu", `document.querySelector(".aviso")?.textContent.includes("Sem conexão")`, 60);
  await enviar();
  await espera("o motivo, e o texto na caixa", async () => (await avalia(`document.querySelector(".caixa-fixa [role=alert]")?.textContent ?? ""`)).includes("continua aqui") && (await campo()).valor === "rascunho que fica");
  adb("shell", "cmd", "connectivity", "airplane-mode", "disable");
  adb("shell", "am", "force-stop", PACOTE);
  await dorme(1000);
  adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);
  i.fecha();
  await abreAAba();
  i = await inspetor();
  await espera("o rascunho na caixa com o app aberto de novo", async () => (await campo()).valor === "rascunho que fica", 40);
  await enviar();
  await espera("o rascunho com o Claude", async () => recebidas().at(-1) === "rascunho que fica");
  passo("sem conexão, o texto não vai e fica na caixa; encerrado o app, ele volta na mesma aba, e vai");
  // The test's Claude ended by its own conversation's id (Ctrl+C may open another screen of its), and the box gone with it.
  try {
    execFileSync("pkill", ["-f", `resume ${sid}`]);
  } catch {}
  await letra(0);
  await espera("a caixa fora, com o Claude fechado", async () => !abaDoTeste().ia?.programa && !(await avalia(`!!document.querySelector(".caixa-fixa")`)), 30);
  i.fecha();
  await dorme(1000);
}

/** The two waits "Responder" answers on the list, without opening the tab (docs/android.md, "Responder sem abrir a aba").
 *  One only declared (`keep estado --nivel bloqueado`), the questions in the Claude's last message: the sheet shows what
 *  the tab said and the message whole, and what is written goes to the conversation, with its line breaks; the wait goes
 *  with the person's message, nobody changing the state. Answered on the computer with the sheet open, the sheet says so
 *  and sends nothing. And a question on the screen, with its options, as ever. From the list. */
async function asDuasEsperas() {
  const { CLAUDE_DE_VERDADE, KEEP_IA_HOME } = process.env;
  if (!CLAUDE_DE_VERDADE) return console.log("    (sem o Claude Code neste Mac: a espera declarada não é conferida)");
  const nome = "espera-e2e";
  // Two of its questions with options, as keep_ia::geral tells a general tab to write them: buttons in the sheet.
  const linhas = ["1. Com cor ou sem cor? Recomendo com cor.", "2. **Colunas:** quantas na folha?", "   - **Duas (recomendado):** cabem na tela.",
    "   - **Uma:** mais larga.", "3. **Borda:** de que jeito?", "   - **Fina (recomendada):** some no fundo.", "   - **Grossa:** aparece mais.",
    "", ...Array.from({ length: 40 }, (_, i) => `motivo ${i + 1}`)];
  const naFolha = ["1. Com cor ou sem cor? Recomendo com cor.", "2. Colunas", "quantas na folha?", "3. Borda", "de que jeito?", "motivo 1", "motivo 40"];
  // In the test's own home of the AI, where the keep there reads the conversations, with the Keep's hook as it installs it.
  const ambiente = ["KEEP_SOCKET", "KEEP_IA_HOME", "KEEP_IA_SECURITY", "KEEP_RESTAURO_ESTADO", "KEEP_STATE_DIR"].map((v) => `${v}=${process.env[v]}`);
  const gancho = { type: "command", command: ["env", ...ambiente, `KEEP_WORKSPACE=${WORKSPACE}`, KEEP, "ia conta-da-aba --gancho"].join(" "), timeout: 10 };
  const sid = "22222222-2222-4333-8444-555555555555";
  const { script, recebidas, fala } = conversaDoClaude(join(KEEP_IA_HOME, ".claude"), sid, "comece", linhas.join("\n"),
    { hooks: { UserPromptSubmit: [{ hooks: [gancho] }] } });
  execFileSync(KEEP, ["aba", "nova", WORKSPACE, "--pasta", dirname(MARCA), "--nome", nome]);
  const aba = () => JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas.find((a) => a.workspace === WORKSPACE && a.nome === nome);
  const id = String(aba().aba);
  const espera = async (descricao, sim, segundos = 30) => {
    for (const fim = Date.now() + segundos * 1000; Date.now() < fim; await dorme(250)) {
      try {
        if (sim()) return;
      } catch {}
    }
    throw new Error(`${segundos} s sem ${descricao}; a aba: ${JSON.stringify(aba())}; a espera: ${JSON.stringify(doKeep())}; a tela dela:\n${execFileSync(KEEP, ["ver", WORKSPACE, id], { encoding: "utf8" }).trimEnd().slice(-1500)}`);
  };
  const doKeep = () => JSON.parse(execFileSync(KEEP, ["geral", "espera", "--workspace", WORKSPACE, "--aba", id], { encoding: "utf8" }));
  const declara = (texto) => execFileSync(KEEP, ["estado", texto, "--nivel", "bloqueado", "--workspace", WORKSPACE, "--aba", id]);
  const responder = (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && n.texto === `Responder a ${nome}`);
  const campo = (ns) => ns.find((n) => n.classe === "android.widget.EditText");
  const enviar = () => tocaParado("o Enviar da folha", (ns) => ns.find((n) => n.texto === "Enviar" && n.ativo));
  const captura = (arquivo) => process.env.KEEP_E2E_CAPTURAS &&
    writeFileSync(join(process.env.KEEP_E2E_CAPTURAS, arquivo), execFileSync(ADB, ["-s", SERIAL, "exec-out", "screencap", "-p"]));

  // A script's wait, with no AI in the tab: the line says it, and there is nothing to answer (pedido de 16/12/2026).
  declara("um alerta do script");
  await esperaTela("o alerta na linha da aba", (ns) => ns.some((n) => n.texto.includes("um alerta do script")), 40);
  if (responder(nos())) throw new Error("a aba sem IA tem Responder");
  captura("espera-sem-ia.png");
  passo("a aba sem IA que se diz à espera mostra o alerta, sem o Responder");

  execFileSync(KEEP, ["enviar", WORKSPACE, id, "--texto", `sh ${script}`, "--tecla", "enter"]);
  await espera("a conversa do Claude parada na aba", () => doKeep().impede === null, 60);
  declara("com ou sem cor, e quantas colunas?");
  await tocaParado("o Responder da aba que só declarou a espera", responder, 40);
  await esperaTela("a pergunta declarada e a mensagem inteira na folha", (ns) =>
    ns.some((n) => n.texto === "com ou sem cor, e quantas colunas?") && naFolha.every((l) => ns.some((n) => n.texto.includes(l))) && campo(ns), 30);
  captura("espera-declarada.png");
  // The options are tapped, nothing to write: one a question, the last one tapped.
  const daPergunta = (texto) => (ns) => ns.find((n) => n.ativo && /Button$/.test(n.classe) && n.texto.startsWith(texto));
  await tocaParado("a opção Uma", daPergunta("Uma"));
  await tocaParado("a opção Duas", daPergunta("Duas (recomendado)"));
  await tocaParado("a opção Grossa", daPergunta("Grossa"));
  await dorme(500);
  captura("espera-opcoes.png");
  await tocaParado("a caixa da folha", campo);
  await dorme(1500);
  adb("shell", "input", "text", "com%scor");
  adb("shell", "input", "keyevent", "66");
  adb("shell", "input", "text", "duas%scolunas");
  await esperaTela("as duas linhas na caixa", (ns) => campo(ns)?.texto === "com cor\nduas colunas");
  captura("espera-declarada-teclado.png");
  if (aba().clientes) throw new Error("a folha da espera entrou na aba");
  await enviar();
  await espera("a resposta com o Claude, as opções tocadas e as duas linhas escritas", () => recebidas().length === 1 && recebidas()[0] === "Pergunta 2, Colunas: Duas\nPergunta 3, Borda: Grossa\ncom cor\nduas colunas");
  await espera("a espera fora do estado da aba", () => aba().estadoDaAba === null, 10);
  await esperaTela("a folha fechada e a lista sem o Responder", (ns) => ns.find(ehOWorkspace) && !campo(ns) && !responder(ns), 30);
  passo("a espera só declarada abre a folha com o que a aba disse e a última mensagem inteira, cada opção dela um botão; as opções tocadas e as duas linhas escritas foram à conversa, e o Responder saiu sem a aba trocar o estado");

  await espera("o Claude parado de novo", () => doKeep().impede === null);
  fala("Feito.\n\n**Fonte:** de que tipo?\n\n- **Com serifa (recomendada):** lê-se melhor no papel.\n- **Sem serifa:** mais limpa.");
  declara("e a fonte?");
  // In the tab itself, over its keys: the same sheet, and with one question the tap is the answer.
  await tocaParado("a aba da espera", (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && n.texto.includes(nome) && !n.texto.startsWith("Responder") && !n.texto.startsWith("Ações")), 40);
  await tocaParado("o Responder dentro da aba", (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && n.texto === "Responder"), 40);
  await esperaTela("a pergunta na folha, sobre a aba", (ns) => ns.some((n) => n.texto === "e a fonte?") && campo(ns), 30);
  captura("espera-na-aba.png");
  await tocaParado("a opção Sem serifa", daPergunta("Sem serifa"));
  await espera("a opção com o Claude, de um toque só", () => recebidas().at(-1) === "Fonte: Sem serifa");
  await esperaTela("a aba de volta, sem o Responder", (ns) => !ns.some((n) => n.texto === "e a fonte?" || n.texto === "Responder"), 30);
  await voltar();
  await esperaTela("a lista de volta", (ns) => ns.find(ehOWorkspace), 30);
  passo("dentro da aba que declarou a espera, o Responder abre a mesma folha; com uma pergunta só, o toque na opção já respondeu");
  await espera("o Claude parado outra vez", () => doKeep().impede === null);
  declara("e a fonte?");
  await tocaParado("o Responder da segunda espera", responder, 40);
  await esperaTela("a segunda pergunta na folha", (ns) => ns.some((n) => n.texto === "e a fonte?") && campo(ns), 30);
  execFileSync(KEEP, ["enviar", WORKSPACE, id, "--texto", "respondido no computador", "--tecla", "enter"]);
  await esperaTela("a folha dizer que já foi respondida", (ns) => ns.some((n) => n.texto.includes("já foi respondida")), 30);
  await tocaParado("a caixa da folha", campo);
  await dorme(1500);
  adb("shell", "input", "text", "tarde");
  await enviar();
  await dorme(3000);
  if (recebidas().at(-1) !== "respondido no computador") throw new Error(`a resposta atrasada foi à aba: ${JSON.stringify(recebidas())}`);
  await esperaTela("a resposta atrasada ainda na caixa", (ns) => campo(ns)?.texto === "tarde");
  await voltar();
  await esperaTela("a lista de volta", (ns) => ns.find(ehOWorkspace) && !campo(ns));
  passo("respondida no computador com a folha aberta, ela diz isso e não envia: o texto fica na caixa");

  try {
    execFileSync("pkill", ["-f", `resume ${sid}`]);
  } catch {}
  await espera("o Claude fechado", () => !aba().ia?.programa && aba().estado === "idle");
  execFileSync(KEEP, ["enviar", WORKSPACE, id, "--texto", `${bashComoClaude()} ${scriptDaPergunta("espera")}`, "--tecla", "enter"]);
  await esperaArquivo("o script da pergunta na aba", `${MARCA}.espera.iniciou`, "", 30);
  declara("escolha");
  await tocaParado("o Responder da aba com a pergunta na tela", responder, 40);
  const opcao = (texto) => (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && n.texto === texto);
  await esperaTela("as opções na folha, sem a caixa", (ns) => opcao("Yes")(ns) && opcao("No")(ns) && !campo(ns), 30);
  captura("espera-dialogo.png");
  await dorme(1000);
  await tocaParado("No", opcao("No"));
  await esperaArquivo("o que a pergunta recebeu", `${MARCA}.espera`, "escolheu:^[[B", 30).catch((e) => {
    captura("espera-dialogo-falhou.png");
    throw new Error(`${e.message}; na folha: ${JSON.stringify(nos().map((n) => n.texto).filter(Boolean)).slice(-700)}; a aba:\n${
      execFileSync(KEEP, ["ver", WORKSPACE, id], { encoding: "utf8" }).trimEnd().slice(-400)}`);
  });
  await esperaTela("a lista de volta, com a pergunta respondida", (ns) => ns.find(ehOWorkspace) && !opcao("No")(ns), 30);
  passo("a pergunta na tela segue com as opções na folha, sem caixa de texto, e No foi como a seta e o Enter");
  execFileSync(KEEP, ["aba", "fechar", WORKSPACE, id]);
}

/** The test's tab, as the keep here lists it. */
function abaDoTeste() {
  return JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas.find((a) => a.workspace === WORKSPACE);
}

/** The same registration the host's coordinator writes, without launching an AI in the test's host. */
function criaGeral() {
  const pasta = process.env.KEEP_RESTAURO_ESTADO;
  execFileSync(KEEP, ["aba", "nova", WORKSPACE, "--pasta", dirname(MARCA), "--nome", "Geral de teste"]);
  const l = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" }));
  const geral = l.abas.find((a) => a.workspace === WORKSPACE && a.nome === "Geral de teste");
  mkdirSync(pasta, { recursive: true });
  writeFileSync(join(pasta, "geral.json"), JSON.stringify({
    keepd: { pid: l.daemon.pid, inicio_ms: l.daemon.inicioMs },
    abas: [{ workspace: WORKSPACE, aba: geral.aba }],
  }));
  const declaradas = JSON.parse(execFileSync(KEEP, ["geral"], { encoding: "utf8" })).abas;
  if (!declaradas.some((a) => a.workspace === WORKSPACE && a.aba === geral.aba)) {
    throw new Error("o host não reconheceu a aba geral do teste");
  }
  return String(geral.aba);
}

/** Taken out of the recents, as a person swipes it away (the removal of the task that the recents screen asks of
 *  Android): the notices end with the app's task, the service stops and news in a tab no longer reaches the phone.
 *  Then the app opened again, from the launcher: they come back by themselves. */
async function tiradoDosRecentes() {
  adb("shell", "input", "keyevent", "3");
  await dorme(1000);
  const tarefa = adb("shell", "am", "stack", "list").match(new RegExp(`taskId=(\\d+): ${PACOTE.replace(/\./g, "\\.")}/`))?.[1];
  if (!tarefa) throw new Error("a tarefa do app não está na lista do Android");
  const processo = pidDoApp();
  if (!processo) throw new Error("antes de tirá-lo dos recentes, o app não tem processo de pé");
  // What it posted before (the resting step's, of a tab closed since) stays: only what comes after counts.
  const notificacoes = () => adb("shell", "dumpsys", "notification", "--noredact")
    .split("\n")
    .filter((l) => /^\s*NotificationRecord\(/.test(l) && l.includes(`pkg=${PACOTE} `));
  const chave = (l) => l.match(/ key=(\S+)/)?.[1] ?? l;
  const antes = new Set(notificacoes().map(chave));
  const daAba = `|${abaDoTeste().aba}|`;
  const velha = [...antes].find((k) => k.includes(daAba) && k.includes(`/${WORKSPACE}|`));
  if (velha) throw new Error(`antes de tirá-lo dos recentes, a aba do teste já tem notificação: ${velha}`);
  adb("logcat", "-c");
  adb("shell", "am", "stack", "remove", tarefa);
  // The process ends with the activity, ended by the app itself, never fallen in its native teardown: one left alive
  // would open the next page in an activity Tauri cannot make again (no computers, no notices).
  for (let i = 0; i < 50 && pidDoApp() === processo; i++) await dorme(200);
  if (pidDoApp() === processo) throw new Error(`tirado dos recentes, o processo ${processo} sobreviveu à atividade`);
  const caiu = adb("logcat", "-d", "-v", "brief")
    .split("\n")
    .filter((l) => new RegExp(`^F/[^(]*\\(\\s*${processo}\\)`).test(l) || (l.includes("Fatal signal") && l.includes(`(${processo})`)));
  if (caiu.length) throw new Error(`tirado dos recentes, o processo caiu em vez de terminar: ${caiu.slice(0, 3).join(" | ")}`);
  await esperaServico("o app tirado dos recentes", false);
  execFileSync(KEEP, ["estado", "pronto", "--nivel", "concluido", "--workspace", WORKSPACE, "--aba", String(abaDoTeste().aba)]);
  // Longer than the watching's interval (15 s): alive, it would have posted it.
  await dorme(20000);
  const postadas = notificacoes().filter((l) => !antes.has(chave(l)));
  if (postadas.length) throw new Error(`tirado dos recentes, o app ainda notifica: ${postadas.join(" | ")}`);
  passo("tirado dos recentes, o processo termina com a atividade (sem cair), o serviço para, e o que a aba diz depois não vira notificação");
  adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);
  await esperaFrente("o app aberto de novo", "MainActivity");
  await esperaServico("o app aberto de novo", true, 30);
}

/** A change (`muda`), and at once the process ended, as the app taken off the recents right after ends it (MainActivity's
 *  onDestroy), only sooner: nothing runs after the change but what ran with it. Swiped away a second later, the app
 *  lost the change in 2 of 3 tries on the emulator; killed at once, in 3 of 3: the test that always tells. Then opened
 *  again from the launcher. */
async function mataLogoDepois(muda) {
  const processo = pidDoApp();
  await muda();
  adb("shell", "am", "force-stop", PACOTE);
  for (let i = 0; i < 50 && pidDoApp() === processo; i++) await dorme(200);
  if (pidDoApp() === processo) throw new Error(`o processo ${processo} sobreviveu ao force-stop`);
  adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);
  await esperaFrente("o app aberto de novo", "MainActivity");
}

/** Changing Android's font size and restoring it must leave the same screen and process in place. Before 3c the
 *  activity was recreated, dropping the screen and sometimes leaving the WebView disconnected from Rust. */
async function aFonteMuda(aTelaContinua) {
  const processo = pidDoApp();
  if (!processo) throw new Error("antes de mudar a fonte, o app não tem processo de pé");
  adb("logcat", "-b", "events", "-c");
  try {
    for (const escala of ["1.3", "1.0"]) {
      adb("shell", "settings", "put", "system", "font_scale", escala);
      await dorme(3000);
    }
  } finally {
    adb("shell", "settings", "put", "system", "font_scale", "1.0");
  }
  // Android's own record of the activity's life (wm_on_destroy_called, wm_relaunch_resume_activity...).
  const refeita = adb("logcat", "-b", "events", "-d")
    .split("\n")
    .filter((l) => l.includes(PACOTE) && /relaunch|on_destroy_called|on_create_called/.test(l));
  if (refeita.length) throw new Error(`mudada a fonte, a atividade foi refeita: ${refeita.slice(0, 3).join(" | ")}`);
  if (pidDoApp() !== processo) throw new Error(`mudada a fonte, o processo do app mudou (${processo} → ${pidDoApp() || "nenhum"})`);
  await aTelaContinua();
  passo("a fonte do Android maior e de volta: a tela e o processo do app continuam os mesmos");
}

/** The QR reader opens over the app, with the camera allowed, and closed with back hands the code screen back. */
async function abreEFechaOLeitor(toca) {
  adb("shell", "pm", "grant", PACOTE, "android.permission.CAMERA");
  await toca("Escanear o QR");
  await esperaFrente("o leitor de QR", "CaptureActivity");
  for (let i = 0; i < 3 && daFrente().includes("CaptureActivity"); i++) {
    await dorme(1000);
    if (daFrente().includes("CaptureActivity")) adb("shell", "input", "keyevent", "4");
  }
  await esperaFrente("a volta do leitor", "MainActivity");
  passo("o leitor de QR abre por cima do app e, fechado, devolve a tela do código");
}

/** Android's back, as a person presses it to leave a screen: with the keyboard on the screen, the first press only
 *  closes the keyboard, as on any phone. */
async function voltar() {
  const tecladoAberto = () => adb("shell", "dumpsys", "input_method").includes("mInputShown=true");
  if (tecladoAberto()) {
    adb("shell", "input", "keyevent", "4");
    for (let i = 0; i < 20 && tecladoAberto(); i++) await dorme(250);
  }
  adb("shell", "input", "keyevent", "4");
}

/** The field Android's keyboard types into, as the system holds it, has to say no suggestions
 *  (TYPE_TEXT_FLAG_NO_SUGGESTIONS, 0x80000): the keyboard then hands each key as typed, instead of composing words
 *  that reach the terminal changed. Returns the inputType, in hex. */
function semSugestoes() {
  const m = adb("shell", "dumpsys", "input_method").match(/mCurrentEditorInfo:\s*inputType=0x([0-9a-f]+)/);
  if (!m) throw new Error("o dumpsys input_method não diz o inputType do campo do teclado");
  if (!(parseInt(m[1], 16) & 0x80000)) throw new Error(`o terminal deixa o teclado sugerir e compor palavras (inputType 0x${m[1]})`);
  return m[1];
}

function pacote() {
  const texto = adb("shell", "dumpsys", "package", PACOTE);
  return texto.match(/pkgFlags=\[([^\]]*)\]/)?.[1]?.trim() ?? "";
}
function semBackup() {
  const flags = pacote();
  if (flags.includes("ALLOW_BACKUP")) throw new Error(`o backup do app está ligado: ${flags}`);
  passo(`sem backup (pkgFlags: ${flags})`);
}

// ---- MODO=debug: the page through the WebView's inspector.

async function inspetor() {
  let pid = "";
  for (let i = 0; i < 60 && !pid; i++) {
    pid = adb("shell", "pidof", PACOTE).trim();
    if (!pid) await dorme(500);
  }
  if (!pid) throw new Error("o app não está rodando");
  // A port adb picks: on a fixed one (9333 until 0.3.256), a Chrome another tool debugs there drove this WebView.
  const porta = adb("forward", "tcp:0", `localabstract:webview_devtools_remote_${pid}`).trim();
  let pagina;
  for (let i = 0; i < 60 && !pagina; i++) {
    try {
      const paginas = (await (await fetch(`http://127.0.0.1:${porta}/json`)).json()).filter((p) => p.type === "page" && p.webSocketDebuggerUrl);
      // Opened again in the same process, the old WebView may linger a while: the one on the screen.
      pagina = paginas.length === 1 ? paginas[0] : paginas.find((p) => /"visible":\s*true/.test(p.description ?? ""));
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
  const manda = (method, params = {}) =>
    new Promise((ok) => {
      const id = ++n;
      pendentes.set(id, ok);
      ws.send(JSON.stringify({ id, method, params }));
    });
  return { manda, fecha: () => ws.close() };
}

async function pelaPagina() {
  dispensaOSistema();
  let inspecao = await inspetor();
  const manda = (method, params) => inspecao.manda(method, params);

  async function avalia(expressao) {
    const r = await manda("Runtime.evaluate", { expression: expressao, awaitPromise: true, returnByValue: true });
    if (r.result?.exceptionDetails) throw new Error(`${expressao}: ${JSON.stringify(r.result.exceptionDetails)}`);
    return r.result?.result?.value;
  }

  async function espera(descricao, expressao, segundos = 30) {
    const fim = Date.now() + segundos * 1000;
    while (Date.now() < fim) {
      const v = await avalia(expressao).catch(() => undefined);
      if (v) return v;
      await dorme(200);
    }
    const tela = await avalia("document.body.innerText").catch(() => "?");
    throw new Error(`${segundos} s sem ${descricao}; a tela: ${JSON.stringify(tela).slice(0, 600)}`);
  }

  const botao = (texto) =>
    `[...document.querySelectorAll("button")].find((b) => b.textContent.includes(${JSON.stringify(texto)}) && !b.disabled)`;
  // The element's middle, and whether the page finds the element itself (or what is in it) under that point.
  const meio = (elemento) =>
    `(() => { const e = ${elemento}; if (!e) return null; e.scrollIntoView({ block: "nearest", inline: "center" }); const r = e.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; const sob = document.elementFromPoint(x, y); return { x, y, acerta: !!sob && e.contains(sob), sob: sob ? (sob.getAttribute("aria-label") || sob.innerText?.slice(0, 40) || sob.className) : null }; })()`;
  /** A finger's tap, through Android's own touch pipeline: it is the person's gesture, as a click() from here is
   *  not. A screen opened without one adds a history entry that Chromium lets Android's back skip, and the back
   *  then leaves the app. */
  async function tocaNoElemento(elemento, descricao) {
    // The keyboard coming or going resizes the page, and on a busy machine it comes and goes again in steps, for
    // seconds: a tap aimed before lands on what moved there, or on nothing. Aimed only where the element stayed put
    // for 600 ms, under the point the page finds it at. One aimed below a page that just shrank, before it laid
    // itself out again, is refused and reaches nothing ("Position out of bounds"): again, a moment later, for some
    // seconds.
    for (let tentativa = 1; ; tentativa++) {
      let p = await espera(descricao, meio(elemento));
      let parado = 0;
      for (let i = 0; parado < 3 && i < 40; i++) {
        await dorme(200);
        const q = await espera(descricao, meio(elemento));
        parado = q.x === p.x && q.y === p.y && q.acerta ? parado + 1 : 0;
        p = q;
      }
      // Something over it would take the tap: said, not tapped through.
      if (!p.acerta) {
        const registro = await avalia(`JSON.stringify({ toques: window.__caminhos?.slice(-24), avisos: window.__avisos?.slice(-6) })`).catch(() => "?");
        throw new Error(`o toque em ${descricao} cairia em “${p.sob}”, que está por cima; o registro da página: ${registro}`);
      }
      const r = await manda("Input.synthesizeTapGesture", { x: p.x, y: p.y, gestureSourceType: "touch" });
      if (!r.error) return;
      if (!/out of bounds/i.test(r.error.message) || tentativa === 20) {
        throw new Error(`o toque em ${descricao} não foi: ${r.error.message}`);
      }
      await dorme(250);
    }
  }
  const toca = (texto) => tocaNoElemento(botao(texto), `o botão “${texto}”`);
  /** With the phone off the network: the computer's end of the connections it left, ended as sshd ends them once it
   *  notices (minutes later, or never). Until then the daemon counts them as a computer looking at the tab, and the
   *  phone back on the tab draws it at their size. */
  const soltaOQueFicou = () => {
    try { execFileSync("pkill", ["-f", `${KEEP} ponte`]); } catch {}
  };
  /** Two fingers on the terminal, from `de` to `ate` px on each side of its middle. */
  async function pinca(de, ate) {
    const c = await avalia(meio(`document.querySelector(".terminal")`));
    const dedos = (d) => [{ x: c.x - d, y: c.y, id: 0 }, { x: c.x + d, y: c.y, id: 1 }];
    await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: dedos(de) });
    for (let i = 1; i <= 20; i++) {
      await manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: dedos(de + ((ate - de) * i) / 20) });
      await dorme(30);
    }
    await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  }
  const tela = () => avalia(`document.querySelector(".xterm-rows")?.innerText ?? ""`);
  const aviso = () => avalia(`document.querySelector(".aviso")?.innerText ?? ""`);

  /** Type through the WebView's input, as the keyboard's commit reaches it, then Enter. */
  async function digita(texto) {
    await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
    await manda("Input.insertText", { text: texto });
    for (const type of ["keyDown", "keyUp"]) {
      await manda("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: type === "keyDown" ? "\r" : undefined });
    }
  }

  /** A finger's touch events, each saying when it was made: one every `ms` from now, as a finger makes them. A busy
   *  emulator's inspector makes the events up to a second apart (09/12, the software GPU, by each event's time on the
   *  page), and the app goes by when they were made: whether the finger held (terminal.tsx) and how fast it left. */
  async function dedoComHora(ms) {
    let quando = (await avalia("Date.now()")) / 1000;
    return (type, touchPoints) => manda("Input.dispatchTouchEvent", { type, touchPoints, timestamp: (quando += ms / 1000) });
  }

  async function confereGrade(sufixo) {
    const medida = await avalia(`(() => {
      const t = document.querySelector(".xterm-rows");
      const linha = t.firstElementChild;
      const css = getComputedStyle(t);
      const c = document.createElement("canvas").getContext("2d");
      c.font = css.fontSize + " " + css.fontFamily;
      const glifo = c.measureText("W");
      const base = document.querySelector(".xterm-char-measure-element")?.offsetHeight ??
        glifo.fontBoundingBoxAscent + glifo.fontBoundingBoxDescent;
      const area = document.querySelector(".terminal");
      const h = linha.getBoundingClientRect().height;
      return { fonte: css.fontFamily, titulo: getComputedStyle(document.querySelector(".linha .nome")).fontFamily,
        base, h, largura: linha.getBoundingClientRect().width, celula: glifo.width,
        wArea: area.clientWidth - 8, hArea: area.clientHeight, linhas: t.children.length,
        fixa: Math.abs(c.measureText("i").width - glifo.width) < 0.01 };
    })()`);
    const m = medida;
    // The phone's own fonts (0.3.267): its monospaced one on the terminal, its UI font on the titles.
    if (m.fonte !== "monospace" || !m.titulo.startsWith("system-ui") || !m.fixa || m.h / m.base < 1.28 || m.h / m.base > 1.48) {
      throw new Error("fonte ou entrelinha do terminal: " + JSON.stringify(m));
    }
    const arquivo = `${MARCA}.grade-${sufixo}`;
    await digita(`stty size > ${arquivo}`);
    // The shell makes the file before stty writes in it: read once it says something.
    const escrito = () => existsSync(arquivo) && readFileSync(arquivo, "utf8").trim() !== "";
    for (let n = 0; n < 100 && !escrito(); n++) await dorme(100);
    if (!escrito()) {
      throw new Error("o stty digitado na aba não rodou: " + await avalia(`JSON.stringify({ ativo: document.activeElement?.className, valor: document.querySelector(".xterm-helper-textarea")?.value, avisos: window.__avisos?.slice(-6), tela: document.querySelector(".xterm-rows").innerText.slice(0, 300) })`));
    }
    const [linhas, colunas] = readFileSync(arquivo, "utf8").trim().split(/\s+/).map(Number);
    if (linhas !== m.linhas || Math.abs(colunas * m.celula - m.largura) > 2 ||
        m.hArea - linhas * m.h < -1 || m.hArea - linhas * m.h > m.h + 2 ||
        m.wArea - m.largura < -1 || m.wArea - m.largura > m.celula + 24) {
      throw new Error(`grade da sessão ${linhas}×${colunas} fora da área: ` + JSON.stringify(m));
    }
    return { linhas, colunas };
  }

  // The drops and the comebacks, as the bar over the terminal said them: noted by the page as they happen.
  const anotaAvisos = `
    window.__avisos = [];
    new MutationObserver(() => {
      const a = document.querySelector(".aviso")?.innerText ?? "";
      if (window.__avisos[window.__avisos.length - 1] !== a) window.__avisos.push(a);
    }).observe(document.body, { subtree: true, childList: true, characterData: true });
    true`;

  try {
    console.log("==> o que muda logo antes de o processo acabar");
    // The bar's keys and the font changed, and at once the process ended, as taking the app off the recents ends it:
    // opened again, both are there. Chromium writes localStorage to the disk seconds after a change; the core writes
    // each preference to a file before it answers (preferencias.ts). Until 0.3.218 the change was lost.
    const teclasSalvas = "Esc Tab salvo-42";
    await toca("Teclas da barra");
    await avalia(`(() => {
      const t = document.querySelector("textarea");
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(t, ${JSON.stringify(teclasSalvas)});
      t.dispatchEvent(new Event("input", { bubbles: true }));
    })()`);
    await toca("Salvar");
    await toca("Aparência");
    await espera("a tela Aparência", `!!document.querySelector(".temas .linha")`, 30);
    await mataLogoDepois(() => toca("A+"));
    inspecao.fecha();
    inspecao = await inspetor();
    await espera("a tela inicial do app aberto de novo", `!!${botao("Aparência")}`, 30);
    const lidas = await avalia(`JSON.stringify([localStorage.getItem("keep.teclas"), localStorage.getItem("keep.fonte")])`);
    if (lidas !== JSON.stringify([teclasSalvas, "14"])) {
      throw new Error(`com o processo acabado logo depois, o app esqueceu o que mudou: ${lidas}`);
    }
    // Back to the defaults the rest of the test counts on.
    await toca("Aparência");
    await toca("Padrão");
    await espera("o texto no padrão", `localStorage.getItem("keep.fonte") === "13"`);
    await voltar();
    await toca("Teclas da barra");
    await toca("Voltar ao padrão");
    await toca("Salvar");
    await espera("a tela inicial", `!!${botao("Parear um computador")}`);
    passo(`as teclas da barra e o texto maior, mudados logo antes de o processo acabar, continuam lá: ${lidas}`);

    console.log("==> parear");
    await toca("Parear um computador");
    await esperaProtecao("a tela do código", true);
    passo("a tela do código não sai em captura");
    await abreEFechaOLeitor(toca);
    if (await avalia(`document.querySelector(".erro")?.innerText ?? ""`)) throw new Error("fechar o leitor deu erro na página");
    await espera("o campo do código, de volta do leitor", `!!document.querySelector("textarea")`);
    await avalia(`(() => {
      const t = document.querySelector("textarea");
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(t, ${JSON.stringify(CODIGO)});
      t.dispatchEvent(new Event("input", { bubbles: true }));
    })()`);
    await toca("Continuar");
    const mostrada = await espera("a impressão digital", `document.querySelector(".impressao")?.innerText`);
    if (mostrada.replace(/\s+/g, "") !== IMPRESSAO) throw new Error(`a impressão mostrada (${mostrada}) não é a do computador (${IMPRESSAO})`);
    passo(`a impressão digital mostrada é a do computador: ${IMPRESSAO}`);
    await toca("É a mesma: parear");
    await espera(`o workspace ${WORKSPACE}`, `[...document.querySelectorAll(".workspace h2")].some((h) => h.innerText.toLowerCase() === ${JSON.stringify(WORKSPACE)}.toLowerCase())`, 60);
    await esperaProtecao("a lista", false);
    passo("pareado; a lista mostra o workspace do teste, e a tela volta a sair em captura");

    // A tab's name comes after its number, the general one's in the header too (0.3.252).
    // The header is the general tab, and says the workspace's name without the tab's number (pedido de 10/12/2026).
    const workspace = `[...document.querySelectorAll(".workspace")].find((s) => s.querySelector("h2 .nome")?.innerText === ${JSON.stringify(WORKSPACE)})`;
    const geral = `${workspace}?.querySelector(".geral-workspace")`;
    const idGeral = criaGeral();
    await espera("o cabeçalho como aba geral, sem uma cópia na lista",
      `${geral} && !${workspace}.querySelector(".lista").innerText.includes("Geral de teste") &&
        ${workspace}.querySelectorAll(".lista li").length === 2`);
    // Working and blocked are a command's, and the general tab's shell sits at its prompt: the keepd drops them at the
    // first look at the list 2 s after one found the shell idle (STATE_QUIET_MS), and the footer's memory reading looks
    // every 5 s besides the list. Said again each second until the list shows it, the level is there when the app looks.
    for (const [nivel, rotulo] of [["trabalhando", "trabalhando"], ["bloqueado", "espera você"], ["concluido", "terminou"]]) {
      const declara = () => execFileSync(KEEP, ["estado", "estado do roteiro", "--nivel", nivel, "--workspace", WORKSPACE, "--aba", idGeral]);
      declara();
      const deNovo = setInterval(() => { try { declara(); } catch {} }, 1000);
      try {
        // In words only to a screen reader; the name in the colour of a tab that waits, else in the list's grey.
        await espera(`a geral marcada como ${rotulo}`,
          `${geral}?.getAttribute("aria-label") === ${JSON.stringify(`${WORKSPACE}, ${rotulo}`)} &&
            ${geral}.innerText.trim() === ${JSON.stringify(WORKSPACE)} &&
            ${geral}.querySelector(".nome").classList.contains("esperando") === ${nivel === "bloqueado"}`);
        // Waiting, its Responder goes on a row of its own under the header, so the name keeps the header's width
        // (the Galaxy, 13/12: beside the Responder a three-word name was cut to three letters).
        if (nivel === "bloqueado") {
          await espera("o Responder do workspace que espera", `!!${workspace}?.querySelector(".cabecalho-workspace > .responder")`);
          const lugar = await avalia(`(() => { const c = ${workspace}.querySelector(".cabecalho-workspace"),
            h = c.querySelector("h2").getBoundingClientRect(), r = c.querySelector(":scope > .responder").getBoundingClientRect();
            return { abaixo: r.top >= h.bottom - 1, largura: Math.round(h.width), cabecalho: Math.round(c.getBoundingClientRect().width) }; })()`);
          if (!lugar.abaixo || lugar.largura < lugar.cabecalho - 3 * 48) {
            throw new Error(`o Responder do workspace dividiu a linha com o nome: ${JSON.stringify(lugar)}`);
          }
        }
      } finally {
        clearInterval(deNovo);
      }
    }
    // The workspace as a whole on its header, as the Mac's sidebar has it (pedido de 11/12/2026): the general tab over
    // and another at work or waiting, the header has a dot for that tab in its colour, the same as its own dot in the
    // list, and of its name when it waits. Said again each second for the reason above.
    {
      const outra = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas
        .find((a) => a.workspace === WORKSPACE && String(a.aba) !== String(idGeral) && a.painelDe == null).aba;
      let nivel = "trabalhando";
      const declara = () => execFileSync(KEEP, ["estado", "outra no trabalho", "--nivel", nivel, "--workspace", WORKSPACE, "--aba", String(outra)]);
      declara();
      const deNovo = setInterval(() => { try { declara(); } catch {} }, 1000);
      try {
        await espera("o workspace inteiro no cabeçalho: a geral terminou e outra aba trabalha, com o pontinho dela",
          `${geral}?.getAttribute("aria-label") === ${JSON.stringify(`${WORKSPACE}, trabalhando`)} &&
            ${geral}.querySelectorAll(".pontinhos .pontinho.ocupado").length === 1 &&
            !!${workspace}.querySelector('li[data-aba="${outra}"] .ponto.ocupado')`);
        // The name whole, as on the Mac (`keptWhole`): the header crowded, as a bigger font has it on a phone, the dot
        // gives the room, not the name; 0.3.285 cut a short name to one letter, and up to 0.3.300 a cap
        // of 65% of the header cut a three-word name on the Galaxy. The header just the name's width: the name whole.
        const nomeInteiro = await avalia(`(() => { const h = ${geral}.closest("h2"), n = h.querySelector(".nome"),
          largura = n.scrollWidth, b = getComputedStyle(n.parentElement); h.style.flex = "none";
          h.style.width = Math.ceil(largura + parseFloat(b.paddingLeft) + parseFloat(b.paddingRight)) + 4 + "px";
          const ok = n.scrollWidth <= n.clientWidth + 1; h.style.flex = h.style.width = ""; return ok; })()`);
        if (!nomeInteiro) throw new Error("com o cabeçalho apertado, o nome do workspace saiu cortado");
        nivel = "bloqueado";
        declara();
        await espera("a outra aba que espera, com o pontinho e o nome na cor da espera",
          `(() => { const p = ${geral}?.querySelector(".pontinho.esperando"), n = ${workspace}?.querySelector('li[data-aba="${outra}"] .nome');
            return !!p && !!n && getComputedStyle(n).color === getComputedStyle(p).backgroundColor &&
              !n.closest(".linha").innerText.includes("espera você"); })()`);
      } finally {
        clearInterval(deNovo);
      }
      execFileSync(KEEP, ["estado", "--limpar", "--workspace", WORKSPACE, "--aba", String(outra)]);
      await espera("o cabeçalho de volta ao fim da geral, sem pontinho",
        `${geral}?.getAttribute("aria-label") === ${JSON.stringify(`${WORKSPACE}, terminou`)} && !${geral}.querySelector(".pontinho")`);
      passo("o cabeçalho do workspace diz o workspace inteiro sem palavra: a outra aba que trabalha ou espera tem o pontinho dela, e o nome de quem espera a cor da espera; apertado, o nome fica inteiro");
    }
    await tocaNoElemento(geral, "abrir a aba geral pelo título do workspace");
    await espera("a geral anexada", `!!document.querySelector(".xterm-rows") && !document.querySelector(".aviso")`);
    await digita(`printf geral > ${MARCA}.geral`);
    await esperaArquivo("o comando na aba geral", `${MARCA}.geral`, "geral");
    const anexada = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas.find(
      (a) => a.workspace === WORKSPACE && a.aba === Number(idGeral));
    if (!anexada?.clientes) throw new Error("o título não anexou à aba geral indicada por keep geral");
    await voltar();
    await espera("a lista depois da geral", `${geral} && !document.querySelector(".xterm-rows")`);
    passo("o título da aba geral é a única linha de cabeçalho, mostra os três estados e abre a sessão certa");

    console.log("==> o tamanho da aba no computador");
    // The computer's window never changes. While it shows a tab (the keep client in a terminal of 120×40, as the macOS
    // app's surface runs it, with the file that says whether the tab is on the screen), the phone that opens the same
    // tab draws the computer's grid in the tab's font, the lines whole and the rest to the side, and the window keeps
    // its size, used or left alone; with the tab hidden there (another tab in front), the tab has the phone's width. Until 0.3.210 the
    // daemon fitted the tab to the phone and the Mac drew a narrow column of it; in 0.3.257 to 0.3.260 a Mac left alone
    // for 15 s gave it to the phone, and in 0.3.261 to 0.3.265 the phone always had it: the window there narrowed.
    const cliente = new URL("./android-e2e-cliente.py", import.meta.url).pathname;
    const tamanhoDaGeral = () => {
      const t = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas.find(
        (a) => a.workspace === WORKSPACE && a.aba === Number(idGeral))?.tamanho;
      return t ? `${t.colunas}x${t.linhas}` : "";
    };
    const esperaOTamanho = async (descricao, teste, segundos = 15) => {
      for (let i = 0; i < segundos * 10; i++) {
        if (teste()) return;
        await dorme(100);
      }
      throw new Error(`no computador, não veio: ${descricao} (a geral está em ${tamanhoDaGeral()})`);
    };
    // The phone's width: fewer than 60 columns on 360 dp, wherever the rows come from.
    const colunas = () => Number(tamanhoDaGeral().split("x")[0]) || 0;
    const naLarguraDoCelular = () => colunas() > 0 && colunas() < 60;
    const soEste = async (tamanho, ms) => {
      const vistos = new Set();
      for (const fim = Date.now() + ms; Date.now() < fim; await dorme(100)) vistos.add(tamanhoDaGeral());
      if (vistos.size !== 1 || !vistos.has(tamanho)) throw new Error(`a aba mudou de tamanho sem ninguém tocar: ${JSON.stringify([...vistos])}`);
    };
    const inteira = `(() => { const t = document.querySelector(".terminal"), x = document.querySelector(".xterm-screen");
      return t.scrollWidth <= t.clientWidth && t.scrollLeft === 0 && x.getBoundingClientRect().right <= innerWidth &&
        getComputedStyle(document.querySelector(".xterm-viewport")).backgroundColor === "rgba(0, 0, 0, 0)"; })()`;
    // The computer's grid at a font bigger than where it fits, in a full-screen program: the rest to the side, no black
    // band beside the lines.
    const restoAoLado = `(() => { const t = document.querySelector(".terminal"); return t.scrollWidth - t.clientWidth >= 100 &&
      getComputedStyle(document.querySelector(".xterm-viewport")).backgroundColor === "rgba(0, 0, 0, 0)"; })()`;
    // The same grid with text: its rows flowing at the phone's width, nothing to the side (reflui.ts, 0.3.283).
    const fluiNaLargura = `(() => { const t = document.querySelector(".terminal.reflui"), x = document.querySelector(".xterm-screen");
      return !!t && t.scrollWidth <= t.clientWidth && t.scrollLeft === 0 && x.getBoundingClientRect().right <= innerWidth + 1 &&
        getComputedStyle(document.querySelector(".xterm-viewport")).backgroundColor === "rgba(0, 0, 0, 0)"; })()`;
    const pastaDoMac = `${MARCA}.mac`;
    mkdirSync(pastaDoMac, { recursive: true });
    const mostra = (sim) => writeFileSync(join(pastaDoMac, "showing"), sim ? "1" : "0");
    mostra(true);
    const abreOMac = () => spawn("python3", [cliente, KEEP, WORKSPACE, idGeral, "120", "40", pastaDoMac], { stdio: "ignore" });
    let mac = abreOMac();
    try {
      await esperaOTamanho("a janela do computador na geral", () => tamanhoDaGeral() === "120x40");
      const vistos = new Set();
      const amostra = setInterval(() => vistos.add(tamanhoDaGeral()), 100);
      try {
        await tocaNoElemento(geral, "abrir no celular a aba geral que o computador mostra");
        await espera("a geral no celular, no tamanho do computador",
          `!!document.querySelector(".terminal.na-grade .xterm-rows") && !document.querySelector(".aviso")`, 30);
        // The computer's 120 columns in the tab's font, Aparência's as on any other tab: a line of 100 flows on the
        // phone's lines, all of it in sight, and a rule of 100 is cut at the side on one line, not broken in pieces
        // (0.3.283; 0.3.276 drew the lines whole with the rest to the side, which the phone cut off; until 0.3.275 the
        // tab opened where the 120 fit, and read small on the phone; 0.3.269 broke the grid's rows themselves).
        const daAba = `Object.entries(JSON.parse(localStorage.getItem("keep.fontes-das-abas") ?? "{}")).filter(([k]) =>
          k.endsWith(${JSON.stringify(`\n${WORKSPACE}\n${idGeral}`)})).map(([, f]) => f)`;
        const daPinca = `JSON.stringify([visualViewport.scale, getComputedStyle(document.querySelector(".xterm-rows")).fontSize, localStorage.getItem("keep.fonte"), ${daAba}])`;
        const antes = JSON.parse(await avalia(daPinca));
        if (antes[1] !== `${antes[2]}px` || antes[3].length) throw new Error(`a aba do computador não abriu na letra da Aparência: ${JSON.stringify(antes)}`);
        await digita("printf '%0100d\\n' 0; printf '\\342\\224\\200%.0s' $(seq 100); echo");
        const linhaDe = (texto, linhas) => `[...document.querySelectorAll(".xterm-rows > div")].some((l) => l.textContent.trim() === ${texto} &&
          l.getBoundingClientRect().right <= innerWidth + 1 && ${linhas}(l.getBoundingClientRect().height / parseFloat(l.style.lineHeight)))`;
        const fluida100 = linhaDe(`"0".repeat(100)`, "((n) => n >= 1.5)");
        const regua100 = linhaDe(`"\u2500".repeat(100)`, "((n) => n < 1.5)");
        await espera("a linha de 100 colunas nas linhas do celular e a régua de 100 cortada numa linha, nada para o lado",
          `${fluida100} && ${regua100} && ${fluiNaLargura}`)
          .catch(async (e) => { throw new Error(`${e.message}; ${await avalia(`document.querySelector(".terminal").scrollWidth - document.querySelector(".terminal").clientWidth`)} px ao lado`); });
        const fundo = `(() => { const t = document.querySelector(".terminal"); return [t.scrollTop, t.scrollHeight - t.clientHeight]; })()`;
        const [topo, sobra] = await avalia(fundo);
        if (sobra < 100) throw new Error(`a tela do computador em ${antes[1]} só passa ${sobra} px da do celular`);
        const t = await avalia(meio(`document.querySelector(".terminal")`));
        await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: t.x, y: t.y + 60 }] });
        for (let y = 40; y >= -60; y -= 20) await manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: t.x, y: t.y + y }] });
        await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
        const [depois] = await avalia(fundo);
        if (depois <= topo && topo < sobra - 1) throw new Error(`o dedo não mostrou o resto da tela do computador: de ${topo} a ${depois} de ${sobra}`);
        // Text held on the computer's grid and taken to the edge of what is in sight, which is not the grid's (it goes
        // past the phone's screen): the grid rolls under the finger, the stretch growing with it, and stops when it is
        // let go (pedido de 11/12/2026: held at the top of the phone's screen, the screen did not roll).
        const zeros = `[...document.querySelectorAll(".xterm-rows > div")].find((l) => l.textContent.trim() === "0".repeat(100))`;
        const [sobe, ponto] = await avalia(`(() => { const t = document.querySelector(".terminal"), l = ${zeros}.getBoundingClientRect(),
          c = t.getBoundingClientRect();
          t.scrollTop = Math.max(0, Math.min(t.scrollHeight - t.clientHeight, t.scrollTop + l.top + l.height / 2 - c.top - c.height / 2));
          const r = ${zeros}.getBoundingClientRect(), sobe = t.scrollTop > 0;
          return [sobe, { x: Math.max(c.left, r.left) + 20, y: r.top + r.height / 2, borda: sobe ? c.top + 2 : c.bottom - 2 }]; })()`);
        const [antesDaBorda] = await avalia(fundo);
        await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: ponto.x, y: ponto.y }] });
        await espera("o texto escolhido na grade do computador", `!!document.querySelector(".copy-mode-selection")`, 5);
        // The held word (the 100 zeros) chosen where it is drawn: a box on each line it flows on, inside its row.
        const sobreOTexto = await avalia(`(() => { const l = ${zeros}.getBoundingClientRect(),
          s = [...document.querySelectorAll(".copy-mode-selection")].map((d) => d.getBoundingClientRect());
          return s.length >= 2 && s.every((r) => r.top >= l.top - 2 && r.bottom <= l.bottom + 2 && r.left >= l.left - 2 && r.right <= l.right + 2); })()`);
        if (!sobreOTexto) throw new Error("o texto escolhido na grade do computador não ficou sobre as linhas em que ele flui");
        for (const f of [0.25, 0.5, 0.75, 1]) {
          await manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: ponto.x, y: ponto.y + (ponto.borda - ponto.y) * f }] });
          await dorme(50);
        }
        await dorme(1000);
        const [naBorda] = await avalia(fundo);
        await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
        await dorme(300);
        const [solto] = await avalia(fundo);
        await dorme(500);
        const [parado] = await avalia(fundo);
        if (sobe ? naBorda >= antesDaBorda : naBorda <= antesDaBorda) {
          throw new Error(`o dedo na borda ${sobe ? "de cima" : "de baixo"} do que está à vista não rolou a grade do computador: ${antesDaBorda} → ${naBorda}`);
        }
        if (parado !== solto) throw new Error(`solto o dedo, a grade do computador seguiu rolando: ${solto} → ${parado}`);
        if (!(await avalia(`!!document.querySelector(".copy-mode-selection")`))) throw new Error("rolada pela borda, a grade largou o texto escolhido");
        await voltar();
        await espera("o texto largado pelo voltar", `!document.querySelector(".copy-mode-selection")`, 5);
        passo(`na grade do computador, o dedo que escolhe texto rola na borda ${sobe ? "de cima" : "de baixo"} do que está à vista (${antesDaBorda} → ${naBorda} px), e para quando solto`);
        // Two fingers bring it down to where the 120 fit, nothing to the side, and up again, the computer's size the
        // same throughout (`vistos`): the font kept for this tab, the same on the phone's own size, neither Aparência's
        // (0.3.270) nor the page's, which Android zoomed until 0.3.253. Left and opened again, the tab is as it was left.
        const reabre = async (como, fonte) => {
          await voltar();
          await espera("a lista depois da geral", `${geral} && !document.querySelector(".xterm-rows")`);
          await tocaNoElemento(geral, `abrir de novo a geral ${como}`);
          await espera(`a geral de novo ${como}`, `!!document.querySelector(".terminal.na-grade .xterm-rows") && !document.querySelector(".aviso") &&
            Math.abs(parseFloat(getComputedStyle(document.querySelector(".xterm-rows")).fontSize) - ${fonte}) <= 0.15`, 30)
            .catch(async (e) => { throw new Error(`${e.message}; ficou ${await avalia(daPinca)}`); });
        };
        // The fingers 160 px apart to 60: under 8 px (fontePincada), below where the 120 fit.
        await pinca(80, 30);
        await espera("a tela do computador no que cabe", `${inteira} && (([escala, fonte, guardada, daAba]) => escala === 1 &&
          parseFloat(fonte) < 8 && guardada === ${JSON.stringify(antes[2])} && daAba.join() === "8")(JSON.parse(${daPinca}))`)
          .catch(async (e) => { throw new Error(`${e.message}; a pinça deixou ${await avalia(daPinca)}`); });
        const cabe = parseFloat(JSON.parse(await avalia(daPinca))[1]);
        await reabre("no que cabe", cabe);
        // Two and a half times as far apart: two and a half times what fits, within 8 and 32; the phone's own width at
        // it is under 60 columns, which the run counts on below.
        const pincada = Math.min(32, Math.max(8, Math.round((cabe * 80) / 32)));
        await pinca(32, 80);
        await espera(`${pincada} px na aba do computador, com as linhas nas do celular`,
          `${daPinca} === ${JSON.stringify(JSON.stringify([1, `${pincada}px`, antes[2], [pincada]]))} && ${fluida100} && ${fluiNaLargura}`)
          .catch(async (e) => { throw new Error(`${e.message}; a pinça deixou ${await avalia(daPinca)}`); });
        await reabre("ampliada", pincada);
        // A program of the whole screen (the alternate one, as vim's) draws for the grid: it keeps it, the rest to the
        // side; back at the prompt, the rows flow again.
        await digita("printf '\\033[?1049h%0100d' 0; sleep 10; printf '\\033[?1049l'");
        await espera("a tela cheia na grade do computador, o resto para o lado", `!document.querySelector(".terminal.reflui") && ${restoAoLado}`, 8);
        await espera("de volta ao prompt, as linhas nas do celular", fluiNaLargura, 20);
        // The Claude Code's whole screen (the alternate one, since its 2.1.346) is rows of text, not a layout: it flows
        // as the normal screen does, nothing to the side (pedido de 11/12/2026: cut at the side on a phone). A copy of
        // the shell called claude is a Claude to the computer's keep (keep_ia::tela::programa), and the list says so.
        const claude = join(dirname(MARCA), "claude");
        // A program of its own (macOS kills a copy of a system binary): the whole screen, a row of 100 zeros, 30 s, and
        // back, with no child to be the tab's program instead.
        writeFileSync(`${claude}.c`, `#include <stdio.h>
#include <unistd.h>
int main(void) { printf("\\033[?1049htela-do-claude"); for (int i = 0; i < 100; i++) putchar('0'); fflush(stdout);
  sleep(40); printf("\\033[?1049l"); fflush(stdout); return 0; }
`);
        execFileSync("cc", ["-o", claude, `${claude}.c`]);
        await digita(claude);
        await espera("a tela cheia do Claude nas linhas do celular, nada para o lado",
          `document.querySelector(".xterm-rows").innerText.includes("tela-do-claude") && ${fluiNaLargura}`, 35)
          .catch(async (e) => {
            const daAba = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas
              .find((a) => a.workspace === WORKSPACE && String(a.aba) === String(idGeral));
            const classe = await avalia(`document.querySelector(".terminal")?.className`);
            throw new Error(`${e.message}; o computador diz da aba: ${JSON.stringify({ comando: daAba?.comando, ia: daAba?.ia })}; o terminal: ${classe}`);
          });
        // Its screen gone (the alternate one leaves nothing behind), back at the prompt.
        await espera("o programa claude fechado, as linhas nas do celular",
          `!document.querySelector(".xterm-rows").innerText.includes("tela-do-claude") && ${fluiNaLargura}`, 50);
        // Longer than the phone's polling of the viewers: the computer never lost its size meanwhile.
        await dorme(4000);
        await voltar();
        await espera("a lista depois da geral", `${geral} && !document.querySelector(".xterm-rows")`);
        await dorme(1000);
      } finally {
        clearInterval(amostra);
      }
      vistos.delete("");
      if (vistos.size !== 1 || !vistos.has("120x40")) {
        throw new Error(`o celular mudou o tamanho da aba que o computador mostra: ${JSON.stringify([...vistos])}`);
      }
      // With Android's font at 1.15 and the width of a phone of 360 dp, as on the phone where the lines went past the
      // side and a black band crossed them (0.3.254): the computer's lines whole on the phone's width, no side to
      // scroll to and no black band. The tab hidden on the computer: the phone's width, its lines whole too; shown
      // again: the computer's size at once. The app behind and in front again: the computer's size throughout.
      adb("shell", "settings", "put", "system", "font_scale", "1.15");
      adb("shell", "wm", "density", "480");
      try {
        await tocaNoElemento(geral, "abrir de novo a geral que o computador mostra");
        await espera("a geral no tamanho do computador", `!!document.querySelector(".terminal.na-grade .xterm-rows") && !document.querySelector(".aviso")`, 30);
        await espera("as linhas do computador nas do celular, na letra da aba, sem faixa preta", `innerWidth < 380 && ${fluiNaLargura}`, 15);
        await soEste("120x40", 3000);
        mostra(false);
        await esperaOTamanho("a geral na largura do celular, com a aba escondida no computador", naLarguraDoCelular, 5);
        await espera("o celular desenhando na largura dele", `!!document.querySelector(".xterm-rows") && !document.querySelector(".terminal.na-grade")`, 10);
        await digita("printf '%060d\\n' 0");
        await espera("a linha de 60 colunas quebrada na largura do celular",
          `!document.querySelector(".xterm-rows").innerText.includes("0".repeat(60)) && innerWidth < 380 && ${inteira}`, 10);
        // Measured with the keyboard up, which takes rows: the same while nobody touches anything.
        const doCelular = tamanhoDaGeral();
        await soEste(doCelular, 3000);
        mostra(true);
        const mostrou = Date.now();
        await esperaOTamanho("o tamanho de volta ao computador que mostra a aba", () => tamanhoDaGeral() === "120x40", 5);
        const levou = Date.now() - mostrou;
        if (levou > 1500) throw new Error(`a janela do computador levou ${levou} ms para ter o tamanho dela de volta`);
        await espera("o celular no tamanho do computador de novo, as linhas nas dele", `!!document.querySelector(".terminal.na-grade") && ${fluiNaLargura}`, 10);
        adb("shell", "input", "keyevent", "KEYCODE_HOME");
        await dorme(1500);
        adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);
        await espera("de volta à frente, no tamanho do computador, as linhas nas do celular", `!!document.querySelector(".terminal.na-grade") && ${fluiNaLargura}`, 15);
        await soEste("120x40", 3000);
        await voltar();
        await espera("a lista depois da geral", `${geral} && !document.querySelector(".xterm-rows")`);
        passo(`com a aba na janela do computador, o celular desenha os 120x40 dele na letra da aba em 360 dp com a fonte do Android em 1.15, as linhas nas do celular, nada para o lado, sem faixa preta e sem mudar a janela, também com o app atrás e de novo na frente; escondida no computador, a aba vai à largura do celular (${doCelular}), e mostrada de novo volta aos 120x40 em ${levou} ms`);
      } finally {
        mostra(true);
        adb("shell", "wm", "density", "reset");
        adb("shell", "settings", "put", "system", "font_scale", "1.0");
      }
      // The computer gone, the phone alone sizes the tab; the computer back, it takes its size back.
      mac.kill();
      await tocaNoElemento(geral, "abrir a geral sozinho no celular");
      await espera("a geral no tamanho do celular", `!!document.querySelector(".xterm-rows") && !document.querySelector(".terminal.na-grade")`, 30);
      await esperaOTamanho("a geral no tamanho do celular", () => !["", "120x40"].includes(tamanhoDaGeral()));
      const sozinho = tamanhoDaGeral();
      mac = abreOMac();
      await esperaOTamanho("o tamanho de volta ao computador que veio olhar", () => tamanhoDaGeral() === "120x40", 15);
      await espera("o celular no tamanho do computador que veio", `!!document.querySelector(".terminal.na-grade .xterm-rows")`, 15);
      await voltar();
      await espera("a lista depois da geral", `${geral} && !document.querySelector(".xterm-rows")`);
      passo("a aba que o computador mostra abre na letra da Aparência, como as outras, com as linhas nas do celular e a régua cortada numa linha; a tela cheia de um programa fica na grade, o resto para o lado, e a do Claude flui nas linhas do celular; dois dedos a levam ao tamanho em que cabe e a aumentam de novo, sem ampliar a página nem mudar o tamanho de lá; fechada e aberta de novo, a aba volta como ficou, sem mudar a fonte das outras");
      passo(`a janela do computador fica em 120x40 com a mesma aba aberta no celular e depois que ele sai; sozinho, o celular a deixa em ${sozinho}, e o computador que volta a olhar retoma o tamanho dele`);
    } finally {
      mac.kill();
    }

    console.log("==> a aba");
    const abreAAba = async () => {
      await tocaNoElemento(`${workspace}?.querySelector("button.linha")`, "a aba do workspace");
      await espera("o terminal", `!!document.querySelector(".xterm-rows") && !document.querySelector(".aviso")`, 60);
    };
    await abreAAba();
    const terminal = `document.querySelector(".xterm-rows")`;
    const listaVisivel = `document.querySelector('[aria-label="Workspaces"]').getBoundingClientRect().width > 0`;
    const dobra = `${workspace}?.querySelector("button[aria-expanded]")`;
    await avalia(`window.terminalAntesDaGaveta = ${terminal}; true`);
    await espera("terminal em largura inteira, sem barra lateral", `!(${listaVisivel})`);
    await tocaNoElemento(`document.querySelector('button[aria-label="Mostrar o painel de abas"]')`, "mostrar o painel de abas");
    await espera("a gaveta com o mesmo terminal atrás", `${listaVisivel} && ${terminal} === window.terminalAntesDaGaveta`);
    await tocaNoElemento(dobra, "recolher o workspace");
    await espera("as abas recolhidas com a sessão mantida", `${dobra}?.getAttribute("aria-expanded") === "false" &&
      !${workspace}?.querySelector(".lista").getBoundingClientRect().height && ${terminal} === window.terminalAntesDaGaveta`);
    await tocaNoElemento(`document.querySelector('button[aria-label="Fechar o painel de abas"]')`, "fechar o painel de abas");
    await espera("o mesmo terminal em tela cheia de novo", `!(${listaVisivel}) && ${terminal} === window.terminalAntesDaGaveta`);
    passo("a gaveta abre e fecha sem desconectar nem recriar o terminal");

    await tocaNoElemento(`document.querySelector('button[aria-label="Mostrar o painel de abas"]')`, "abrir a gaveta antes de alargar");
    await espera("a gaveta aberta antes de alargar", listaVisivel);
    await espera("o workspace ainda recolhido", `${dobra}?.getAttribute("aria-expanded") === "false"`);
    await tocaNoElemento(dobra, "expandir o workspace outra vez");
    await espera("as abas visíveis outra vez", `${workspace}?.querySelector(".lista").getBoundingClientRect().height > 0`);
    passo("o workspace recolhe sem fechar a aba, fica recolhido ao reabrir a gaveta e volta a listar as abas");
    const tamanhoDaTela = await manda("Emulation.setDeviceMetricsOverride", { width: 900, height: 720, deviceScaleFactor: 1, mobile: true });
    if (tamanhoDaTela.error) throw new Error(tamanhoDaTela.error.message);
    try {
      await espera("a barra lateral ao lado do mesmo terminal em largura de computador",
        `${listaVisivel} && ${terminal} === window.terminalAntesDaGaveta &&
          document.querySelector('[aria-label="Workspaces"]').getBoundingClientRect().right <=
            document.querySelector("main.terminal-area").getBoundingClientRect().left`);
    } finally {
      await manda("Emulation.clearDeviceMetricsOverride");
    }
    await espera("o layout de celular de volta", `!(${listaVisivel})`);
    passo("ao alargar a tela, a barra lateral se firma ao lado do mesmo terminal");

    await tocaNoElemento(`document.querySelector('button[aria-label="Mostrar o painel de abas"]')`, "mostrar as outras abas");
    const outra = `${workspace}?.querySelectorAll("button.linha")[1]`;
    await tocaNoElemento(outra, "a segunda aba do workspace");
    await espera("a segunda aba aberta", `${terminal} && ${terminal} !== window.terminalAntesDaGaveta && !document.querySelector(".aviso")`);
    await voltar();
    await espera("a lista sem voltar à primeira aba", `!(${terminal}) && ${listaVisivel}`);
    passo("trocar de aba na gaveta e voltar leva direto à lista");
    await abreAAba();
    await avalia(anotaAvisos);
    await digita("echo marca-$((40+2))");
    await espera("a saída do comando", `document.querySelector(".xterm-rows").innerText.includes("marca-42")`);
    passo("o que se digita pela WebView roda lá: marca-42");
    adb("shell", "input", "text", "'echo%sadb-$((5*5))'");
    adb("shell", "input", "keyevent", "66");
    await espera("a saída do teclado do Android", `document.querySelector(".xterm-rows").innerText.includes("adb-25")`);
    passo("o que se digita pelo teclado do Android também: adb-25");
    passo(`e o teclado entrega cada tecla, sem sugestões nem palavras compostas (inputType 0x${semSugestoes()})`);

    console.log("==> a sugestão do teclado");
    // Gboard suggests over the terminal all the same. Its calls reach the page as Chromium hands them over
    // (ImeAdapterImpl): a keydown with keyCode 229 before each. A word composed and the suggestion committed over it;
    // then words already put, each deleted and the chosen one put in its place before xterm.js looks, for which it
    // sent the field's whole text: all that was typed, again after the line (teclado.ts).
    const ime = async (f) => {
      await manda("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Unidentified", windowsVirtualKeyCode: 229 });
      await f();
      await manda("Input.dispatchKeyEvent", { type: "keyUp", key: "Unidentified", windowsVirtualKeyCode: 229 });
    };
    const sugere = (campo, tamanho, escolhida) =>
      avalia(`(() => {
        const t = ${campo};
        const tecla = (tipo) => {
          const e = new KeyboardEvent(tipo, { key: "Unidentified", bubbles: true, cancelable: true });
          Object.defineProperty(e, "keyCode", { value: 229 });
          t.dispatchEvent(e);
        };
        const muda = (texto, de, ate, tipo) => {
          t.setRangeText(texto, de, ate, "end");
          t.dispatchEvent(new InputEvent("input", { inputType: tipo, data: texto || null, bubbles: true, composed: true }));
        };
        const fim = t.value.length;
        tecla("keydown"); muda("", fim - ${tamanho}, fim, "deleteContentBackward"); tecla("keyup");
        tecla("keydown"); muda(${JSON.stringify(escolhida)}, fim - ${tamanho}, fim - ${tamanho}, "insertText"); tecla("keyup");
      })()`);
    await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
    for (const c of "echo sug-$((2+3)) ") await ime(() => manda("Input.insertText", { text: c }));
    for (const parte of ["w", "wr", "wro", "wrol"]) {
      await ime(() => manda("Input.imeSetComposition", { text: parte, selectionStart: parte.length, selectionEnd: parte.length }));
    }
    await ime(() => manda("Input.insertText", { text: "world" }));
    await ime(() => manda("Input.insertText", { text: " " }));
    for (const c of "helo") await ime(() => manda("Input.insertText", { text: c }));
    const doTerminal = `document.querySelector(".xterm-helper-textarea")`;
    await sugere(doTerminal, 4, "hello ");
    for (const c of "teh") await ime(() => manda("Input.insertText", { text: c }));
    await sugere(doTerminal, 3, "the");
    // Gboard's other way to put a suggestion in: the word already there composed over again (Android's
    // setComposingRegion), at the end, then one with an accent and a word after it.
    const recompoe = async (texto, de, ate) => {
      await ime(() => manda("Input.imeSetComposition", {
        text: texto, selectionStart: texto.length, selectionEnd: texto.length, replacementStart: de, replacementEnd: ate,
      }));
      await ime(() => manda("Input.insertText", { text: texto }));
    };
    for (const c of " voce helo") await ime(() => manda("Input.insertText", { text: c }));
    const fimDoCampo = await avalia(`${doTerminal}.value.length`);
    await recompoe("hello", fimDoCampo - 4, fimDoCampo);
    await recompoe("você", fimDoCampo - 9, fimDoCampo - 5);
    await dorme(500);
    for (const type of ["keyDown", "keyUp"]) {
      await manda("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: type === "keyDown" ? "\r" : undefined });
    }
    const linhaSo = (texto) =>
      `document.querySelector(".xterm-rows").innerText.split("\\n").some((l) => l.trim() === ${JSON.stringify(texto)})`;
    await espera("a linha com as palavras sugeridas, uma vez só", linhaSo("sug-5 world hello the você hello"), 15).catch(async (e) => {
      throw new Error(`${e.message}; a linha que chegou: ${await avalia(`document.querySelector(".xterm-rows").innerText.split("\\n").filter((l) => l.includes("sug-")).join(" | ")`)}`);
    });
    passo("a palavra composta e as sugestões sobre palavras já escritas chegam trocadas, sem o texto de novo: sug-5 world hello the você hello");
    // Right after a message is sent: the suggestion is for the new one alone.
    for (const c of "ehco") await ime(() => manda("Input.insertText", { text: c }));
    await recompoe("echo", 0, 4);
    for (const c of " enviada-$((4+3))") await ime(() => manda("Input.insertText", { text: c }));
    for (const type of ["keyDown", "keyUp"]) {
      await manda("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: type === "keyDown" ? "\r" : undefined });
    }
    await espera("a sugestão aceita logo depois do Enter", linhaSo("enviada-7"), 15);
    passo("a sugestão aceita logo depois do Enter troca só a palavra nova: enviada-7");

    console.log("==> senha na tela");
    // The shell there counts what was read: `lido-7` is its answer, not an echo of the keys.
    await digita("read -s -p 'Password: ' x; echo lido-${#x}");
    await esperaProtecao("o pedido de senha", true);
    passo("com o pedido de senha na tela, nada de captura");
    await digita("segredo");
    await espera("o fim do pedido", `document.querySelector(".xterm-rows").innerText.includes("lido-7")`);
    await esperaProtecao("depois da senha", false);
    passo("respondido, a proteção sai");

    console.log("==> a rede cai e volta");
    adb("shell", "svc", "wifi", "disable");
    await espera("a volta depois do Wi-Fi", `window.__avisos.some((a) => a.startsWith("Sem conexão")) && !document.querySelector(".aviso")`, 60);
    passo(`sem Wi-Fi, a aba caiu e voltou pelos dados móveis: ${await avalia("JSON.stringify(window.__avisos)")}`);
    adb("shell", "svc", "wifi", "enable");
    // From here on, the Wi-Fi alone: after an airplane the tab would come back over the mobile data first, which
    // Android ends 30 s after the Wi-Fi is up, and what is typed as that connection goes does not get there.
    adb("shell", "svc", "data", "disable");
    await avalia("window.__avisos = []");
    adb("shell", "cmd", "connectivity", "airplane-mode", "enable");
    await espera("o aviso sem rede", `(document.querySelector(".aviso")?.innerText ?? "").startsWith("Sem conexão")`, 60);
    await dorme(5000);
    if ((await aviso()) === "") throw new Error("sem rede nenhuma, a aba disse que estava conectada");
    soltaOQueFicou();
    passo(`sem rede nenhuma: ${await aviso()}`);
    adb("shell", "cmd", "connectivity", "airplane-mode", "disable");
    await espera("a volta da rede", `!document.querySelector(".aviso")`, 90);
    // The screen comes with the attach made again, a moment after the notice goes.
    await espera("a tela como era", `["marca-42", "adb-25"].every((t) => document.querySelector(".xterm-rows").innerText.includes(t))`, 30);
    passo("de volta, com a tela como era");
    await digita("echo volta-$((6*7))");
    await espera("a saída depois da volta", `document.querySelector(".xterm-rows").innerText.includes("volta-42")`);
    passo("e o teclado de novo: volta-42");

    console.log("==> a barra de teclas");
    const tecla = (rotulo) =>
      `[...document.querySelectorAll(".teclas .tecla")].find((b) => b.textContent === ${JSON.stringify(rotulo)})`;
    const rotulos = () => avalia(`JSON.stringify([...document.querySelectorAll(".teclas .tecla")].map((b) => b.textContent))`);
    const tocaNaTecla = (rotulo) => tocaNoElemento(tecla(rotulo), `a tecla ${rotulo}`);
    const acesa = (rotulo) => espera(`a tecla ${rotulo || "nenhuma"} acesa`, `(document.querySelector(".tecla.ligada")?.textContent ?? "") === ${JSON.stringify(rotulo)}`);
    const naTela = (texto) => `document.querySelector(".xterm-rows").innerText.includes(${JSON.stringify(texto)})`;
    const padrao = JSON.stringify(["Esc", "Tab", "Ctrl", "Alt", "←", "↑", "↓", "→", "|", "~", "/", "✥", "Colar", "Copiar", "Compor"]);
    if ((await rotulos()) !== padrao) throw new Error(`a barra não é a do começo: ${await rotulos()}`);
    // cat -v shows what reaches the computer: Alt and Ctrl, lit on the bar, go to the next key from Android's keyboard
    // (which reaches the terminal only if the tap left the focus there), and the arrow as the terminal asks for it.
    await digita("stty -echo; cat -v; stty echo");
    await dorme(500);
    await tocaNaTecla("Alt");
    await acesa("Alt");
    adb("shell", "input", "text", "x");
    await acesa("");
    await tocaNaTecla("Ctrl");
    await acesa("Ctrl");
    adb("shell", "input", "text", "a");
    await acesa("");
    await tocaNaTecla("←");
    await dorme(500);
    adb("shell", "input", "keyevent", "66");
    await espera("o que o cat recebeu", naTela("^[x^A^[[D"));
    passo("Alt e Ctrl da barra valem para a tecla seguinte do teclado do Android, e a seta vai como o terminal pede: ^[x^A^[[D");
    await tocaNaTecla("Ctrl");
    await acesa("Ctrl");
    adb("shell", "input", "text", "d");
    await acesa("");
    await digita("echo fim-$((1+1))");
    await espera("o fim do cat pelo Ctrl-D da barra", naTela("fim-2"));
    passo("o Ctrl-D da barra fechou o cat, e o foco ficou no terminal o tempo todo");

    console.log("==> o joystick");
    // A short push to the left, then x and Enter: the arrows put the x one, two or three places before the end of
    // the line (how many, the emulator's speed decides), never at the end.
    await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
    await manda("Input.insertText", { text: "echo joy-123" });
    const j = await espera("o joystick", meio(`document.querySelector(".joystick")`));
    await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: j.x, y: j.y }] });
    void manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: j.x - 20, y: j.y }] });
    await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await dorme(500);
    await digita("x");
    const editada = await espera("a linha editada pelo joystick", `document.querySelector(".xterm-rows").innerText.match(/joy-(12x3|1x23|x123)/)?.[0]`);
    passo(`o joystick para a esquerda levou o cursor para trás na linha: ${editada}`);

    console.log("==> colar e copiar");
    await avalia(`window.__TAURI_INTERNALS__.invoke("copia", { texto: "echo cola-$((6*7))" })`);
    await tocaNaTecla("Colar");
    await espera("o texto colado na linha", naTela("echo cola-$((6*7))"));
    adb("shell", "input", "keyevent", "66");
    await espera("a saída do que foi colado", naTela("cola-42"));
    passo("Colar pôs na linha o que estava na área de transferência do Android: cola-42");
    await tocaNaTecla("Copiar");
    await espera("o texto da aba para copiar", `document.querySelector(".copia textarea")?.value.includes("cola-42")`);
    await toca("Copiar tudo");
    await espera("a aba de novo", `!document.querySelector(".copia") && !!document.querySelector(".xterm-rows")`);
    const copiado = await avalia(`window.__TAURI_INTERNALS__.invoke("cola").then((c) => c.texto)`);
    if (!copiado.includes("fim-2") || !copiado.includes("cola-42")) throw new Error(`Copiar tudo não pôs a aba na área de transferência: ${copiado.slice(-300)}`);
    passo("Copiar, sem nada escolhido, mostra o texto da aba, e Copiar tudo o pôs na área de transferência");
    await tocaNaTecla("Copiar");
    await espera("o texto da aba para copiar", `!!document.querySelector(".copia")`);
    await voltar();
    await espera("a aba de novo", `!document.querySelector(".copia") && !!document.querySelector(".xterm-rows")`);
    passo("o voltar do Android fecha o texto e fica na aba");

    console.log("==> anexar pela barra");
    // The clip at the start of the bar, whatever its keys: the file chosen goes to the computer, and its path into the
    // line, where the cursor is. The folder there is made by the send, when there is none. Until 0.3.256 a file went
    // only from Compor, and nothing on the bar's first screen led there.
    const daqui = dirname(MARCA);
    const naLinha = (texto) => `document.querySelector(".xterm-rows").innerText.replace(/\\n/g, "").includes(${JSON.stringify(texto)})`;
    const clipe = `document.querySelector('.barra-de-teclas button[aria-label="Anexar arquivo"]')`;
    rmSync(`${daqui}/anexos`, { recursive: true, force: true });
    await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
    await manda("Input.insertText", { text: "cmp " });
    await tocaNoElemento(clipe, "o clipe da barra");
    await escolheNoSeletor(ANEXO_NOME);
    await espera("o caminho do arquivo na linha", naLinha(`cmp ${daqui}/anexos/`), 60);
    await digita(`${ANEXO_LOCAL} && touch ${MARCA}.clipe`);
    await esperaArquivo("o cmp do arquivo enviado pelo clipe", `${MARCA}.clipe`, "");
    if (await avalia(`!!document.querySelector(".envios")`)) throw new Error("o arquivo que foi ficou dito sobre a barra");
    passo("o clipe da barra manda o arquivo do seletor ao computador, sem a pasta de anexos lá, e põe o caminho na linha: o cmp o achou igual");
    // A send that fails says why, over the bar, until the × takes it away: here the folder there cannot be made.
    rmSync(`${daqui}/anexos`, { recursive: true });
    writeFileSync(`${daqui}/anexos`, "não é uma pasta");
    try {
      await tocaNoElemento(clipe, "o clipe da barra, sem como guardar lá");
      await escolheNoSeletor(ANEXO_NOME);
      const falha = await espera("o envio que falhou, com o motivo", `document.querySelector(".envios .falhou")?.innerText`, 60);
      if (!falha.includes("não foi") || !falha.includes(`${daqui}/anexos`)) throw new Error(`a falha não diz o motivo: ${falha}`);
      await tocaNoElemento(`document.querySelector(".envios .falhou .tira")`, "o × da falha");
      await espera("a falha tirada", `!document.querySelector(".envios")`);
      passo(`o envio que falha diz por quê sobre a barra, até o ×: ${falha.replace(/\s+/g, " ").trim()}`);
    } finally {
      rmSync(`${daqui}/anexos`, { force: true });
    }
    // An image copied in another app (put in the clipboard as the system lends one: its address in the media store),
    // pasted with Colar: it goes as a file, and its path into the line. Until 0.3.256 Colar pasted its address as text.
    const imagem = `keep-e2e-${Date.now()}.png`;
    adb("shell", "screencap", "-p", `/sdcard/Pictures/${imagem}`);
    try {
      adb("shell", "am", "broadcast", "-a", "android.intent.action.MEDIA_SCANNER_SCAN_FILE", "-d", `file:///sdcard/Pictures/${imagem}`);
      let id = "";
      for (let i = 0; i < 40 && !id; i++) {
        id = adb("shell", `content query --uri content://media/external/images/media --projection _id --where "_display_name='${imagem}'"`)
          .match(/_id=(\d+)/)?.[1] ?? "";
        if (!id) await dorme(250);
      }
      if (!id) throw new Error(`a imagem ${imagem} não entrou na galeria do emulador`);
      const copiada = adb("shell", `CLASSPATH=${COPIA_IMAGEM} app_process / CopiaImagem content://media/external/images/media/${id}`);
      if (!copiada.includes("copiada")) throw new Error(`a imagem não foi para a área de transferência: ${copiada}`);
      writeFileSync(`${daqui}/imagem.png`, execFileSync(ADB, ["-s", SERIAL, "exec-out", "cat", `/sdcard/Pictures/${imagem}`], { maxBuffer: 1 << 26 }));
      await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
      // A command of its own: the first send's line is still on the screen.
      await manda("Input.insertText", { text: "cmp -s " });
      await tocaNaTecla("Colar");
      await espera("o caminho da imagem colada na linha", naLinha(`cmp -s ${daqui}/anexos/`), 60);
      await digita(`${daqui}/imagem.png && touch ${MARCA}.colada`);
      await esperaArquivo("o cmp da imagem colada", `${MARCA}.colada`, "");
      passo("Colar, com uma imagem copiada, a manda ao computador e põe o caminho dela na linha: o cmp a achou igual");
    } finally {
      adb("shell", "rm", "-f", `/sdcard/Pictures/${imagem}`);
    }

    console.log("==> rolar o histórico");
    // One finger down the terminal brings back what went past the top of the screen: during a long output and after.
    const linhasNaTela = () => avalia(`document.querySelector(".xterm-rows").innerText`);
    const numeros = async (marca) => [...(await linhasNaTela()).matchAll(new RegExp(`${marca}-(\\d+)`, "g"))].map((m) => Number(m[1]));
    const rolaComODedo = async (vezes) => {
      const c = await avalia(meio(`document.querySelector(".terminal")`));
      for (let v = 0; v < vezes; v++) {
        const toque = await dedoComHora(16);
        await toque("touchStart", [{ x: c.x, y: c.y - 150, id: 0 }]);
        for (let d = 20; d <= 300; d += 20) await toque("touchMove", [{ x: c.x, y: c.y - 150 + d, id: 0 }]);
        await toque("touchEnd", []);
        // The history slides on after the finger (a second and a half at most): what is read after, it has stopped at.
        await dorme(2000);
      }
    };
    // Nothing in the history before it: two flings may reach the top.
    await digita("printf '\\033[H\\033[2J\\033[3J'");
    await digita("for i in $(seq 1 300); do echo correndo-$i; sleep 0.04; done; echo fim-da-corrida");
    await espera("a saída correndo", `/correndo-(4|5|6)\\d/.test(document.querySelector(".xterm-rows").innerText)`);
    await rolaComODedo(2);
    const durante = await numeros("correndo");
    await dorme(1500);
    const depoisDeUmTempo = await numeros("correndo");
    if (!durante.length || Math.min(...durante) > 20 || Math.max(...depoisDeUmTempo) !== Math.max(...durante)) {
      throw new Error(`o dedo não rolou o histórico durante a saída: ${JSON.stringify({ durante, depoisDeUmTempo })}`);
    }
    // Typed while it runs, it goes once it ends; typing brings the screen back to the end.
    await digita("echo depois-da-corrida");
    await espera("a saída no fim e a tela de volta ao fim", `document.querySelector(".xterm-rows").innerText.includes("depois-da-corrida")`, 40);
    await rolaComODedo(3);
    const passada = await numeros("correndo");
    if (!passada.length || Math.max(...passada) > 270) throw new Error(`o dedo não rolou o histórico depois da saída: ${JSON.stringify(passada)}`);
    // The screen sent whole again (the attach made again here, as when the computer could not keep up with this
    // device): the same lines stay on it.
    // No network at all (the airplane), then the network back: the tab drops and is attached again.
    await avalia("window.__avisos = []");
    adb("shell", "cmd", "connectivity", "airplane-mode", "enable");
    try {
      await espera("a aba sem rede", `window.__avisos.some((a) => a.startsWith("Sem conexão"))`, 60);
      soltaOQueFicou();
    } finally {
      adb("shell", "cmd", "connectivity", "airplane-mode", "disable");
    }
    await espera("a aba de volta com a rede", `!document.querySelector(".aviso")`, 90);
    await espera("a tela inteira escrita de novo", `/correndo-\\d/.test(document.querySelector(".xterm-rows").innerText)`, 10).catch(() => {});
    const repintada = await numeros("correndo");
    if (!repintada.length || Math.max(...repintada) > 270) throw new Error(`a tela inteira de novo levou a aba ao fim: ${JSON.stringify(repintada)}`);
    passo(`um dedo para baixo traz de volta o que passou do alto da tela, com a saída correndo (correndo-${Math.min(...durante)}) e depois dela (correndo-${Math.min(...passada)}), e a tela inteira mandada de novo fica onde estava`);

    console.log("==> a rolagem lisa");
    // Long flings through a long history, as a finger does them (400 px in 120 ms by the events' own times, then let
    // go): the history keeps sliding after the finger leaves, as a native list does, and the frames Android drew
    // meanwhile are mostly on time (dumpsys gfxinfo).
    await digita("clear; seq -f 'lisa-%g' 1 3000");
    await espera("as 3000 linhas", `document.querySelector(".xterm-rows").innerText.includes("lisa-3000")`, 40);
    const lisas = () => numeros("lisa");
    const centro = await avalia(meio(`document.querySelector(".terminal")`));
    let deslizou, lentos, p90, rolagem;
    for (let tentativa = 1; ; tentativa++) {
      adb("shell", "dumpsys", "gfxinfo", PACOTE, "reset");
      deslizou = [];
      for (let f = 0; f < 4; f++) {
        const toque = await dedoComHora(7.5);
        await toque("touchStart", [{ x: centro.x, y: centro.y - 200, id: 0 }]);
        for (let d = 25; d <= 400; d += 25) {
          await dorme(7);
          await toque("touchMove", [{ x: centro.x, y: centro.y - 200 + d, id: 0 }]);
        }
        await toque("touchEnd", []);
        const solto = Math.min(...(await lisas()));
        await dorme(1200);
        deslizou.push(solto - Math.min(...(await lisas())));
      }
      const quadros = adb("shell", "dumpsys", "gfxinfo", PACOTE);
      const total = Number(quadros.match(/Total frames rendered: (\d+)/)?.[1] ?? 0);
      lentos = Number(quadros.match(/Janky frames: \d+ \(([\d.]+)%\)/)?.[1] ?? 100);
      p90 = Number(quadros.match(/90th percentile: (\d+)ms/)?.[1] ?? 999);
      rolagem = `${total} quadros, ${lentos}% lentos, 90% em até ${p90} ms; depois de soltar, ${JSON.stringify(deslizou)} linhas`;
      console.log(`    medida: ${rolagem}`);
      const passou = !deslizou.some((l) => l < 5) && lentos <= LENTOS_MAX && p90 <= P90_MAX;
      // Nine frames in ten late is the emulator left without CPU by this Mac's other work, not the app (in a good run,
      // 31%), and the finger's moves then come late too: measured again once the Mac quiets down, at most three times.
      if (passou || !COM_GPU || lentos < 90 || tentativa === 3) break;
      console.log(`    o emulador ficou sem processador (carga ${loadavg()[0].toFixed(1)}): medindo de novo com o Mac mais calmo`);
      for (let espera = 0; espera < 30 && loadavg()[0] >= 10; espera++) await dorme(10_000);
    }
    if (deslizou.some((l) => l < 5)) throw new Error(`o histórico parou com o dedo, sem inércia: ${rolagem}`);
    if (lentos > LENTOS_MAX || p90 > P90_MAX) {
      throw new Error(`a rolagem engasga: ${rolagem} (o limite é ${LENTOS_MAX}% lentos e 90% em até ${P90_MAX} ms)`);
    }
    passo(`a rolagem desliza: ${rolagem}`);
    await digita("clear");

    console.log("==> a rolagem num programa de tela cheia");
    // Claude Code and the Codex draw the whole screen and take the wheel: there the finger goes to the program as wheel
    // steps, and each moves its view a line (measured on Claude Code 2.1). A step per line's height the finger went,
    // and on after it leaves, as the history does. Until 0.3.209 the finger went three lines for one step (xterm.js
    // gives a small wheel in pixels a third of a line), and nothing after it. The program here (android-e2e-tela-cheia.py)
    // logs each step with when it came: those after the finger left are the slide.
    const telaCheia = new URL("./android-e2e-tela-cheia.py", import.meta.url).pathname;
    for (const [opcao, como] of [["", "a roda do mouse, como o Claude Code"], ["--setas", "as setas, como o Codex"]]) {
      const registro = join(dirname(MARCA), `roda${opcao}.log`);
      writeFileSync(registro, "");
      await digita(`python3 ${telaCheia} ${registro} ${opcao}`);
      await espera("o programa de tela cheia", `/tela-1\\d{3}/.test(document.querySelector(".xterm-rows").innerText)`, 20);
      const altura = await avalia(`document.querySelector(".xterm-rows > div").getBoundingClientRect().height`);
      const meioDela = await avalia(meio(`document.querySelector(".terminal")`));
      const passos = () => readFileSync(registro, "utf8").split("\n").filter(Boolean).map((l) => Number(l.split(" ")[0]));
      const medidas = [];
      for (let f = 0; f < 2; f++) {
        const antes = passos().length;
        const toque = await dedoComHora(7.5);
        // How long the screen takes to move after the finger does: the program's answer, from the computer.
        await avalia(`(() => {
          const linhas = document.querySelector(".xterm-rows");
          window.__mexeu = null;
          const desde = performance.now();
          const o = new MutationObserver(() => { window.__mexeu = performance.now() - desde; o.disconnect(); });
          o.observe(linhas, { childList: true, subtree: true, characterData: true });
        })()`);
        const comecou = Date.now();
        await toque("touchStart", [{ x: meioDela.x, y: meioDela.y - 200, id: 0 }]);
        for (let d = 25; d <= 400; d += 25) {
          await dorme(7);
          await toque("touchMove", [{ x: meioDela.x, y: meioDela.y - 200 + d, id: 0 }]);
        }
        await toque("touchEnd", []);
        const soltou = Date.now();
        await dorme(1800);
        const deste = passos().slice(antes);
        const mexeu = await avalia("window.__mexeu");
        medidas.push({
          dedo: Math.round(400 / altura),
          passos: deste.length,
          depoisDeSoltar: deste.filter((t) => t > soltou + 150).length,
          primeiroEm: deste.length ? deste[0] - comecou : null,
          telaMexeuEm: mexeu === null ? null : Math.round(mexeu),
        });
      }
      await digita("q");
      await espera("o programa de tela cheia fechado", `!/tela-1\\d{3}/.test(document.querySelector(".xterm-rows").innerText)`, 20);
      const medida = JSON.stringify(medidas);
      console.log(`    medida (${como}): ${medida}`);
      // Every line the finger went is a step, and the slide after it moves the program on.
      if (medidas.some((m) => m.passos < m.dedo)) throw new Error(`o dedo moveu o programa de tela cheia menos que o dedo andou (${como}): ${medida}`);
      if (medidas.some((m) => m.depoisDeSoltar < 3)) throw new Error(`o programa de tela cheia parou com o dedo, sem inércia (${como}): ${medida}`);
      passo(`num programa de tela cheia, o dedo vai como ${como}, uma linha por linha que andou e com inércia: ${medida}`);
    }
    await digita("clear");

    console.log("==> o link da web");
    // A link a program draws behind its text (OSC 8, as Claude Code draws its own), tapped: Android's browser opens
    // it, with no dialog, and the app's page stays the app's. A script of the page that goes to the web goes there too.
    /** Whether Android started an activity to view `caminho` of example.com since the log was cleared, and which. */
    const abriuNoNavegador = (caminho) => {
      const log = adb("logcat", "-d", "-s", "ActivityTaskManager:I");
      return log.split("\n").find((l) => /START u0 \{act=android\.intent\.action\.VIEW/.test(l) && l.includes(`https://example.com/`) &&
        (l.includes(caminho) || l.includes("example.com/...")));
    };
    /** What the page answers, or that it does not: a dialog of its JavaScript (xterm.js's own, before the fix) holds
     *  it, and the inspector with it. */
    const respondeA = (expressao) =>
      Promise.race([avalia(expressao).catch((e) => `nenhuma: ${e.message}`), dorme(5000).then(() => "a página não responde (um diálogo a segura)")]);
    /** The texts Android's accessibility reads on the screen now. */
    const textosNaTela = () => {
      try {
        adb("shell", "uiautomator", "dump", "/sdcard/keep-e2e-tela.xml");
        return adb("shell", "cat", "/sdcard/keep-e2e-tela.xml").match(/text="[^"]+"/g) ?? [];
      } catch {
        return [];
      }
    };
    /** Android's browser opened `descricao` (`caminho` in the system's log; with `inteiro`, that whole address in the
     *  browser's own bar), and the app, brought back, still has its own page: which browser. */
    async function esperaNavegador(descricao, caminho, inteiro) {
      const fim = Date.now() + 20000;
      let aberto;
      while (Date.now() < fim && !(aberto = abriuNoNavegador(caminho))) await dorme(300);
      if (!aberto) {
        const naTela = textosNaTela().slice(0, 4).join(" ");
        throw new Error(`20 s sem o navegador do Android abrir ${descricao}; na frente está ${daFrente() || "nada"}; a página: ${await respondeA(`document.querySelector(".aviso")?.innerText ?? "sem aviso"`)}; na tela: ${naTela}`);
      }
      if (inteiro) {
        let barra = [];
        for (const ate = Date.now() + 15000; Date.now() < ate && !barra.some((t) => t.includes(inteiro)); ) {
          await dorme(500);
          barra = textosNaTela();
        }
        if (!barra.some((t) => t.includes(inteiro))) {
          throw new Error(`o navegador não abriu o endereço inteiro de ${descricao} (${inteiro}); na tela: ${barra.slice(0, 4).join(" ")}`);
        }
      }
      adb("shell", "am", "start", "-W", "-n", `${PACOTE}/.MainActivity`);
      await esperaFrente("o Keep de volta", PACOTE);
      await dorme(1000);
      const pagina = await respondeA(`location.host + " " + !!document.querySelector(".xterm-rows")`);
      if (pagina !== "tauri.localhost true") throw new Error(`a página do app foi trocada por ${descricao}: ${pagina}`);
      return aberto.match(/cmp=([^/\s}]+)/)?.[1] ?? "?";
    }
    adb("logcat", "-c");
    await digita(String.raw`clear; printf '\033]8;;https://example.com/keep-e2e-link\033\\link-da-web\033]8;;\033\\\n'`);
    const linhaDoLink = `[...document.querySelectorAll(".xterm-rows > div")].find((d) => d.innerText.trim() === "link-da-web")`;
    await espera("o link na tela", `!!${linhaDoLink}`);
    const noLink = await avalia(`(() => { const r = document.createRange(); r.selectNodeContents(${linhaDoLink}); const b = r.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; })()`);
    // Not waited for to the end: a dialog the tap opens holds the page, and the tap's answer with it.
    await Promise.race([manda("Input.synthesizeTapGesture", { x: noLink.x, y: noLink.y, gestureSourceType: "touch" }), dorme(3000)]);
    const navegador = await esperaNavegador("o link tocado", "keep-e2e-link");
    adb("logcat", "-c");
    await avalia(`void (location.href = "https://example.com/keep-e2e-guarda")`);
    await esperaNavegador("o endereço da web que a página tentou abrir", "keep-e2e-guarda");
    passo(`o link tocado abre no navegador do Android (${navegador}), sem pergunta, e a página do app continua a do app; um endereço da web que a página tente abrir vai para lá também`);
    // An address written as plain text, long enough for the terminal to break it over rows, tapped on a row after its
    // first: the whole address opens, not the piece on that row.
    const emTexto = `https://example.com/keep-e2e-texto/${"x".repeat(70)}/fim`;
    adb("logcat", "-c");
    await digita(`clear; echo "veja ${emTexto}."`);
    const linhaDoTexto = `[...document.querySelectorAll(".xterm-rows > div")].find((d) => d.innerText.startsWith("veja https://example.com/keep-e2e-texto"))`;
    await espera("o endereço em texto na tela, em mais de uma linha", `!!${linhaDoTexto}?.nextElementSibling?.innerText.trim()`);
    const noTexto = await avalia(`(() => { const r = document.createRange(); r.selectNodeContents(${linhaDoTexto}.nextElementSibling); const b = r.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; })()`);
    await Promise.race([manda("Input.synthesizeTapGesture", { x: noTexto.x, y: noTexto.y, gestureSourceType: "touch" }), dorme(3000)]);
    await esperaNavegador("o endereço em texto tocado na segunda linha", "keep-e2e-texto", emTexto);
    passo("um endereço em texto, quebrado em mais de uma linha, tocado na segunda, abre inteiro no navegador");
    await digita("clear");

    console.log("==> o caminho tocado");
    // A path the shell printed, of a file that is there on the computer, tapped: the sheet of the conversation's files
    // opens on it, as the computer's keep says it is there (`keep caminhos`); one that is not there stays text.
    const tocado = join(dirname(MARCA), "caminho-e2e.txt");
    writeFileSync(tocado, "caminho\n");
    const semArquivo = join(dirname(MARCA), "nao-existe-e2e.txt");
    /** A tap in the middle of the row that begins with `comeco`. */
    const tocaNaLinha = async (comeco) => {
      const linha = `[...document.querySelectorAll(".xterm-rows > div")].find((d) => d.innerText.startsWith(${JSON.stringify(comeco)}))`;
      await espera(`a linha ${comeco} na tela`, `!!${linha}`);
      const p = await avalia(`(() => { const r = document.createRange(); r.selectNodeContents(${linha}); const b = r.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; })()`);
      await manda("Input.synthesizeTapGesture", { x: p.x, y: p.y, gestureSourceType: "touch" });
      return p;
    };
    // What the taps and the network did, for a failure to say (the page keeps it for the steps after this one).
    await avalia(`(() => {
      window.__caminhos = [];
      const nota = (o) => window.__caminhos.push({ ...o, em: Date.now() });
      document.addEventListener("touchstart", (e) => nota({ e: "start", alvo: e.target.className, n: e.touches.length, x: Math.round(e.touches[0]?.clientX), y: Math.round(e.touches[0]?.clientY) }), true);
      document.addEventListener("touchend", (e) => nota({ e: "end", n: e.changedTouches.length }), true);
      window.addEventListener("keep-abrir-caminho", (e) => nota({ e: "abrir", d: e.detail }));
      // A network change drops the connection on purpose, and the tabs come back over a new one.
      window.addEventListener("online", () => nota({ e: "online" }));
      navigator.connection?.addEventListener("change", () => nota({ e: "rede", tipo: navigator.connection.type }));
      return true;
    })()`);
    await avalia(anotaAvisos);
    await digita(`clear; echo ${semArquivo}; echo ${tocado}`);
    // The bar over the terminal (a connection being made again) would take the tap.
    await espera("a aba conectada, sem aviso por cima", `!document.querySelector(".aviso")?.innerText`, 60);
    await tocaNaLinha(semArquivo);
    await dorme(4000);
    if (await avalia(`!!document.querySelector(".folha")`)) {
      throw new Error(`o toque num caminho que não existe abriu uma folha: ${await avalia(`document.querySelector(".folha").innerText`)}`);
    }
    await espera("a aba conectada, sem aviso por cima", `!document.querySelector(".aviso")?.innerText`, 60);
    const ponto = await tocaNaLinha(tocado);
    try {
      await espera("a folha do caminho tocado, com o que se faz com ele",
        `document.querySelector("#folha-titulo")?.innerText === "caminho-e2e.txt" && document.querySelector(".folha .detalhe")?.innerText === ${JSON.stringify(tocado)} && ["Abrir no celular", "Compartilhar", "Pôr o caminho na aba", "Copiar o caminho"].every((t) => [...document.querySelectorAll(".folha button")].some((b) => b.textContent.trim() === t))`, 20);
    } catch (e) {
      // What the tap landed on, from it up to the page.
      const sob = await avalia(`(() => { const nomes = []; for (let n = document.elementFromPoint(${ponto.x}, ${ponto.y}); n; n = n.parentElement) nomes.push(n.tagName + "." + [...n.classList].join(".")); return nomes.join(" < "); })()`);
      throw new Error(`${e.message}; o toque em (${ponto.x}, ${ponto.y}) caiu em ${sob}; ${await avalia("JSON.stringify(window.__caminhos)")}; avisos: ${await avalia("JSON.stringify(window.__avisos)")}`);
    }
    await voltar();
    await espera("a folha fechada e a aba de pé", `!document.querySelector(".folha") && !!document.querySelector(".xterm-rows")`);
    // And the tab takes the keyboard again.
    await digita("echo depois-da-folha");
    try {
      await espera("o que se digita depois da folha, na aba", `document.querySelector(".xterm-rows").innerText.includes("\\ndepois-da-folha")`, 15);
    } catch (e) {
      const estado = await avalia(`JSON.stringify({ ativo: document.activeElement?.className, inertes: [...document.querySelectorAll("[inert]")].map((n) => n.className), areas: document.querySelectorAll(".xterm-helper-textarea").length, valor: document.querySelector(".xterm-helper-textarea")?.value, aviso: document.querySelector(".aviso")?.innerText ?? null, copia: !!document.querySelector(".modo-de-copia, .copia"), tela: document.querySelector(".xterm-rows").innerText.slice(0, 300) })`);
      throw new Error(`${e.message}; ${estado}`);
    }
    passo("um caminho que o shell escreveu, de um arquivo que existe no computador, tocado, abre a folha dele (abrir ou compartilhar no celular, o caminho na aba ou copiado); um que não existe fica texto; fechada a folha, a aba recebe o teclado de novo");
    await digita("clear");

    console.log("==> a pinça");
    const antesDaPinca = await confereGrade("antes");
    // When each size goes to the computer: while the fingers move, one every 150 ms at most.
    await avalia(`(() => {
      const ipc = window.ipc;
      window.__tamanhos = [];
      window.__devolveIpc = () => Object.defineProperty(window, "ipc", { value: ipc, configurable: true });
      Object.defineProperty(window, "ipc", { configurable: true, value: { postMessage(m) {
        if (JSON.parse(m).cmd === "tamanho") window.__tamanhos.push(performance.now());
        return ipc.postMessage(m);
      } } });
    })()`);
    await pinca(40, 70);
    await espera("a fonte nova guardada para esta aba, não para as outras", `localStorage.getItem("keep.fonte") !== "23" &&
      Object.values(JSON.parse(localStorage.getItem("keep.fontes-das-abas") ?? "{}")).includes(23)`);
    const idos = await avalia(`(window.__devolveIpc(), window.__tamanhos)`);
    const fonte = await avalia(`getComputedStyle(document.querySelector(".xterm-rows")).fontSize`);
    if (fonte !== "23px") throw new Error(`a fonte da aba é ${fonte}, não 23px`);
    const depoisDaPinca = await confereGrade("depois");
    if (depoisDaPinca.linhas >= antesDaPinca.linhas || depoisDaPinca.colunas >= antesDaPinca.colunas) {
      throw new Error("a pinça não reduziu a grade do PTY");
    }
    const entre = idos.slice(1, -1).map((t, i) => Math.round(t - idos[i]));
    if (idos.length === 0 || entre.some((ms) => ms < 120)) {
      throw new Error(`a pinça mandou ${idos.length} tamanhos ao computador, com estes intervalos (ms): ${entre}`);
    }
    passo(`dois dedos se afastando levaram a fonte de 13 a 23 px, com ${idos.length} tamanhos mandados ao computador, e ela fica guardada para esta aba, não para as outras`);

    console.log("==> o tema");
    const noturno = adb("shell", "cmd", "uimode", "night").trim();
    // The terminal's ground is the scrollable element's, which xterm paints with the theme's background.
    const cores = `JSON.stringify([getComputedStyle(document.body).backgroundColor, getComputedStyle(document.querySelector(".xterm-scrollable-element")).backgroundColor])`;
    try {
      adb("shell", "cmd", "uimode", "night", "yes");
      await espera("o tema escuro", `${cores} === JSON.stringify(["rgb(40, 44, 52)", "rgb(40, 44, 52)"])`);
      // Keep Escuro's palette, as on the computer: the person's messages (Claude Code's colour 8) on lime, with dark
      // letters, and the cursor a bar until a program asks for another. Until 0.3.266, xterm's grey and a block.
      await digita("printf '\\033[100m limao-e2e \\033[0m\\n'");
      const limao = `[...document.querySelectorAll(".xterm-rows span")].find((s) => s.textContent.includes("limao-e2e") &&
        getComputedStyle(s).backgroundColor === "rgb(163, 230, 53)")`;
      await espera("o fundo da cor 8 em verde-limão, como no computador", `!!${limao}`);
      const letra = await avalia(`getComputedStyle(${limao}).color`);
      const [r, g, b] = letra.match(/\d+/g).map(Number);
      if (r + g + b > 300) throw new Error(`a letra sobre o verde-limão não escureceu: ${letra}`);
      await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
      await espera("o cursor em traço, como no computador", `!!document.querySelector(".xterm-cursor-bar")`);
      passo(`com o Android no escuro, a página e o terminal ficam escuros, a cor 8 em verde-limão com a letra escura (${letra}) e o cursor em traço`);
      adb("shell", "cmd", "uimode", "night", "no");
      await espera("o tema claro", `${cores} === JSON.stringify(["rgb(255, 255, 255)", "rgb(255, 255, 255)"])`);
      passo("e no claro, claros, com a aba aberta o tempo todo");
    } finally {
      adb("shell", "cmd", "uimode", "night", noturno.includes("yes") ? "yes" : noturno.includes("auto") ? "auto" : "no");
    }

    console.log("==> a caixa de composição");
    const caixa = `document.querySelector(".compor textarea")`;
    // The text the test needs exact is put in as a paste would put it: Android's keyboard suggests and corrects in
    // the box, as it should for a prompt, and a path typed through it could come out changed.
    const escreveNaCaixa = (texto) =>
      avalia(`(() => {
        const t = ${caixa};
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(t, ${JSON.stringify(texto)});
        t.dispatchEvent(new Event("input", { bubbles: true }));
        t.setSelectionRange(t.value.length, t.value.length);
      })()`);
    await tocaNaTecla("Compor");
    await espera("a caixa de composição, com o foco nela", `!!${caixa} && document.activeElement === ${caixa}`);
    for (let i = 0; i < 50 && !adb("shell", "dumpsys", "input_method").includes("mInputShown=true"); i++) await dorme(300);
    adb("shell", "input", "text", "k3p");
    await espera("o que o teclado do Android escreveu na caixa", `/k3p/i.test(${caixa}.value)`);
    passo("Compor abre a caixa, e o teclado do Android escreve nela");
    // The keyboard's suggestions, on in the box: the same calls as over the terminal leave the box's text once. The
    // Android keyboard still settling the k3p it typed answers each change of the box later than the page makes it;
    // on a busy machine its answers land in the middle of the calls and move where they put the text. So the box is
    // left still for a moment first, and the calls are made again once from a box written anew: a fault of the app
    // fails both times.
    const caixaParada = async () => {
      let antes = await avalia(`${caixa}.value`);
      for (let parado = 0, i = 0; parado < 4 && i < 40; i++) {
        await dorme(250);
        const agora = await avalia(`${caixa}.value`);
        parado = agora === antes ? parado + 1 : 0;
        antes = agora;
      }
    };
    const sugestoesNaCaixa = async () => {
      await caixaParada();
      await escreveNaCaixa("oi ");
      await caixaParada();
      for (const parte of ["m", "mu", "mun"]) {
        await ime(() => manda("Input.imeSetComposition", { text: parte, selectionStart: parte.length, selectionEnd: parte.length }));
      }
      await ime(() => manda("Input.insertText", { text: "mundo " }));
      for (const c of "helo") await ime(() => manda("Input.insertText", { text: c }));
      await sugere(caixa, 4, "hello ");
      await espera("as palavras sugeridas na caixa, uma vez só", `${caixa}.value === "oi mundo hello "`, 10);
    };
    await sugestoesNaCaixa().catch(async () => {
      const primeira = await avalia(`${caixa}.value`);
      console.log(`    (a caixa ficou com ${JSON.stringify(primeira)}, com o teclado do Android ainda respondendo; de novo)`);
      await sugestoesNaCaixa().catch(async (e) => {
        throw new Error(`${e.message}; a caixa tem: ${JSON.stringify(await avalia(`${caixa}.value`))} (antes: ${JSON.stringify(primeira)})`);
      });
    });
    passo("na caixa, a palavra composta e a sugestão sobre a já escrita deixam o texto uma vez só: oi mundo hello");
    await escreveNaCaixa("rascunho-42");
    await voltar();
    await espera("a caixa fechada e o foco de volta no terminal", `!${caixa} && document.activeElement === document.querySelector(".xterm-helper-textarea")`);
    await tocaNaTecla("Compor");
    await espera("o rascunho de volta", `${caixa}?.value === "rascunho-42"`);
    passo("o voltar fecha a caixa e devolve o terminal; aberta de novo, ela tem o que estava escrito");
    await escreveNaCaixa("cp ");
    await toca("Anexar arquivos");
    await escolheNoSeletor(ANEXO_NOME);
    await espera("o caminho do arquivo enviado no texto", `/^cp \\/.+\\/anexos\\/\\d{8}-\\d{6}-.+ $/.test(${caixa}.value)`, 60);
    const comCaminho = await avalia(`${caixa}.value`);
    await escreveNaCaixa(`${comCaminho}${MARCA}.anexo`);
    await toca("Enviar");
    await espera("a caixa fechada", `!${caixa}`);
    await esperaIgual("o arquivo copiado pela aba", `${MARCA}.anexo`, ANEXO_LOCAL);
    passo(`o arquivo escolhido no seletor do Android foi para o computador (${comCaminho.trim().replace(/^cp .*\//, "…/")}), e o cp que a caixa mandou à aba o copiou inteiro`);

    // A photo taken now with the emulator's camera app, as a person takes one: the permission given, the shutter, Done.
    await tocaNaTecla("Compor");
    await escreveNaCaixa("ls -l ");
    await toca("Câmera");
    // The permission, and the camera app's own first questions (where to keep the photos' location), answered as a
    // person would, before its shutter.
    for (let i = 0; i < 6; i++) {
      const v = await esperaTela("a câmera, ou uma pergunta antes dela", (ns) =>
        ns.find((n) => /^(While using the app|Only this time|Allow|Durante o uso do app|Apenas esta vez|Permitir|No thanks|Não, obrigado|Next|Próximo|Skip|Pular)$/i.test(n.texto)) ??
        ns.find((n) => /^(Shutter|Obturador)$/i.test(n.texto) || /shutter/i.test(n.texto)), 60);
      tocaEm(v);
      if (/shutter|obturador/i.test(v.texto)) break;
    }
    tocaEm(await esperaTela("a foto tirada: Done", (ns) => ns.find((n) => /^(Done|OK|Concluído)$/i.test(n.texto)), 60));
    await espera("o caminho da foto enviada no texto", `/^ls -l \\/.+\\/anexos\\/\\d{8}-\\d{6}-foto-\\d{8}-\\d{6}\\.jpg $/.test(${caixa}?.value ?? "")`, 90);
    const daFoto = (await avalia(`${caixa}.value`)).trim().slice("ls -l ".length);
    if (!existsSync(daFoto) || readFileSync(daFoto).length < 1000) throw new Error(`a foto não chegou ao computador: ${daFoto}`);
    await voltar();
    passo(`a câmera do Android tira a foto ali mesmo, e ela vai para o computador (${daFoto.replace(/^.*\//, "…/")})`);

    // A file another app shares with Keep, as a person shares it: in Android's Files app, the file in Downloads held,
    // Share, Keep. It waits for a tab's box, and Anexar o recebido sends it.
    adb("shell", "am", "start", "-a", "android.intent.action.VIEW", "-t", "vnd.android.document/root",
      "-d", "content://com.android.providers.downloads.documents/root/downloads");
    const noArquivos = await esperaTela(`o ${ANEXO_NOME} nos Downloads do app Arquivos`, (ns) => ns.find((n) => n.texto === ANEXO_NOME), 60);
    adb("shell", "input", "swipe", String(noArquivos.x), String(noArquivos.y), String(noArquivos.x), String(noArquivos.y), "1000");
    tocaEm(await esperaTela("Compartilhar, com o arquivo escolhido", (ns) => ns.find((n) => /^(Share|Compartilhar)$/i.test(n.texto)), 30));
    // Android may skip the chooser and bring Keep up at once (the only app that takes it, or the one chosen before):
    // then there is nothing to tap. Keep's own page is named Keep too, and a tap in its middle lands on a tab's text.
    const noCompartilhar = await esperaTela("o Keep entre os apps do Compartilhar, ou já na frente",
      (ns) => ns.find((n) => n.texto === "Keep" && n.pacote !== PACOTE) ?? (ns.some((n) => n.pacote === PACOTE) && { naFrente: true }), 60);
    if (!noCompartilhar.naFrente) tocaEm(noCompartilhar);
    await esperaFrente("o Keep de volta, com o que foi compartilhado", PACOTE, 30);
    await tocaNaTecla("Compor");
    await escreveNaCaixa("cp ");
    await espera("o recebido à espera na caixa", `[...document.querySelectorAll(".compor button")].some((b) => b.innerText === "Anexar o recebido")`, 30);
    await toca("Anexar o recebido");
    await espera("o caminho do recebido no texto", `/^cp \\/.+\\/anexos\\/\\d{8}-\\d{6}-.+ $/.test(${caixa}?.value ?? "")`, 60);
    const doRecebido = (await avalia(`${caixa}.value`)).trim().slice("cp ".length);
    if (!readFileSync(doRecebido).equals(readFileSync(ANEXO_LOCAL))) throw new Error("o recebido chegou diferente ao computador");
    await espera("a caixa sem o recebido", `![...document.querySelectorAll(".compor button")].some((b) => b.innerText.startsWith("Anexar o"))`);
    await voltar();
    passo("um arquivo compartilhado com o Keep por outro app espera a caixa de uma aba, e Anexar o recebido o manda inteiro ao computador");
    // The tab's shell here is the Mac's sh (SHELL=/bin/sh; bash 3.2), which does not turn bracketed paste on: a text
    // of many lines would go line by line, each one run at once. The box says so, and sends it only on a second tap.
    await tocaNaTecla("Compor");
    await escreveNaCaixa(`echo um>${MARCA}.linhas\necho dois>>${MARCA}.linhas`);
    await toca("Enviar");
    await espera("o aviso de que cada linha roda na hora, com a caixa aberta", `!!document.querySelector(".compor .linhas") && !!${caixa}`);
    await dorme(1000);
    if (existsSync(`${MARCA}.linhas`)) throw new Error("o primeiro toque em Enviar já mandou as linhas");
    await toca("Enviar assim mesmo");
    await espera("a caixa fechada", `!${caixa}`);
    await esperaArquivo("as duas linhas rodadas pelo sh", `${MARCA}.linhas`, "um\ndois");
    passo("no sh, que não recebe colagem, Enviar avisa que um texto de várias linhas roda linha a linha, e só o segundo toque o manda");

    console.log("==> a pergunta da IA");
    // Typed with Android's keyboard (the inspector's text, right after the box, can come while the keyboard starts
    // over with the terminal, and go nowhere), once the box closed handed the terminal the focus back and the
    // keyboard is up for it.
    await espera("o foco de volta no terminal depois de Enviar", `!${caixa} && document.activeElement === document.querySelector(".xterm-helper-textarea")`);
    for (let i = 0; i < 50 && !adb("shell", "dumpsys", "input_method").includes("mInputShown=true"); i++) await dorme(300);
    await dorme(500);
    await rodaAPergunta();
    await espera("as opções da pergunta sobre a barra", `JSON.stringify([...document.querySelectorAll(".pergunta .opcao")].map((b) => b.textContent)) === '["Yes","No"]'`, 30);
    // A question drawn a moment ago takes no tap (the second of a double tap, meant for the one before): read first.
    await dorme(1000);
    await tocaNoElemento(`[...document.querySelectorAll(".pergunta .opcao")].find((b) => b.textContent === "No")`, "a opção No");
    await esperaArquivo("o que a pergunta recebeu", `${MARCA}.pergunta`, "escolheu:^[[B");
    await espera("as opções fora, com a pergunta respondida", `!document.querySelector(".pergunta")`);
    passo("a pergunta no pé da aba vira botões sobre a barra, e No leva o ponteiro uma opção abaixo e aperta Enter: ^[[B");

    console.log("==> as perguntas de verdade");
    // The Claude Code and the Codex of this Mac in the tab, each started by a script of tools/android-e2e.sh with a
    // clean environment, in a folder, a home and a configuration of the test's: the questions they draw become the
    // buttons, and the buttons answer them. Neither spends a token: the Claude is not trusted with the folder, and the
    // Codex's key is no key, for a local command. Their wording is read from their own screens: what is checked after
    // each answer is what the computer sees and what they keep, not a sentence of theirs.
    {
      const { CLAUDE_DE_VERDADE, CODEX_DE_VERDADE } = process.env;
      const doCelular = () => {
        const abas = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas
          .filter((a) => a.workspace === WORKSPACE && a.clientes > 0 && String(a.aba) !== idGeral);
        if (abas.length !== 1) throw new Error(`o celular não está numa aba só: ${JSON.stringify(abas.map((a) => a.aba))}`);
        return abas[0];
      };
      const aba = String(doCelular().aba);
      // A moment with the phone in no tab or two (attached again while the program opens or closes it), or a list
      // read half-written, is not yet: only the time running out fails.
      async function esperaIa(descricao, teste, segundos = 15) {
        const fim = Date.now() + segundos * 1000;
        let ia;
        let ultimo = null;
        while (Date.now() < fim) {
          try {
            ia = doCelular().ia;
            ultimo = null;
            if (teste(ia)) return;
          } catch (e) {
            ultimo = e;
          }
          await dorme(500);
        }
        throw new Error(`${segundos} s sem ${descricao}: ${ultimo ? ultimo.message : JSON.stringify(ia)}`);
      }
      const opcoes = `JSON.stringify([...document.querySelectorAll(".pergunta .opcao")].map((b) => b.textContent))`;
      const opcao = (comeco) =>
        `[...document.querySelectorAll(".pergunta .opcao")].find((b) => b.textContent.startsWith(${JSON.stringify(comeco)}))`;
      // On the phone's narrow tab a line of theirs wraps anywhere: compared without spaces, over the rows joined.
      const naTela = (texto) =>
        `[...document.querySelectorAll(".xterm-rows > div")].map((l) => l.textContent).join("").replace(/\\s+/g, "").includes(${JSON.stringify(texto.replace(/\s+/g, ""))})`;

      if (CLAUDE_DE_VERDADE) {
        execFileSync(KEEP, ["enviar", WORKSPACE, aba, "--texto", `sh ${CLAUDE_DE_VERDADE}`, "--tecla", "enter"]);
        await espera("a confiança na pasta do Claude Code em botões", `${opcoes} === '["No, exit","Yes, I trust this folder"]'`, 90);
        await esperaIa("o Claude Code esperando, para o computador", (ia) => ia?.programa === "claude" && ia.estado === "esperando");
        // A question drawn a moment ago takes no tap: read first.
        await dorme(1000);
        await tocaNoElemento(opcao("No, exit"), "a opção “No, exit”");
        await espera("as opções fora, com a pergunta respondida", `!document.querySelector(".pergunta")`);
        await esperaIa("o Claude Code fora da aba", (ia) => ia?.programa !== "claude", 30);
        const config = JSON.parse(readFileSync(join(dirname(CLAUDE_DE_VERDADE), "claude-real", ".claude.json"), "utf8"));
        if (Object.values(config.projects ?? {}).some((p) => p.hasTrustDialogAccepted)) throw new Error("o Claude Code confiou na pasta");
        passo("o Claude Code de verdade pergunta se confia na pasta, em botões; “No, exit”, tocado, o fecha sem confiar nela");
      } else {
        console.log("    (sem o Claude Code neste Mac: a pergunta dele de verdade não é conferida)");
      }

      if (CODEX_DE_VERDADE) {
        execFileSync(KEEP, ["enviar", WORKSPACE, aba, "--texto", `sh ${CODEX_DE_VERDADE}`, "--tecla", "enter"]);
        await esperaIa("o Codex na aba, para o computador", (ia) => ia?.programa === "codex", 60);
        await espera("o Codex aberto na aba", naTela("OpenAI Codex"), 90);
        await dorme(1000);
        // The command, and its Enter once the list of commands has it: an Enter with it would send the text to the
        // model as a message (which the key that is no key never gets to).
        execFileSync(KEEP, ["enviar", WORKSPACE, aba, "--texto", "/permissions"]);
        await dorme(2000);
        execFileSync(KEEP, ["enviar", WORKSPACE, aba, "--tecla", "enter"]);
        await espera("as permissões do Codex em botões", `${opcoes}.includes("Approve for me")`, 30);
        await esperaIa("o Codex esperando, para o computador", (ia) => ia?.programa === "codex" && ia.estado === "esperando");
        const antes = await avalia(opcoes);
        await dorme(1000);
        await tocaNoElemento(opcao("Approve for me"), "a opção “Approve for me”");
        // The list closed, and the choice on the screen: “Approve for me” only, the option the tap was for.
        await espera("a permissão escolhida no Codex",
          `!document.querySelector(".pergunta") && !${naTela("Update Model Permissions")} && ${naTela("Approve for me")} && !${naTela("Ask for approval")}`, 30);
        passo(`o Codex de verdade mostra as permissões (/permissions) em botões (${JSON.parse(antes).map((o) => o.split(/\s{2,}/)[0]).join(", ")}); “Approve for me”, tocado, leva o ponteiro uma opção abaixo e a escolhe`);
        for (let vez = 0; vez < 3 && doCelular().ia?.programa === "codex"; vez++) {
          for (let i = 0; i < 2; i++) {
            execFileSync(KEEP, ["enviar", WORKSPACE, aba, "--tecla", "ctrl-c"]);
            await dorme(500);
          }
          for (let i = 0; i < 20 && doCelular().ia?.programa === "codex"; i++) await dorme(500);
        }
        await esperaIa("o Codex fora da aba", (ia) => ia?.programa !== "codex", 5);
        // Its own daemon (its app server, a copy of it in the test's home for it) outlives it.
        try {
          execFileSync("pkill", ["-f", `${basename(dirname(CODEX_DE_VERDADE))}/codex-real/`]);
        } catch {}
      } else {
        console.log("    (sem o Codex neste Mac: a pergunta dele de verdade não é conferida)");
      }
    }

    console.log("==> trabalho nas abas");
    // What the sheet does is done there: each step is read back from the computer's own `keep ls --json`.
    const doHost = () => JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" }));
    async function esperaNoHost(descricao, teste, segundos = 20) {
      const fim = Date.now() + segundos * 1000;
      let lida;
      while (Date.now() < fim) {
        lida = doHost();
        const achado = teste(lida);
        if (achado) return achado;
        await dorme(300);
      }
      const resumo = lida?.abas?.map((a) => [a.workspace, a.aba, a.nome, a.painelDe, a.flutua?.modo ?? null]);
      throw new Error(`${segundos} s sem ${descricao} no computador: ${JSON.stringify(resumo)}`);
    }
    const naFolha = (texto) => tocaNoElemento(
      `[...document.querySelectorAll(".folha button")].find((b) => b.textContent.trim() === ${JSON.stringify(texto)} && !b.disabled)`,
      `“${texto}” na folha`);
    async function preenche(indice, texto) {
      await espera("o campo da folha", `document.querySelectorAll(".folha input").length > ${indice}`);
      await avalia(`(() => {
        const i = document.querySelectorAll(".folha input")[${indice}];
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, ${JSON.stringify(texto)});
        i.dispatchEvent(new Event("input", { bubbles: true }));
        return true;
      })()`);
    }
    const acoesDaAba = () => tocaNoElemento(`document.querySelector('button[aria-label="Ações desta aba"]')`, "as ações da aba na tela");
    const semFolha = `!document.querySelector(".folha")`;
    const naAba = `${semFolha} && !!document.querySelector(".xterm-rows") && !document.querySelector(".aviso")`;
    const secao = (nome) =>
      `[...document.querySelectorAll(".workspace")].find((s) => s.querySelector("h2 .nome")?.innerText === ${JSON.stringify(nome)})`;
    const acoesDoWorkspace = (nome) =>
      tocaNoElemento(`${secao(nome)}?.querySelector('button[aria-label^="Ações do workspace"]')`, `as ações do workspace ${nome}`);
    const comCelular = (workspace, aba) => (l) => l.abas.find((a) => a.workspace === workspace && a.aba === aba && a.clientes > 0);
    const primeira = doHost().abas.find((a) => a.workspace === WORKSPACE && a.clientes > 0 && String(a.aba) !== idGeral);
    if (!primeira) throw new Error("o computador não vê o celular na aba aberta");

    // Splitting and joining are off on the phone (PAINEIS_NO_APK, pedido de 13/12/2026): the sheet offers neither; the
    // pane is made on the computer, and the phone opens it from the list, where it shows under its tab.
    await acoesDaAba();
    const daFolha = await espera("as ações da aba na folha",
      `(() => { const t = [...document.querySelectorAll(".folha button")].map((b) => b.textContent.trim()); return t.includes("Renomear") && t; })()`);
    const sobra = daFolha.filter((t) => /^Dividir|^Juntar/.test(t));
    if (sobra.length) throw new Error(`a folha da aba ainda oferece ${JSON.stringify(sobra)}`);
    await voltar();
    execFileSync(KEEP, ["dividir", WORKSPACE, String(primeira.aba)]);
    const painel = await esperaNoHost("o painel novo",
      (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.painelDe === primeira.aba));
    await voltar();
    const linhaDoPainel = `document.querySelector(${JSON.stringify(`.workspace[data-workspace="${WORKSPACE}"] li[data-aba="${painel.aba}"] .linha`)})`;
    await espera("o painel novo na lista", `${semFolha} && !!${linhaDoPainel}`, 30);
    await tocaNoElemento(linhaDoPainel, "o painel novo na lista");
    await espera("o painel novo na tela", naAba, 30);
    await esperaNoHost("o celular no painel novo", comCelular(WORKSPACE, painel.aba));
    passo(`A folha da aba não oferece Dividir nem Juntar; o painel ${painel.aba}, feito no computador, abriu pela lista`);

    await acoesDaAba();
    await naFolha("Renomear");
    await preenche(0, "painel-e2e");
    await naFolha("Salvar");
    await esperaNoHost("o nome dado", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === primeira.aba && a.nome === "painel-e2e"));
    await espera("o nome no título", `${semFolha} && document.querySelector(".main .barra h1")?.innerText === "${painel.aba} painel-e2e"`);
    passo("Renomear, no painel, deu o nome à aba dele lá, e o título mostra");

    // Put away, the pane that had the keyboard hands it to the split, as on the computer (0.3.238), and "Ações desta
    // aba" is then the split's: the one put away is taken again from the strip of the tab's panes, drawn over the tab
    // while it has the keyboard, and its sheet puts it back in the split.
    const guardadoNaFaixa =
      `[...document.querySelectorAll(".faixa-de-paineis button")].find((b) => b.querySelector(".flutua")?.textContent.trim() === "guardado")`;
    for (const [acao, modo] of [["Flutuar sobre a aba", "mostrado"], ["Guardar numa cápsula", "guardado"], ["Voltar à divisão", null]]) {
      if (modo === null) {
        await espera("o teclado de volta à divisão", `${guardadoNaFaixa}?.getAttribute("aria-selected") === "false"`);
        await tocaNoElemento(guardadoNaFaixa, "o painel guardado na faixa");
        await espera("o painel guardado com o teclado", `${guardadoNaFaixa}?.getAttribute("aria-selected") === "true"`);
      }
      await acoesDaAba();
      await naFolha(acao);
      await esperaNoHost(`o painel ${modo ?? "de volta à divisão"}`, (l) => {
        const a = l.abas.find((x) => x.workspace === WORKSPACE && x.aba === painel.aba);
        return a && (a.flutua?.modo ?? null) === modo;
      });
      await espera("a folha fechada", semFolha);
    }
    passo("o painel flutua, se guarda numa cápsula (e o teclado volta à divisão) e, tomado na faixa, volta à divisão, pelo keepd de lá");

    const naPaleta = (texto) => tocaNoElemento(
      `[...document.querySelectorAll(".paleta .item-da-paleta")].find((b) => b.querySelector(".nome")?.innerText.replace(/^\\d+ /, "") === ${JSON.stringify(texto)})`,
      `“${texto}” na paleta`);
    async function digitaNaPaleta(texto) {
      await espera("o campo da paleta", `!!document.querySelector(".paleta input")`);
      await avalia(`(() => {
        const i = document.querySelector(".paleta input");
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, ${JSON.stringify(texto)});
        i.dispatchEvent(new Event("input", { bubbles: true }));
        return true;
      })()`);
    }
    const abrePaleta = () => tocaNoElemento(`document.querySelector('button[aria-label^="Paleta"]')`, "a lupa da paleta");
    const abreABuscaNoPainel = async () => {
      await abrePaleta();
      await digitaNaPaleta("buscar neste");
      await naPaleta("Buscar neste painel");
      await espera("a barra de busca sobre o painel", `!document.querySelector(".paleta") && !!document.querySelector(".busca-no-painel input")`);
    };

    // The tab with its two panes: on the phone, a row of them over the one with the keyboard. A tap on the other one
    // with the search bar open closes the bar, its history entry too: the bar opened again in the other pane stands
    // where the first one stood (an entry left behind would put it one further, and a back would go nowhere).
    const faixa = `[...document.querySelectorAll(".faixa-de-paineis [role=tab]")]`;
    await espera("a faixa com os dois painéis da aba", `${faixa}.length === 2 && ${faixa}[1].getAttribute("aria-selected") === "true"`);
    await abreABuscaNoPainel();
    const comABarra = await avalia("history.length");
    await tocaNoElemento(`${faixa}[0]`, "o primeiro painel na faixa");
    await espera("o primeiro painel com o teclado, sem a barra", `${faixa}[0].getAttribute("aria-selected") === "true" && ${naAba} && !document.querySelector(".busca-no-painel")`, 30);
    await esperaNoHost("o celular no primeiro painel", comCelular(WORKSPACE, primeira.aba));
    await abreABuscaNoPainel();
    const deNovo = await avalia("history.length");
    if (deNovo !== comABarra) throw new Error(`a barra fechada pela faixa deixou ${deNovo - comABarra} entrada(s) no histórico`);
    // The magnifier with the bar open: the bar closes, its entry too, and the palette opens in its place.
    await abrePaleta();
    await espera("a paleta aberta no lugar da barra", `!!document.querySelector(".paleta input") && !document.querySelector(".busca-no-painel")`);
    const comAPaleta = await avalia("history.length");
    if (comAPaleta !== comABarra) throw new Error(`a lupa com a barra aberta deixou ${comAPaleta - comABarra} entrada(s) no histórico`);
    await voltar();
    await espera("a paleta fechada pelo voltar, na mesma aba", `!document.querySelector(".paleta") && ${naAba}`);
    await tocaNoElemento(`${faixa}[1]`, "o segundo painel na faixa");
    await esperaNoHost("o celular de volta ao painel novo", comCelular(WORKSPACE, painel.aba), 30);
    passo("a faixa sobre o terminal mostra os painéis da aba, e o toque passa o teclado de um para o outro, fechando a barra de busca do que o tinha; a lupa também a fecha");

    // On the phone too, a floating pane is drawn over the tab where the daemon keeps it, a terminal of its own over the
    // pane of the split; a tap gives the keyboard to the one under the finger, and the one put away leaves it to the
    // pane under it. Until 0.3.237 the phone showed only the pane with the keyboard, the floating ones in the row.
    await acoesDaAba();
    await naFolha("Flutuar sobre a aba");
    const noCelular = `document.querySelector(".flutuante[data-painel='${painel.aba}']")`;
    const embaixo = `document.querySelector(".painel-caixa[data-painel='${primeira.aba}']")`;
    await espera("no celular, o flutuante por cima do painel da divisão, na fração da aba que o keepd guarda", `(() => {
      const f = ${noCelular}, b = ${embaixo}, v = document.querySelector(".paineis");
      if (!f || !b || !v || !f.querySelector(".xterm-rows") || !b.querySelector(".xterm-rows")) return false;
      const a = f.getBoundingClientRect(), t = v.getBoundingClientRect();
      return Math.abs((a.left - t.left) / t.width - 0.15) < 0.02 && Math.abs(a.width / t.width - 0.7) < 0.02;
    })()`, 30);
    await esperaNoHost("os dois painéis anexados no celular",
      (l) => comCelular(WORKSPACE, primeira.aba)(l) && comCelular(WORKSPACE, painel.aba)(l), 30);
    // The pane underneath, touched beside the floating one: the keyboard goes to it, and the floating one stays.
    const aoLado = await avalia(`(() => { const t = document.querySelector(".paineis").getBoundingClientRect(); return { x: t.left + t.width * 0.06, y: t.top + t.height * 0.5 }; })()`);
    await manda("Input.synthesizeTapGesture", { x: aoLado.x, y: aoLado.y, gestureSourceType: "touch" });
    await espera("o teclado no painel de baixo, o flutuante ainda por cima",
      `${faixa}[0].getAttribute("aria-selected") === "true" && !!${noCelular} && !${noCelular}.classList.contains("atual")`);
    await tocaNoElemento(`${noCelular}?.querySelector(".barra-do-flutuante .nome")`, "a barra do flutuante");
    await espera("o teclado no flutuante", `${noCelular}?.classList.contains("atual") && ${faixa}[1].getAttribute("aria-selected") === "true"`);
    await tocaNoElemento(`${noCelular}?.querySelector('button[aria-label="Guardar numa cápsula"]')`, "guardar o flutuante");
    await esperaNoHost("o painel guardado", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === painel.aba && a.flutua?.modo === "guardado"));
    await espera("guardado, o teclado no painel de baixo", `!${noCelular} && ${faixa}[0].getAttribute("aria-selected") === "true"`);
    // Taken from the row, the one put away is drawn over the tab while it has the keyboard; back to the split.
    await tocaNoElemento(`${faixa}[1]`, "o painel guardado na faixa");
    await espera("o guardado por cima enquanto tem o teclado", `${noCelular}?.classList.contains("atual")`);
    await tocaNoElemento(`${noCelular}?.querySelector('button[aria-label="Voltar à divisão"]')`, "voltar à divisão");
    await esperaNoHost("o painel de volta à divisão", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === painel.aba && !a.flutua));
    await espera("só o painel com o teclado na tela", `!${noCelular} && ${faixa}[1].getAttribute("aria-selected") === "true" && document.querySelectorAll(".painel-caixa").length === 1`, 30);
    passo("no celular, o flutuante fica por cima do painel da divisão, cada um com o seu terminal; o toque passa o teclado, e o guardado o devolve ao de baixo");

    // Wide, the split side by side, each pane its own terminal there at once; a floating one over it, and put away,
    // a capsule at its foot. The phone turned on its side (914 px across, the width the wide layout takes), as a
    // person turns it: an emulated width would put the taps outside the WebView. The keyboard down first, so that
    // Android does not cover the screen with its own field, as it does sideways.
    // The terminal of the pane with the keyboard, marked: the same one after the phone turns and after the pane
    // floats (one drawn again would come with a terminal of its own, attached again).
    const marca = async () => {
      const marcou = await avalia(`(() => {
        const x = document.querySelector(".aba:not(.sem-foco) .xterm");
        if (x) x.dataset.e2e = "o-mesmo";
        return !!x;
      })()`);
      if (!marcou) throw new Error("sem o terminal do painel com o teclado");
    };
    const oMesmo = async (depoisDe) => {
      if (!(await avalia(`!!document.querySelector(".aba:not(.sem-foco) .xterm[data-e2e='o-mesmo']")`))) {
        throw new Error(`${depoisDe} fez de novo o terminal do painel com o teclado`);
      }
    };
    await avalia(`document.activeElement?.blur(), true`);
    for (let i = 0; i < 20 && adb("shell", "dumpsys", "input_method").includes("mInputShown=true"); i++) await dorme(250);
    await marca();
    adb("shell", "settings", "put", "system", "accelerometer_rotation", "0");
    adb("shell", "settings", "put", "system", "user_rotation", "1");
    try {
      const caixas = `[...document.querySelectorAll(".painel-caixa")]`;
      await espera("os dois painéis lado a lado", `${caixas}.length === 2 &&
        ${caixas}.every((c) => c.querySelector(".xterm-rows")) &&
        ${caixas}[1].getBoundingClientRect().left >= ${caixas}[0].getBoundingClientRect().right - 1`, 30);
      await oMesmo("girar o celular");
      await esperaNoHost("os dois painéis anexados ao mesmo tempo",
        (l) => comCelular(WORKSPACE, primeira.aba)(l) && comCelular(WORKSPACE, painel.aba)(l), 30);
      await acoesDaAba();
      await naFolha("Flutuar sobre a aba");
      const sobre = `document.querySelector(".flutuante[data-painel='${painel.aba}']")`;
      await espera("o painel flutuante por cima da aba, na fração dela que o keepd guarda", `(() => {
        const f = ${sobre}; const v = document.querySelector(".vista-da-aba");
        if (!f || !v) return false;
        const a = f.getBoundingClientRect(), t = v.getBoundingClientRect();
        return Math.abs((a.left - t.left) / t.width - 0.15) < 0.02 && Math.abs(a.width / t.width - 0.7) < 0.02;
      })()`, 30);
      await oMesmo("flutuar");
      // Two drags of its bar, the second before the list says where the first let it go: it goes on from there, and
      // the computer keeps where the second left it.
      const doPainel = (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === painel.aba);
      const deInicio = doPainel(doHost()).flutua;
      const largura = await avalia(`document.querySelector(".paineis").getBoundingClientRect().width`);
      const pegada = await avalia(meio(`${sobre}?.querySelector(".barra-do-flutuante .nome")`));
      const arrasta = async (x, y, dx) => {
        await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y, id: 0 }] });
        for (const f of [0.25, 0.5, 0.75, 1]) {
          await manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: x + dx * f, y, id: 0 }] });
        }
        await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      };
      await arrasta(pegada.x, pegada.y, 40);
      await arrasta(pegada.x + 40, pegada.y, 40);
      const esperado = deInicio.x + (80 / largura) * 10_000;
      await esperaNoHost("o flutuante 80 px adiante, pelos dois arrastos", (l) => {
        const f = doPainel(l)?.flutua;
        return f && Math.abs(f.x - esperado) < 120 && Math.abs(f.y - deInicio.y) <= 2;
      }, 30);
      await tocaNoElemento(`${sobre}?.querySelector('button[aria-label="Guardar numa cápsula"]')`, "guardar o flutuante");
      await esperaNoHost("o painel guardado", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === painel.aba && a.flutua?.modo === "guardado"));
      await espera("a cápsula ao pé da aba", `!${sobre} && !!document.querySelector(".capsulas .capsula")`);
      await tocaNoElemento(`document.querySelector(".capsulas .capsula")`, "a cápsula");
      await esperaNoHost("o painel mostrado de novo", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === painel.aba && a.flutua?.modo === "mostrado"));
      await tocaNoElemento(`${sobre}?.querySelector('button[aria-label="Voltar à divisão"]')`, "voltar à divisão");
      await esperaNoHost("o painel de volta à divisão", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === painel.aba && !a.flutua));
      await espera("os dois painéis lado a lado de novo", `!${sobre} && ${caixas}.length === 2`);
      await marca();
    } finally {
      adb("shell", "settings", "put", "system", "user_rotation", "0");
    }
    await espera("a faixa de volta, no celular", `${faixa}.length === 2`, 30);
    await oMesmo("voltar o celular de pé");
    passo("na largura, os painéis lado a lado com um terminal cada; o flutuante por cima, arrastado duas vezes seguidas, a cápsula ao pé, e de volta, sem refazer o terminal do painel com o teclado");

    const outro = `${WORKSPACE}-b`;
    await acoesDaAba();
    await naFolha("Mover para outro workspace…");
    await preenche(0, outro);
    await naFolha("Mover para o novo");
    const movido = await esperaNoHost("o painel no workspace novo", (l) => l.abas.find((a) => a.workspace === outro));
    await espera("a tela seguindo o painel", `${naAba} && document.querySelector(".main .barra p")?.innerText.startsWith(${JSON.stringify(outro + " · ")})`, 30);
    await esperaNoHost("o celular anexado lá", comCelular(outro, movido.aba));
    passo(`Mover levou o painel a ${outro} (a aba ${movido.aba} de lá), e a tela foi junto`);

    await voltar();
    await espera("a lista", `!document.querySelector(".xterm-rows") && !!${secao(outro)}`);
    await acoesDoWorkspace(outro);
    await naFolha("Renomear");
    await preenche(0, "Projeto E2E");
    await naFolha("Salvar");
    await esperaNoHost("o nome do workspace", (l) => l.workspaces?.find((w) => w.workspace === outro && w.nome === "Projeto E2E"));
    await espera("o nome dado na lista", `${semFolha} && !!${secao("Projeto E2E")}`);
    passo("Renomear o workspace pôs o nome no app de lá, e a lista mostra");

    await acoesDoWorkspace("Projeto E2E");
    await naFolha("Fechar o workspace…");
    await naFolha("Fechar o workspace");
    await esperaNoHost("o workspace fechado", (l) => !l.abas.some((a) => a.workspace === outro));
    await espera("o lembrete com Reabrir", `document.querySelector(".lembrete")?.innerText.includes("Workspace fechado.") && !${secao("Projeto E2E")}`);
    await tocaNoElemento(`document.querySelector(".lembrete button")`, "Reabrir");
    await esperaNoHost("o workspace de volta, com a aba de mesmo número", comCelular(outro, movido.aba), 30);
    await espera("a aba reaberta na tela", naAba, 30);
    passo("Fechar o workspace o tira de lá, e Reabrir o traz de volta, com a aba na tela");

    await acoesDaAba();
    await naFolha("Fechar…");
    await naFolha("Fechar a aba");
    await esperaNoHost("a aba fechada", (l) => !l.abas.some((a) => a.workspace === outro));
    await espera("a lista sem o workspace dela", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace") && !${secao("Projeto E2E")}`);
    passo("Fechar a aba na tela a tira de lá e volta à lista");

    const terceiro = `${WORKSPACE}-c`;
    const pasta = realpathSync(dirname(MARCA));
    await toca("Novo workspace");
    await preenche(0, terceiro);
    await preenche(1, pasta);
    await naFolha("Criar");
    const criada = await esperaNoHost("o workspace novo", (l) => l.abas.find((a) => a.workspace === terceiro));
    await espera("a aba do workspace novo na tela", naAba, 30);
    await esperaNoHost("a aba nova na pasta dada", (l) => l.abas.find((a) => a.workspace === terceiro && a.aba === criada.aba && a.pasta === pasta));
    await voltar();
    await espera("a lista com o workspace novo", `!document.querySelector(".xterm-rows") && !!${secao(terceiro)}`);
    await acoesDoWorkspace(terceiro);
    await naFolha("Nova aba");
    await esperaNoHost("a segunda aba, na pasta da primeira",
      (l) => l.abas.filter((a) => a.workspace === terceiro && a.pasta === pasta).length === 2);
    await espera("a aba nova na tela", naAba, 30);
    await voltar();
    await espera("a lista de novo", `!document.querySelector(".xterm-rows") && !!${secao(terceiro)}`);
    passo(`Novo workspace fez ${terceiro} lá, na pasta dada, e Nova aba, a segunda, na pasta da primeira`);

    // The order of the workspaces is the Mac's sidebar's, the one its memory's queue opens by: the app's windows.json,
    // here the test's (KEEP_STATE_DIR), as the Mac app writes it. Written backwards, the list follows it; the phone
    // moves them there, never in a copy of its own, and what the computer changes comes back to the list.
    const janelas = join(process.env.KEEP_STATE_DIR, "windows.json");
    const ordemNaLista = `JSON.stringify([...document.querySelectorAll(".workspace")].map((s) => s.dataset.workspace))`;
    const naOrdem = (ordem) => `${semFolha} && ${ordemNaLista} === ${JSON.stringify(JSON.stringify(ordem))}`;
    const daBarra = () => JSON.parse(readFileSync(janelas, "utf8"))["0"]?.workspaces ?? [];
    const doLs = () => JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).workspaces.map((w) => w.workspace);
    async function esperaNaBarra(descricao, ordem, segundos = 20) {
      const fim = Date.now() + segundos * 1000;
      const quer = JSON.stringify(ordem);
      while (Date.now() < fim) {
        if (JSON.stringify(daBarra()) === quer && JSON.stringify(doLs()) === quer) return;
        await dorme(300);
      }
      throw new Error(`${segundos} s sem ${descricao} no computador: a barra ${JSON.stringify(daBarra())}, o keep ls ${JSON.stringify(doLs())}`);
    }
    /** A finger on the element, carried in small steps to the height `ate` gives (the page's, asked once the element
     *  is in view), and let go: touches as Android's input gives them to the page. */
    async function arrasta(elemento, descricao, ate) {
      const p = await espera(descricao, meio(elemento));
      if (!p.acerta) throw new Error(`o dedo em ${descricao} cairia em “${p.sob}”, que está por cima`);
      const y = await avalia(ate);
      const toque = (type, em) => manda("Input.dispatchTouchEvent", { type, touchPoints: em ? [{ x: p.x, y: em, id: 0 }] : [] });
      await toque("touchStart", p.y);
      for (let i = 1; i <= 12; i++) {
        await toque("touchMove", p.y + ((y - p.y) * i) / 12);
        await dorme(40);
      }
      await dorme(200);
      await toque("touchEnd");
    }
    const doWorkspace = (nome) => `document.querySelector(${JSON.stringify(`.workspace[data-workspace="${nome}"]`)})`;
    // One carried past another takes three: the steps before leave two (the test's and the third), and what is missing
    // is opened from the computer and closed at the end.
    const deMais = [];
    for (let i = 1; i <= 3 && doLs().length < 3; i++) {
      const nome = `${WORKSPACE}-ordem${i}`;
      execFileSync(KEEP, ["aba", "nova", nome, "--pasta", dirname(MARCA)]);
      const { aba } = await esperaNoHost(`o workspace ${nome}`, (l) => l.abas.find((a) => a.workspace === nome));
      deMais.push([nome, aba]);
    }
    const invertida = doLs().reverse();
    if (invertida.length < 3) throw new Error(`poucos workspaces para mover: ${JSON.stringify(invertida)}`);
    mkdirSync(dirname(janelas), { recursive: true });
    writeFileSync(janelas, JSON.stringify({ 0: { x: 40, y: 160, width: 1100, height: 700, workspaces: invertida, showing: invertida } }));
    await espera("a lista na ordem da barra do Mac", naOrdem(invertida), 20);
    passo("A lista vem na ordem da barra do Mac, a que a fila da memória segue");

    const [antepenultimo, vizinho, ultimo] = invertida.slice(-3);
    const arrastada = [...invertida.slice(0, -2), ultimo, vizinho];
    await arrasta(`${doWorkspace(ultimo)}?.querySelector(".alca")`, `a alça de ${ultimo}`,
      `${doWorkspace(vizinho)}.getBoundingClientRect().top + 6`);
    await esperaNaBarra("o workspace arrastado acima do vizinho", arrastada);
    await espera("a lista com ele acima", naOrdem(arrastada), 20);
    passo("Arrastar o workspace pela alça o põe acima do vizinho na barra do Mac e no keep ls de lá, e a lista mostra");

    const subida = [...invertida.slice(0, -3), ultimo, antepenultimo, vizinho];
    await tocaNoElemento(`${doWorkspace(ultimo)}?.querySelector('button[aria-label^="Ações do workspace"]')`, `as ações de ${ultimo}`);
    await naFolha("Subir na lista");
    await esperaNaBarra("o workspace mais uma posição acima", subida);
    await espera("a lista com ele mais acima", naOrdem(subida), 20);
    passo("Subir na lista, na folha, o sobe mais um na barra do Mac");

    // The Mac moves it (its sidebar writes the same file; `keep workspace mover` is how the phone writes it): the list
    // follows at its next look.
    execFileSync(KEEP, ["workspace", "mover", ultimo]);
    await espera("a ordem mudada no computador na lista", naOrdem(invertida), 20);
    passo("A ordem mudada no computador chega à lista");
    for (const [nome, aba] of deMais) {
      execFileSync(KEEP, ["aba", "fechar", nome, String(aba)]);
      await espera(`a lista sem ${nome}`, `${semFolha} && !${doWorkspace(nome)}`, 20);
    }

    console.log("==> arrastar abas e painéis");
    // A tab or pane carried by the handle of its row: beside another tab of its workspace, on the side of the row the
    // finger is on; out of its split onto a tab of its own; and to another workspace. Each is read back from the
    // computer's `keep ls --json`, and what letting go would do is said under the row before it is let go. The
    // workspace it goes to is put right after the one it leaves, for the finger's way to stay on the screen.
    const carregada = doHost().abas.find((a) => a.workspace === terceiro && a.aba !== criada.aba);
    if (!carregada) throw new Error(`o workspace ${terceiro} não tem a segunda aba`);
    const destino = `${WORKSPACE}-d`;
    execFileSync(KEEP, ["aba", "nova", destino, "--pasta", pasta, "--nome", "destino-e2e"]);
    const semODestino = doLs().filter((w) => w !== destino);
    const depoisDoTerceiro = semODestino[semODestino.indexOf(terceiro) + 1];
    execFileSync(KEEP, ["workspace", "mover", destino, ...(depoisDoTerceiro ? ["--antes", depoisDoTerceiro] : [])]);
    await espera("o workspace de destino logo depois do terceiro na lista", `${semFolha} && (() => {
      const o = [...document.querySelectorAll(".workspace")].map((s) => s.dataset.workspace);
      return o.indexOf(${JSON.stringify(destino)}) === o.indexOf(${JSON.stringify(terceiro)}) + 1;
    })()`, 20);
    const linhaDa = (workspace, aba) => `${doWorkspace(workspace)}?.querySelector('li[data-aba="${aba}"]')`;
    const alcaDa = (workspace, aba) => `${linhaDa(workspace, aba)}?.querySelector(".alca")`;
    const pontoEm = (elemento, fracao) =>
      `(() => { const r = ${elemento}?.getBoundingClientRect(); return r ? { x: r.left + r.width * ${fracao}, y: r.top + r.height / 2 } : null; })()`;
    /** A finger on the handle `alca`, carried in small steps to the point `ate` gives, and let go there once the row
     *  carried says `dica`: touches as Android's input gives them to the page. */
    async function leva(alca, descricao, ate, dica) {
      const p = await espera(descricao, meio(alca));
      if (!p.acerta) throw new Error(`o dedo em ${descricao} cairia em “${p.sob}”, que está por cima`);
      const q = await espera(`onde soltar ${descricao}`, ate);
      const toque = (type, x, y) => manda("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y, id: 0 }] });
      await toque("touchStart", p.x, p.y);
      for (let i = 1; i <= 12; i++) {
        await toque("touchMove", p.x + ((q.x - p.x) * i) / 12, p.y + ((q.y - p.y) * i) / 12);
        await dorme(40);
      }
      try {
        await espera(`“${dica}” sob ${descricao}`, `document.querySelector(".dica-do-arrasto:not([hidden])")?.textContent === ${JSON.stringify(dica)}`, 10);
      } finally {
        await toque("touchEnd");
      }
    }

    // Over another tab of its own workspace, a tab never joins it (pedido de 13/12/2026): let go on the half of the
    // first's row away from it, it goes to the other side of it in the list, and the computer has no pane of it.
    const abasNaLista = `[...${doWorkspace(terceiro)}.querySelectorAll("li[data-aba]")].map((l) => Number(l.dataset.aba))`;
    const nomeDaPrimeira = await espera("o nome da primeira aba na lista", `${linhaDa(terceiro, criada.aba)}?.querySelector(".nome")?.innerText`);
    const deInicio = await avalia(abasNaLista);
    const vinhaDepois = deInicio.indexOf(carregada.aba) > deInicio.indexOf(criada.aba);
    const naMetade = `(() => { const r = ${linhaDa(terceiro, criada.aba)}?.getBoundingClientRect();
      return r ? { x: r.left + r.width * 0.75, y: r.top + r.height * ${vinhaDepois ? 0.3 : 0.7} } : null; })()`;
    await leva(alcaDa(terceiro, carregada.aba), "a alça da segunda aba", naMetade, `Pôr ${vinhaDepois ? "antes" : "depois"} de ${nomeDaPrimeira}`);
    await espera("a segunda aba do outro lado da primeira na lista", `${semFolha} && (() => { const o = ${abasNaLista};
      return o.indexOf(${carregada.aba}) >= 0 && (o.indexOf(${carregada.aba}) < o.indexOf(${criada.aba})) === ${vinhaDepois}; })()`, 20);
    if (doHost().abas.some((a) => a.workspace === terceiro && a.painelDe != null)) throw new Error("o arrasto juntou abas no computador");
    passo("Arrastada pela alça sobre outra aba do workspace, a aba só mudou de lugar na lista; nada se juntou no computador");

    // A pane made on the computer: its own workspace's header, without a general tab, is out of the rows, and it
    // leaves its split there.
    execFileSync(KEEP, ["aba", "mover", terceiro, String(carregada.aba), "--junto", String(criada.aba)]);
    await esperaNoHost("a segunda aba painel da primeira", (l) => l.abas.find((a) => a.workspace === terceiro && a.aba === carregada.aba && a.painelDe === criada.aba));
    await espera("a segunda aba sob a primeira na lista", `${semFolha} && ${linhaDa(terceiro, carregada.aba)}?.classList.contains("painel") === true`, 20);
    const cabecalho = `${doWorkspace(terceiro)}?.querySelector(".cabecalho-workspace:not([data-geral])")`;
    await leva(alcaDa(terceiro, carregada.aba), "a alça do painel", pontoEm(cabecalho, 0.5), "Soltar numa aba só dele");
    await esperaNoHost("o painel solto numa aba só dele", (l) => l.abas.find((a) => a.workspace === terceiro && a.aba === carregada.aba && !a.painelDe));
    await espera("a aba solta fora da primeira na lista", `${semFolha} && ${linhaDa(terceiro, carregada.aba)}?.classList.contains("painel") === false`, 20);
    passo("O painel arrastado para fora das linhas das abas saiu da divisão para uma aba só dele lá");

    await leva(alcaDa(terceiro, carregada.aba), "a alça da aba solta", pontoEm(`${doWorkspace(destino)}?.querySelector(".cabecalho-workspace")`, 0.4), `Mover para ${destino}`);
    const levada = await esperaNoHost("a aba no workspace de destino", (l) =>
      !l.abas.some((a) => a.workspace === terceiro && a.aba === carregada.aba) &&
      l.abas.find((a) => a.workspace === destino && a.nome !== "destino-e2e"));
    await espera("a aba na seção do destino", `${semFolha} && !!${linhaDa(destino, levada.aba)} && !${linhaDa(terceiro, carregada.aba)}`, 20);
    passo(`Arrastada para outro workspace, a aba foi para ${destino} lá (a aba ${levada.aba} de lá), e a lista a mostra nele`);
    for (const a of doHost().abas.filter((a) => a.workspace === destino)) execFileSync(KEEP, ["aba", "fechar", destino, String(a.aba)]);
    await esperaNoHost("o workspace de destino fechado", (l) => !l.abas.some((a) => a.workspace === destino));
    await espera("a lista sem o workspace de destino", `${semFolha} && !${doWorkspace(destino)}`, 20);

    console.log("==> responder pela lista");
    // A question in a tab the phone is not on (the Claude's, as the test's script draws it), and the tab says it
    // waits: its "Responder" in the list opens the question's sheet, with the tab's screen and the options, and No,
    // chosen there, goes to the tab as the arrow and the Enter, by the computer's `keep enviar`, without the phone
    // ever attaching to the tab (which would make it the phone's size).
    const daLista = criada.aba;
    execFileSync(KEEP, ["enviar", terceiro, String(daLista), "--texto", `${bashComoClaude()} ${scriptDaPergunta("lista")}`, "--tecla", "enter"]);
    await esperaArquivo("o script da pergunta na aba da lista", `${MARCA}.lista.iniciou`, "", 30);
    execFileSync(KEEP, ["estado", "escolha", "--nivel", "bloqueado", "--workspace", terceiro, "--aba", String(daLista)]);
    const responderNaLista = `${secao(terceiro)}?.querySelector('button.responder')`;
    await espera("o Responder na linha da aba que espera", `!!${responderNaLista}`, 30);
    await tocaNoElemento(responderNaLista, "o Responder da aba na lista");
    await espera("as opções da pergunta na folha", `JSON.stringify([...document.querySelectorAll(".resposta .opcao")].map((b) => b.textContent)) === '["Yes","No"]'`, 30);
    await espera("a tela da aba na folha", `[...document.querySelectorAll(".resposta .paleta-previa .xterm-rows > div")].some((l) => l.innerText.includes("Do you want to proceed?"))`, 30);
    if (doHost().abas.find((a) => a.workspace === terceiro && a.aba === daLista)?.clientes) throw new Error("a folha da resposta entrou na aba");
    // A question drawn a moment ago takes no tap (the second of a double tap, meant for the one before): read first.
    await dorme(1000);
    await naFolha("No");
    await esperaArquivo("o que a pergunta da lista recebeu", `${MARCA}.lista`, "escolheu:^[[B", 30);
    await espera("a folha fechada, com a pergunta respondida", semFolha, 30);
    passo("o Responder da lista abre a folha da pergunta, com a tela da aba e as opções, sem entrar nela; No leva o ponteiro uma opção abaixo e aperta Enter, pelo keep enviar de lá: ^[[B");

    console.log("==> paleta e busca");
    const segunda = doHost().abas.find((a) => a.workspace === WORKSPACE && a.aba !== primeira.aba && String(a.aba) !== idGeral);
    execFileSync(KEEP, ["aba", "renomear", WORKSPACE, String(segunda.aba), "paleta-e2e"]);
    await espera("o nome novo na lista", `[...document.querySelectorAll(".linha .nome")].some((n) => n.innerText === "${segunda.aba} paleta-e2e")`);
    // A line in green in the second tab, by its shell's printf: the palette's picture of the tab shows it in its colour.
    execFileSync(KEEP, ["enviar", WORKSPACE, String(segunda.aba), "--texto", "printf '\\033[32mprevia-%s-e2e\\033[0m\\n' $((5+5))", "--tecla", "enter"]);
    // A folder zoxide knows there and no tab works in: a workspace of its own, named after it, as the computer's apps
    // open one (`keep pastas`).
    const pastaDoZoxide = process.env.PASTA_ZOXIDE;
    if (pastaDoZoxide) {
      const nome = basename(pastaDoZoxide);
      await abrePaleta();
      await digitaNaPaleta(nome);
      await naPaleta(`Novo workspace em ${nome}`);
      const nova = await esperaNoHost("a aba nova na pasta do zoxide",
        (l) => l.abas.find((a) => a.workspace === nome && a.clientes > 0 && a.pasta?.endsWith(`/${nome}`)), 30);
      await espera("a aba nova na tela", `!document.querySelector(".paleta") && ${naAba}`, 30);
      passo(`a pasta que o zoxide de lá conhece, escolhida na paleta, abriu o workspace ${nome} nela (aba ${nova.aba})`);
    } else {
      console.log("    (sem o zoxide neste Mac: as pastas do zoxide de lá não são conferidas)");
    }
    for (const [nome, aba] of [["paleta-e2e", segunda.aba], ["painel-e2e", primeira.aba]]) {
      await abrePaleta();
      await digitaNaPaleta(nome);
      if (nome === "paleta-e2e") {
        const linha = `[...document.querySelectorAll(".paleta-previa .xterm-rows > div")].find((l) => l.innerText.includes("previa-10-e2e"))`;
        await espera("a tela da aba na prévia da paleta, com a linha verde", `!!${linha}?.querySelector(".xterm-fg-2")`, 30);
        const naVista = await avalia(`(() => {
          const q = document.querySelector(".paleta-previa").getBoundingClientRect();
          const l = ${linha}.getBoundingClientRect();
          return l.top >= q.top - 1 && l.bottom <= q.bottom + 1;
        })()`);
        if (!naVista) throw new Error("a linha escrita por último ficou fora da prévia");
        passo("a paleta mostra a tela da aba que vai abrir, com as cores, e a última linha escrita à vista");
      }
      await naPaleta(nome);
      await esperaNoHost(`o celular em ${nome}`, comCelular(WORKSPACE, aba), 30);
      await espera(`${nome} na tela`, `!document.querySelector(".paleta") && ${naAba}`, 30);
    }
    passo("a paleta acha a aba pelo nome, sem acento nem caixa, e a abre");

    await abrePaleta();
    await digitaNaPaleta("voltar ao lugar");
    await naPaleta("Voltar ao lugar anterior");
    await esperaNoHost("o celular de volta à aba anterior", comCelular(WORKSPACE, segunda.aba), 30);
    await abrePaleta();
    await digitaNaPaleta("avancar");
    await naPaleta("Avançar ao lugar seguinte");
    await esperaNoHost("o celular adiante de novo", comCelular(WORKSPACE, primeira.aba), 30);
    passo("Voltar e Avançar, na paleta, vão pelos lugares em que o teclado esteve");
    // The workspace the zoxide folder opened, closed: the rest of the test counts the ones it made.
    if (pastaDoZoxide) execFileSync(KEEP, ["kill", basename(pastaDoZoxide)]);

    await espera("a aba na tela", naAba, 30);
    // On a clean screen: what the real Codex left there runs into the line, which is then not certainly the one found.
    await digita("printf '\\033[H\\033[2J'");
    await digita("echo achado-$((40+2))-e2e");
    await espera("a linha na tela", `document.querySelector(".xterm-rows").innerText.includes("achado-42-e2e")`);
    await abrePaleta();
    await digitaNaPaleta("buscar em todas");
    await naPaleta("Buscar em todas as abas");
    await espera("a paleta no modo de busca, com o campo vazio (o que achou o comando não é buscado)",
      `document.querySelector(".paleta input")?.placeholder === "Buscar em todas as abas" && document.querySelector(".paleta input").value === ""`);
    await digitaNaPaleta("achado-42");
    await espera("a linha achada, com o trecho marcado",
      `[...document.querySelectorAll(".paleta .linha-achada mark")].some((m) => m.innerText === "achado-42")`, 30);
    // The mark goes in 1.8 s: noted as it comes.
    await avalia(`(window.__marcada = false, window.__vigiaDaMarca = new MutationObserver(() => { window.__marcada ||= !!document.querySelector(".xterm-decoration"); }), window.__vigiaDaMarca.observe(document.body, { childList: true, subtree: true }), true)`);
    await tocaNoElemento(`[...document.querySelectorAll(".paleta .item-da-paleta")].find((b) => b.querySelector("mark"))`, "a linha achada");
    await espera("a linha marcada na aba dela", `!document.querySelector(".paleta") && window.__marcada`, 15);
    await avalia("(window.__vigiaDaMarca.disconnect(), true)");
    await esperaNoHost("o celular na aba da linha", comCelular(WORKSPACE, primeira.aba));
    passo("Buscar em todas as abas acha a linha no keepd de lá, e o toque abre a aba com a linha marcada");

    await abrePaleta();
    await digitaNaPaleta("buscar neste");
    await naPaleta("Buscar neste painel");
    await espera("a barra de busca sobre o painel", `!document.querySelector(".paleta") && !!document.querySelector(".busca-no-painel input")`);
    // Its field has the keyboard, and keeps it once the palette gave the focus back (a frame later).
    await dorme(300);
    if (!(await avalia(`document.activeElement === document.querySelector(".busca-no-painel input")`))) {
      throw new Error(`o campo da busca no painel sem o teclado: ${await avalia("document.activeElement?.outerHTML.slice(0, 120)")}`);
    }
    const buscaNoPainel = (texto) => avalia(`(() => {
      const i = document.querySelector(".busca-no-painel input");
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, ${JSON.stringify(texto)});
      i.dispatchEvent(new Event("input", { bubbles: true }));
      return true;
    })()`);
    await buscaNoPainel("achado-42");
    await espera("o trecho marcado no painel", `!!document.querySelector(".xterm-decoration") && document.querySelector(".busca-no-painel [role=status]")?.innerText === ""`);
    await buscaNoPainel("nada-disto-zq");
    await espera("nada achado", `document.querySelector(".busca-no-painel [role=status]")?.innerText === "nada"`);
    await voltar();
    await espera("a barra fechada, a aba de volta", `!document.querySelector(".busca-no-painel") && ${naAba}`);
    passo("Buscar neste painel abre o campo com o teclado, marca o trecho no histórico do painel, diz quando não acha, e o voltar a fecha");

    console.log("==> modo de cópia e arquivos da conversa");
    await digita("echo copia-$((30+3))-e2e");
    await espera("a linha para copiar", `document.querySelector(".xterm-rows").innerText.includes("copia-33-e2e")`);
    await abrePaleta();
    await digitaNaPaleta("modo de copia");
    await naPaleta("Modo de cópia");
    await espera("as teclas do modo de cópia no lugar da barra",
      `!!document.querySelector(".teclas-da-copia") && !!document.querySelector(".copy-mode-cursor")`);
    // The mode's bar rolled to the key first, and the tap only once it stopped: a tap on a bar still rolling stops the
    // roll, and is no click.
    const teclaDaCopia = async (nome) => {
      const alvo = `document.querySelector('.teclas-da-copia button[aria-label="${nome}"]')`;
      await espera(`a tecla ${nome}`, `!!${alvo}`);
      await avalia(`${alvo}.scrollIntoView({ inline: "center", block: "nearest", behavior: "instant" }), true`);
      await dorme(500);
      await tocaNoElemento(alvo, nome);
    };
    // The finger on the terminal's first row puts the cursor there; then back down to the prompt by the mode's keys.
    const topoDoCursor = `document.querySelector(".copy-mode-cursor")?.getBoundingClientRect().top`;
    const antesDoToque = await avalia(topoDoCursor);
    const linha0 = await avalia(meio(`document.querySelector(".xterm-rows").firstElementChild`));
    await manda("Input.synthesizeTapGesture", { x: linha0.x, y: linha0.y, gestureSourceType: "touch" });
    await espera("o cursor na linha tocada", `${topoDoCursor} < ${antesDoToque} - 5`);
    await teclaDaCopia("Sair do modo de cópia");
    await dorme(1500);
    await espera("fora do modo de cópia", `!document.querySelector(".teclas-da-copia") && !document.querySelector(".copy-mode-cursor")`);
    await abrePaleta();
    await digitaNaPaleta("modo de copia");
    await naPaleta("Modo de cópia");
    await espera("o modo de cópia de novo, no prompt", `!!document.querySelector(".teclas-da-copia")`);
    await teclaDaCopia("Acima");
    await teclaDaCopia("Selecionar por linha");
    await espera("a seleção desenhada", `!!document.querySelector(".copy-mode-selection")`);
    await teclaDaCopia("Copiar a seleção e sair");
    await espera("a barra de volta", `!document.querySelector(".teclas-da-copia") && !!document.querySelector(".teclas")`);
    const copiadoNoModo = await avalia(`window.__TAURI_INTERNALS__.invoke("cola").then((c) => c.texto)`);
    if (copiadoNoModo.trim() !== "copia-33-e2e") throw new Error(`o modo de cópia copiou ${JSON.stringify(copiadoNoModo)}`);
    passo("o modo de cópia: o dedo põe o cursor, Acima, Linhas e Copiar levam a linha à área de transferência, Sair sai");

    // A finger held on the terminal chooses the word under it, as a phone's own text (pedido de 10/12/2026, "veja como
    // é feito no WhatsApp"): a handle at each end, over it a bar with Copiar and Selecionar tudo, the keys bar as it
    // was. A handle dragged takes its end along; held and moved past the screen's top, the screen rolls into the
    // history; a tap elsewhere leaves the text.
    await digita("echo pega-$((1+1))-este-trecho-fim");
    await espera("a linha para escolher", `document.querySelector(".xterm-rows").innerText.includes("pega-2-este-trecho-fim")`);
    // The middle of a character of the line the shell wrote (not the command's), as the page lays it out. The line
    // whole: "trecho" has "echo" in it.
    const pontoDe = (texto, desloca) => avalia(`(() => {
      const linha = [...document.querySelectorAll(".xterm-rows > div")].find((d) => d.textContent.trim() === "pega-2-este-trecho-fim");
      if (!linha) return null;
      const alvo = linha.textContent.indexOf(${JSON.stringify(texto)}) + ${desloca};
      const passos = document.createTreeWalker(linha, NodeFilter.SHOW_TEXT);
      let antes = 0;
      for (let n = passos.nextNode(); n; n = passos.nextNode()) {
        if (alvo < antes + n.length) {
          const r = document.createRange();
          r.setStart(n, alvo - antes);
          r.setEnd(n, alvo - antes + 1);
          const c = r.getBoundingClientRect();
          return { x: c.x + c.width / 2, y: c.y + c.height / 2 };
        }
        antes += n.length;
      }
      return null;
    })()`);
    // The keyboard back after copy mode, with Android's clipboard strip over it for the copy just made, lays the page
    // out again in steps, for seconds: the points are taken once they stayed put for 600 ms.
    async function pontosParados() {
      let de = null;
      let ate = null;
      for (let fim = Date.now() + 20000, parado = 0; parado < 3; ) {
        const d = await pontoDe("este-trecho", 0);
        const a = await pontoDe("este-trecho", "este-trecho".length - 1);
        const igual = (p, q) => p && q && p.x === q.x && p.y === q.y;
        parado = igual(d, de) && igual(a, ate) ? parado + 1 : 0;
        de = d;
        ate = a;
        if (parado < 3) {
          if (Date.now() > fim) throw new Error(`a linha para escolher não parou na tela: ${JSON.stringify({ de, ate })}`);
          await dorme(200);
        }
      }
      return { de, ate };
    }
    let { de, ate } = await pontosParados();
    const dedo = (x, y) => [{ x, y, id: 0 }];
    const alca = (lado) => `document.querySelector(".copy-mode-handle.${lado}:not([hidden])")`;
    const naBarraDoTexto = (texto) =>
      `[...document.querySelectorAll(".copy-mode-toolbar:not([hidden]) button")].find((b) => b.textContent === ${JSON.stringify(texto)})`;
    const colado = () => avalia(`window.__TAURI_INTERNALS__.invoke("cola").then((c) => c.texto)`);
    const semTexto = `!document.querySelector(".copy-mode-selection") && !document.querySelector(".copy-mode-toolbar") && !!document.querySelector(".teclas")`;
    const segura = async (p, descricao) => {
      await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: dedo(p.x, p.y) });
      await espera(descricao, `!!${alca("start")} && !!${alca("end")} && !!document.querySelector(".copy-mode-selection")`, 5);
      await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      await espera("a barra sobre o texto escolhido", `!!${naBarraDoTexto("Copiar")} && !!${naBarraDoTexto("Selecionar tudo")}`, 5);
    };
    await segura(de, "a palavra escolhida pelo dedo segurado");
    const barras = JSON.parse(await avalia(`JSON.stringify({ daCopia: !!document.querySelector(".teclas-da-copia"),
      teclas: !!document.querySelector(".teclas"), indicador: !!document.querySelector(".copy-mode-indicator:not([hidden])") })`));
    if (barras.daCopia || !barras.teclas || barras.indicador) {
      throw new Error(`o dedo segurado trocou a barra de teclas ou mostrou o modo de cópia: ${JSON.stringify(barras)}`);
    }
    await tocaNoElemento(naBarraDoTexto("Copiar"), "Copiar, na barra sobre o texto");
    await espera("o texto largado depois de Copiar", semTexto);
    const escolhida = await colado();
    if (escolhida !== "pega-2-este-trecho-fim") throw new Error(`o dedo segurado escolheu ${JSON.stringify(escolhida)}, não a palavra inteira`);
    // Each handle taken to a letter: the start to "este", the end to the last of "trecho". The finger on the handle's
    // middle goes as far from where the end goes as it was from the end's cell.
    ({ de, ate } = await pontosParados());
    await segura(de, "a palavra escolhida de novo");
    const arrastaAlca = async (lado, celula, para) => {
      const p = await espera(`a alça ${lado}`, `(() => { const r = ${alca(lado)}?.getBoundingClientRect(); return r && { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
      const alvo = { x: para.x + p.x - celula.x, y: para.y + p.y - celula.y };
      await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: dedo(p.x, p.y) });
      for (const f of [0.25, 0.5, 0.75, 1]) {
        await manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: dedo(p.x + (alvo.x - p.x) * f, p.y + (alvo.y - p.y) * f) });
        await dorme(50);
      }
      await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    };
    await arrastaAlca("start", await pontoDe("pega", 0), de);
    await arrastaAlca("end", await pontoDe("fim", 2), ate);
    await tocaNoElemento(naBarraDoTexto("Copiar"), "Copiar, depois das alças");
    await espera("o texto largado depois de Copiar", semTexto);
    const pelasAlcas = await colado();
    if (pelasAlcas !== "este-trecho") throw new Error(`as alças arrastadas escolheram ${JSON.stringify(pelasAlcas)}`);
    // Held and moved up past the screen's top for a second and a half: the screen rolls into the history, and the
    // stretch goes from there to the end of the word held.
    ({ de, ate } = await pontosParados());
    const topo = await avalia(`document.querySelector(".xterm-screen").getBoundingClientRect().top`);
    const fileiras = await avalia(`document.querySelectorAll(".xterm-rows > div").length`);
    const primeiraFileira = `document.querySelector(".xterm-rows").firstElementChild.textContent`;
    const antesDeRolar = await avalia(primeiraFileira);
    await manda("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: dedo(de.x, de.y) });
    await espera("a palavra escolhida pelo dedo segurado de novo", `!!document.querySelector(".copy-mode-selection")`, 5);
    for (const f of [0.25, 0.5, 0.75, 1]) {
      await manda("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: dedo(de.x, de.y + (topo - 30 - de.y) * f) });
      await dorme(50);
    }
    await dorme(1500);
    await manda("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await tocaNoElemento(naBarraDoTexto("Copiar"), "Copiar, depois de rolar");
    await espera("o texto largado depois de Copiar", semTexto);
    const rolado = await colado();
    const linhasRoladas = rolado.split("\n").length;
    if (linhasRoladas <= fileiras || !rolado.endsWith("pega-2-este-trecho-fim")) {
      throw new Error(`arrastado além do topo, a tela não rolou com o dedo (${linhasRoladas} linhas, ${fileiras} na tela): …${JSON.stringify(rolado.slice(-80))}`);
    }
    // Copied, the screen stays in the history where the finger took it, as a phone's own text does; what is typed
    // brings it back to the end.
    if ((await avalia(primeiraFileira)) === antesDeRolar) {
      throw new Error("depois de Copiar, a tela voltou ao fim em vez de ficar no histórico onde o dedo a levou");
    }
    await digita("true");
    // A tap elsewhere on the terminal leaves the text, and the keyboard as it was.
    ({ de } = await pontosParados());
    await segura(de, "a palavra escolhida para largar");
    const linhaDeCima = await avalia(meio(`document.querySelector(".xterm-rows").firstElementChild`));
    await manda("Input.synthesizeTapGesture", { x: linhaDeCima.x, y: linhaDeCima.y, gestureSourceType: "touch" });
    await espera("o texto largado pelo toque fora dele", semTexto, 5);
    passo(`o dedo segurado escolhe a palavra, com uma alça em cada ponta e Copiar e Selecionar tudo sobre ela; as alças arrastadas escolhem "este-trecho"; além do topo a tela rola com o dedo (${linhasRoladas} linhas); um toque fora larga`);

    // The same hold made by Android itself (adb's long press, not the inspector's touch events): it is also Android's
    // context menu, which xterm.js answered by putting its field under the finger and selecting it, and the keyboard
    // came up over copy mode with Android's own selection (pedido de 10/12/2026, "fica abrindo o teclado, não deixa eu
    // selecionar"). Copy mode opens and stays without the keyboard; the keyboard up before is back after.
    const tecladoNaTela = () => adb("shell", "dumpsys", "input_method").includes("mInputShown=true");
    // Made where a program asked for the mouse and the focus, as the Claude Code does (?1003, ?1006, ?1004): Chromium's
    // long press moves both, and xterm.js reporting them took the word away about 150 ms after it came, until 0.3.275
    // (on the Galaxy, 10/12/2026). A cat takes what goes to the program until the Ctrl-D below.
    await digita(`printf '\\033[?1003h\\033[?1006h\\033[?1004h'; echo pega-$((1+1))-este-trecho-fim; stty -echo; cat >/dev/null; stty echo; printf '\\033[?1003l\\033[?1006l\\033[?1004l'`);
    await espera("o mouse pedido pelo programa", `!!document.querySelector(".xterm.enable-mouse-events")`, 10);
    ({ de } = await pontosParados());
    const comTecladoAntes = tecladoNaTela();
    const pagina = await esperaTela("a página do Keep", (ns) => ns.find((n) => n.pacote === PACOTE && n.classe === "android.webkit.WebView"));
    const [dpr, larguraDaPagina, alturaDaPagina] = await avalia(`[devicePixelRatio, innerWidth, innerHeight]`);
    const longo = [Math.round(pagina.x + (de.x - larguraDaPagina / 2) * dpr), Math.round(pagina.y + (de.y - alturaDaPagina / 2) * dpr)].map(String);
    // Who lost the focus during the hold, said if the keyboard moved.
    await avalia(`window.__foco = [], document.addEventListener("focusout", (e) => window.__foco.push(String(e.target?.className)), true), true`);
    adb("shell", "input", "swipe", ...longo, ...longo, "1000");
    await espera("o texto escolhido pelo toque longo do Android", `!!document.querySelector(".copy-mode-selection") && !!${alca("start")}`, 5);
    for (let i = 0; i < 20 && tecladoNaTela(); i++) await dorme(250);
    await dorme(1500);
    // The keyboard goes while text is chosen (Chromium's long press takes the focus from the field anyway).
    const campo = JSON.parse(await avalia(`(() => { const t = document.querySelector(".xterm-helper-textarea");
      return JSON.stringify({ escolhido: t.selectionEnd - t.selectionStart, modo: t.getAttribute("inputmode"), barra: !!${naBarraDoTexto("Copiar")} }); })()`));
    if (tecladoNaTela() || !campo.barra || campo.escolhido > 0 || campo.modo !== "none") {
      const foco = await avalia(`JSON.stringify({ perderam: window.__foco, ativo: document.activeElement?.className })`);
      throw new Error(`o toque longo do Android mexeu no teclado ou escolheu o campo do xterm: ${JSON.stringify({ antes: comTecladoAntes, teclado: tecladoNaTela(), ...campo })}; o foco: ${foco}`);
    }
    // Android's own tap on the terminal's first row leaves it.
    const cima = await avalia(meio(`document.querySelector(".xterm-rows").firstElementChild`));
    adb("shell", "input", "tap", ...[pagina.x + (cima.x - larguraDaPagina / 2) * dpr, pagina.y + (cima.y - alturaDaPagina / 2) * dpr].map((n) => String(Math.round(n))));
    await espera("o texto largado pelo toque do Android", semTexto, 5);
    for (let i = 0; i < 40 && tecladoNaTela() !== comTecladoAntes; i++) await dorme(250);
    if (tecladoNaTela() !== comTecladoAntes) throw new Error(`largado o texto, o teclado não ficou como estava antes (${comTecladoAntes ? "aberto" : "fechado"})`);
    // The tap reported to the cat a press without a line's end: Enter ends that line, and the Ctrl-D then ends the cat.
    await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
    adb("shell", "input", "keyevent", "66");
    await dorme(500);
    await tocaNaTecla("Ctrl");
    await acesa("Ctrl");
    adb("shell", "input", "text", "d");
    await acesa("");
    await espera("o mouse devolvido pelo programa", `!document.querySelector(".xterm.enable-mouse-events")`, 10);
    passo(`o toque longo do próprio Android, numa aba com o mouse e o foco ligados como no Claude Code, escolhe a palavra sem o teclado nem a seleção do campo, e ela fica; o toque dele fora a larga${comTecladoAntes ? ", e o teclado volta" : ""}`);

    // Text being typed, held by Android's own long press: what is being typed is what the finger chose (pedido de
    // 13/12/2026, «o teclado some… seleciona tudo o que está na tela»). Android's selection of the field that holds
    // it, the keyboard up and no copy mode; Backspace takes the chosen text from the tab, the keyboard still up.
    // Short, for one row of the phone's; by the keyboard's way (insertText, as Gboard's commitText), which fills the
    // field: adb's text goes as a plugged keyboard's keys, which the field never holds.
    const digitado = "echo apaga-isto";
    const linhaDoDigitado = `[...document.querySelectorAll(".xterm-rows > div")].findLast((l) => l.textContent.includes("apaga-isto"))`;
    const noAparelho = async (p) => {
      const pg = await esperaTela("a página do Keep", (ns) => ns.find((n) => n.pacote === PACOTE && n.classe === "android.webkit.WebView"));
      const [r, w, h] = await avalia(`[devicePixelRatio, innerWidth, innerHeight]`);
      return [Math.round(pg.x + (p.x - w / 2) * r), Math.round(pg.y + (p.y - h / 2) * r)].map(String);
    };
    adb("shell", "input", "tap", ...(await noAparelho(await avalia(meio(`document.querySelector(".xterm-rows").lastElementChild`)))));
    for (let i = 0; i < 20 && !tecladoNaTela(); i++) await dorme(250);
    if (!tecladoNaTela()) throw new Error("tocado o terminal, o teclado não veio");
    await avalia(`document.querySelector(".xterm-helper-textarea").focus()`);
    await manda("Input.insertText", { text: digitado });
    await espera("o texto digitado na aba e no campo",
      `document.querySelector(".xterm-helper-textarea").value === ${JSON.stringify(digitado)} && !!${linhaDoDigitado}`, 10);
    const sobreODigitado = await avalia(`(() => { const b = ${linhaDoDigitado}.getBoundingClientRect(); return { x: b.left + 120, y: b.top + b.height / 2 }; })()`);
    const noDigitado = await noAparelho(sobreODigitado);
    adb("shell", "input", "swipe", ...noDigitado, ...noDigitado, "1000");
    await dorme(2000);
    const escolhido = JSON.parse(await avalia(`JSON.stringify((() => { const t = document.querySelector(".xterm-helper-textarea");
      return { valor: t.value, de: t.selectionStart, ate: t.selectionEnd, foco: document.activeElement === t, modo: t.getAttribute("inputmode"),
        copia: !!document.querySelector(".copy-mode-selection") }; })())`));
    const menu = await esperaTela("o menu do Android sobre o texto escolhido",
      (ns) => ns.find((n) => n.pacote === PACOTE && /^(Cut|Copy|Recortar|Cortar|Copiar)$/i.test(n.texto ?? "")), 5).catch(() => null);
    if (!tecladoNaTela() || escolhido.copia || !escolhido.foco || escolhido.de !== 0 || escolhido.ate !== digitado.length || escolhido.valor !== digitado || !menu) {
      throw new Error(`segurado o texto digitado, não foi ele o escolhido com o menu do Android e o teclado: ${JSON.stringify({ teclado: tecladoNaTela(), menu: !!menu, ...escolhido })}`);
    }
    adb("shell", "input", "keyevent", "67");
    await espera("o texto digitado apagado da aba e do campo", `!${linhaDoDigitado} && document.querySelector(".xterm-helper-textarea").value === ""`, 10);
    if (!tecladoNaTela()) throw new Error("apagado o texto digitado, o teclado fechou");
    passo("segurado o texto que se digita, é ele o escolhido, no campo do teclado com o menu do Android, sem o modo de cópia e com o teclado aberto; o Backspace o tira da aba inteiro");

    // A Claude in the other tab, as the computer sees one: a program by that name (sleep, renamed), its statusLine
    // naming its transcript, and in the transcript a file it made and handed over.
    const daConversa = dirname(MARCA);
    mkdirSync(join(daConversa, "bin"), { recursive: true });
    copyFileSync("/bin/sleep", join(daConversa, "bin", "claude"));
    // A copy of a system program keeps its signature for its old place, and the Mac kills it: signed again here.
    execFileSync("codesign", ["-f", "-s", "-", join(daConversa, "bin", "claude")], { stdio: "ignore" });
    chmodSync(join(daConversa, "bin", "claude"), 0o755);
    const relatorio = realpathSync(daConversa) + "/relatorio-e2e.pdf";
    writeFileSync(relatorio, "%PDF");
    execFileSync(KEEP, ["enviar", WORKSPACE, String(segunda.aba), "--texto", `${daConversa}/bin/claude 600`, "--tecla", "enter"]);
    await esperaNoHost("o claude falso à frente da aba", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === segunda.aba && a.comando === "claude"));
    const pidDoClaude = execFileSync("pgrep", ["-f", `${daConversa}/bin/claude 600`], { encoding: "utf8" }).trim().split("\n")[0];
    const shellDoClaude = execFileSync("ps", ["-o", "ppid=", "-p", pidDoClaude], { encoding: "utf8" }).trim();
    const transcricao = join(daConversa, "conversa.jsonl");
    writeFileSync(transcricao, JSON.stringify({ type: "assistant", timestamp: "2026-01-01T00:00:00.000Z",
      message: { role: "assistant", content: [{ type: "tool_use", name: "SendUserFile", input: { files: [relatorio] } }] } }) + "\n");
    mkdirSync(join(daConversa, "status"), { recursive: true });
    writeFileSync(join(daConversa, "status", `${shellDoClaude}.json`), JSON.stringify({ transcript_path: transcricao, session_id: "sessao-e2e" }));
    await abrePaleta();
    await digitaNaPaleta("paleta-e2e");
    await naPaleta("paleta-e2e");
    await esperaNoHost("o celular na aba do claude", comCelular(WORKSPACE, segunda.aba), 30);
    await espera("a aba do claude na tela", naAba, 30);
    await abrePaleta();
    await digitaNaPaleta("arquivos");
    await naPaleta("Arquivos da conversa");
    await espera("o arquivo que a conversa fez, na folha",
      `[...document.querySelectorAll(".folha .arquivo .nome")].some((n) => n.innerText === "relatorio-e2e.pdf")`, 30);
    await tocaNoElemento(`[...document.querySelectorAll(".folha .arquivo")].find((b) => b.querySelector(".nome")?.innerText === "relatorio-e2e.pdf")`, "o arquivo");
    // Brought to the phone, opened by the app the person picks (the system's chooser, here with none for a PDF) and
    // shared: the copy here is the file there.
    await naFolha("Abrir no celular");
    await esperaFrente("o seletor de apps do Android", "Chooser", 60);
    const trazido = execFileSync(ADB, ["-s", SERIAL, "exec-out", "run-as", PACOTE, "cat", "cache/baixados/relatorio-e2e.pdf"]);
    if (!trazido.equals(readFileSync(relatorio))) throw new Error("o arquivo trazido ao celular não é o do computador");
    adb("shell", "input", "keyevent", "4");
    await esperaFrente("o Keep de volta", PACOTE);
    await espera("a folha de pé", `!!document.querySelector(".folha .arquivo, .folha .acoes-da-folha")`);
    await naFolha("Compartilhar");
    await esperaFrente("o compartilhar do Android", "Chooser", 60);
    adb("shell", "input", "keyevent", "4");
    await esperaFrente("o Keep de volta", PACOTE);
    await naFolha("Pôr o caminho na aba");
    // Joined across the rows the phone's width broke it over.
    await espera("o caminho na aba", `${semFolha} && document.querySelector(".xterm-rows").innerText.replaceAll("\\n", "").includes("relatorio-e2e.pdf")`);
    execFileSync(KEEP, ["enviar", WORKSPACE, String(segunda.aba), "--tecla", "ctrl-c"]);
    passo("Arquivos da conversa lê a transcrição do Claude da aba no computador; o arquivo vem ao celular para abrir ou compartilhar, e o caminho vai para a aba");
    // A Codex in the same tab: a program by that name (cat, renamed, which shows a Codex screen and stays), its status
    // line naming the conversation, and Codex's index and rollout in the test's Codex home (CODEX_HOME there).
    const casaDoCodex = join(daConversa, "codex");
    const sessaoDoCodex = "0199e2e0-0000-7000-8000-00000000c0de";
    const doCodex = realpathSync(daConversa) + "/planilha-do-codex.csv";
    writeFileSync(doCodex, "a,b\n");
    const doDia = join(casaDoCodex, "sessions", "2026", "01", "01");
    mkdirSync(doDia, { recursive: true });
    writeFileSync(join(casaDoCodex, "session_index.jsonl"),
      JSON.stringify({ id: sessaoDoCodex, thread_name: "Codex e2e", updated_at: "2026-01-01T00:00:00Z" }) + "\n");
    // It added the file, and named it in its answer, as a Markdown link: what makes a file one it made for the person.
    const doRollout = (item) => JSON.stringify({ timestamp: "2026-01-01T00:00:00.000Z", type: "event_msg", payload: { type: "item_completed", item } }) + "\n";
    writeFileSync(join(doDia, `rollout-2026-01-01T00-00-00-${sessaoDoCodex}.jsonl`),
      doRollout({ type: "FileChange", changes: { [doCodex]: { type: "add" } } }) +
        doRollout({ type: "AgentMessage", content: [{ type: "text", text: `Pronto: [planilha-do-codex.csv](${doCodex})` }] }));
    const telaDoCodex = join(daConversa, "tela-do-codex.txt");
    // Codex fits its status line to the width, and the phone's is narrow: one that fits it.
    writeFileSync(telaDoCodex, "• Pronto.\n\n› \n\n  o3 high · ~ · Codex e2e\n");
    copyFileSync("/bin/cat", join(daConversa, "bin", "codex"));
    execFileSync("codesign", ["-f", "-s", "-", join(daConversa, "bin", "codex")], { stdio: "ignore" });
    chmodSync(join(daConversa, "bin", "codex"), 0o755);
    execFileSync(KEEP, ["enviar", WORKSPACE, String(segunda.aba), "--texto", `clear; ${daConversa}/bin/codex ${telaDoCodex} -`, "--tecla", "enter"]);
    await esperaNoHost("o codex falso à frente da aba", (l) => l.abas.find((a) => a.workspace === WORKSPACE && a.aba === segunda.aba && a.comando === "codex"));
    await espera("a tela do Codex na aba", `document.querySelector(".xterm-rows").innerText.includes("o3 high · ~ · Codex e2e")`, 30);
    await abrePaleta();
    await digitaNaPaleta("arquivos");
    await naPaleta("Arquivos da conversa");
    await espera("o arquivo que o Codex fez, na folha",
      `[...document.querySelectorAll(".folha .arquivo .nome")].some((n) => n.innerText === "planilha-do-codex.csv")`, 30);
    await voltar();
    await espera("a folha fechada", semFolha);
    execFileSync(KEEP, ["enviar", WORKSPACE, String(segunda.aba), "--tecla", "ctrl-c"]);
    passo("e a do Codex, achada pelo nome que a linha de status dele dá à conversa");

    console.log("==> senhas e e-mail da IA");
    // The computer's own, asked of its `keep ia` (a home and a Keychain of the test's there): what the sheet keeps is
    // what the core there lists, the password never in a word, and the screen out of captures while the sheet is open.
    const daIa = (...args) => JSON.parse(execFileSync(KEEP, ["ia", ...args, "--json"], { encoding: "utf8" }));
    const noCampo = (rotulo, texto) => avalia(`(() => {
      const l = [...document.querySelectorAll(".folha label.campo")].find((c) => c.firstChild?.textContent?.trim() === ${JSON.stringify(rotulo)});
      const i = l?.querySelector("input");
      if (!i) return false;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, ${JSON.stringify(texto)});
      i.dispatchEvent(new Event("input", { bubbles: true }));
      return true;
    })()`).then((ok) => { if (!ok) throw new Error(`sem o campo “${rotulo}” na folha`); });
    await abrePaleta();
    await digitaNaPaleta("senhas");
    await naPaleta("Senhas para a IA");
    await espera("a folha das senhas, lida lá", `!!document.querySelector(".senhas-da-ia") && !document.querySelector(".senhas-da-ia .erro") && ![...document.querySelectorAll(".senhas-da-ia p")].some((p) => p.innerText === "Lendo…")`);
    await esperaProtecao("a folha das senhas aberta", true);
    await noCampo("De que é esta senha", "servidor de testes");
    await noCampo("Senha", "segredo-e2e-7q");
    await naFolha("Guardar");
    await espera("a senha guardada na lista", `[...document.querySelectorAll(".senhas-da-ia .guardada .nome")].some((n) => n.innerText === "servidor de testes")`, 30);
    const senhasLa = daIa("senha", "listar");
    if (!senhasLa.senhas?.some((x) => x.nome === "servidor de testes") || JSON.stringify(senhasLa).includes("segredo-e2e-7q")) {
      throw new Error(`a senha não está lá (ou o valor saiu na lista): ${JSON.stringify(senhasLa)}`);
    }
    await tocaNoElemento(`document.querySelector('.senhas-da-ia button[aria-label="Apagar “servidor de testes”"]')`, "Apagar");
    await espera("a confirmação de apagar", `[...document.querySelectorAll(".senhas-da-ia .guardada .nome")].some((n) => n.innerText.startsWith("Apagar “servidor de testes”"))`);
    await naFolha("Apagar");
    await espera("a senha fora da lista", `!document.querySelector(".senhas-da-ia .guardada")`, 30);
    if (daIa("senha", "listar").senhas?.length) throw new Error("a senha apagada continua lá");
    await voltar();
    await espera("a folha fechada", `!document.querySelector(".senhas-da-ia")`);
    await esperaProtecao("a folha das senhas fechada", false);
    passo("Senhas para a IA guarda a senha no cofre de lá pelo keep ia (o valor nunca na lista), apaga com confirmação, e a tela fica fora das capturas enquanto a folha está aberta");

    await abrePaleta();
    await digitaNaPaleta("e-mail");
    await naPaleta("E-mail para a IA");
    await espera("a folha do e-mail com os provedores de lá", `document.querySelectorAll(".email-da-ia select option").length > 3`, 30);
    await noCampo("Nome da conta", "Teste");
    await noCampo("Endereço do remetente", "ia@gmail.com");
    await espera("o servidor preenchido pelo provedor do endereço", `[...document.querySelectorAll(".email-da-ia label.campo")].find((c) => c.firstChild?.textContent?.trim() === "Servidor SMTP")?.querySelector("input").value === "smtp.gmail.com"`);
    await noCampo("Senha de aplicativo", "app-senha-e2e");
    await naFolha("Guardar");
    await espera("a conta na lista", `[...document.querySelectorAll(".email-da-ia .guardada .nome")].some((n) => n.innerText === "Teste")`, 30);
    const contaLa = () => daIa("email", "contas").contas?.find((c) => c.nome === "Teste");
    if (contaLa()?.endereco !== "ia@gmail.com") throw new Error(`a conta não está lá: ${JSON.stringify(daIa("email", "contas"))}`);
    await tocaNoElemento(`document.querySelector('.email-da-ia input[aria-label="Ligar “Teste”"]')`, "a chave da conta");
    for (let i = 0; i < 50 && contaLa()?.ligada !== false; i++) await dorme(200);
    if (contaLa()?.ligada !== false) throw new Error(`a chave não desligou a conta lá: ${JSON.stringify(contaLa())}`);
    await tocaNoElemento(`document.querySelector('.email-da-ia button[aria-label="Apagar “Teste”"]')`, "Apagar a conta");
    await naFolha("Apagar");
    await espera("a conta fora da lista", `!document.querySelector(".email-da-ia .guardada")`, 30);
    if (contaLa()) throw new Error("a conta apagada continua lá");
    await voltar();
    await espera("a folha do e-mail fechada", `!document.querySelector(".email-da-ia")`);
    await esperaProtecao("a folha do e-mail fechada", false);
    passo("E-mail para a IA: o provedor do endereço preenche o servidor, a conta vai para lá, a chave a desliga e Apagar a tira, com confirmação");

    console.log("==> aparelhos e servidores");
    // Another device paired with the computer (a line as the pairing writes it, in the test's authorized_keys), let go
    // from here; and a server of the computer's named and taken off (the test's hosts.json).
    const chaves = process.env.KEEP_AUTHORIZED_KEYS;
    const chaveDoOutro = join(dirname(chaves), "outro-aparelho");
    execFileSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-C", "", "-f", chaveDoOutro]);
    const publicaDoOutro = readFileSync(`${chaveDoOutro}.pub`, "utf8").trim().split(/\s+/).slice(0, 2).join(" ");
    writeFileSync(chaves, `${readFileSync(chaves, "utf8")}restrict ${publicaDoOutro} keep-aparelho:outro-e2e\n`);
    await abrePaleta();
    await digitaNaPaleta("aparelhos");
    await naPaleta("Aparelhos e servidores");
    const naLista = (nome) => `[...document.querySelectorAll(".aparelhos-e-servidores .guardada .nome")].some((n) => n.innerText === ${JSON.stringify(nome)})`;
    await espera("os aparelhos de lá, este marcado", `${naLista("outro-e2e")} && [...document.querySelectorAll(".aparelho .detalhe")].some((d) => d.innerText === "este aparelho")`, 30);
    await tocaNoElemento(`document.querySelector('.aparelhos-e-servidores button[aria-label="Revogar “outro-e2e”"]')`, "Revogar");
    await naFolha("Sim");
    await espera("o outro aparelho fora da lista", `!${naLista("outro-e2e")} && document.querySelectorAll(".aparelho").length === 1`, 30);
    const depoisDeRevogar = readFileSync(chaves, "utf8");
    if (depoisDeRevogar.includes("outro-e2e") || !depoisDeRevogar.includes("keep-aparelho:")) {
      throw new Error(`revogar não tirou só o outro aparelho: ${depoisDeRevogar}`);
    }
    await noCampo("Nome", "srv-e2e");
    await noCampo("Destino ssh", "ana@estudio.local");
    await naFolha("Guardar");
    await espera("o servidor na lista", naLista("srv-e2e"), 30);
    const hostsLa = JSON.parse(execFileSync(KEEP, ["host", "ls", "--json"], { encoding: "utf8" }));
    if (hostsLa.hosts?.find((h) => h.nome === "srv-e2e")?.destino !== "ana@estudio.local") throw new Error(`o servidor não está lá: ${JSON.stringify(hostsLa)}`);
    await tocaNoElemento(`document.querySelector('.aparelhos-e-servidores button[aria-label="Tirar “srv-e2e”"]')`, "Tirar");
    await naFolha("Sim");
    await espera("o servidor fora da lista", `!${naLista("srv-e2e")}`, 30);
    // Another device paired from here: the one-use code that `keep host parear --pela-janela` there made, as a QR on
    // the screen (out of captures; its drawing read here as a camera reads it) and as text; another replaces it, one
    // key at a time in authorized_keys; the code taken (the forced command of its one-use key, as the sshd there runs
    // it when the other device logs in) pairs the other device; and one given up leaves nothing there.
    const deUsoUnico = () => readFileSync(chaves, "utf8").split("\n").filter((l) => l.includes(" keep-parear-"));
    const codigoNaTela = () => avalia(`document.querySelector(".parear-outro .codigo-de-parear")?.innerText ?? ""`);
    await naFolha("Parear outro aparelho");
    await espera("o QR do código", `!!document.querySelector(".parear-outro svg.qr path")?.getAttribute("d")`, 30);
    await esperaProtecao("o código para outro aparelho", true);
    const primeiro = await codigoNaTela();
    if (!primeiro.startsWith("keep-parear:")) throw new Error(`o código na tela não é um código: ${primeiro}`);
    // The QR as the page drew it (its SVG), drawn again here by WebKit (Quick Look) and read as a camera reads it.
    const desenho = await avalia(`document.querySelector(".parear-outro svg.qr").outerHTML`);
    const svg = join(dirname(chaves), "qr.svg");
    writeFileSync(svg, desenho.replace("<svg ", '<svg xmlns="http://www.w3.org/2000/svg" width="800" height="800" '));
    execFileSync("qlmanage", ["-t", "-s", "800", "-o", dirname(chaves), svg], { stdio: "ignore" });
    const lido = execFileSync(process.env.LE_QR, [`${svg}.png`], { encoding: "utf8" }).trim();
    if (lido !== primeiro) throw new Error(`o QR na tela diz outra coisa: ${lido} ≠ ${primeiro}`);
    const umaChave = deUsoUnico();
    if (umaChave.length !== 1) throw new Error(`o código não pôs uma chave de uso único lá: ${umaChave.length}`);
    await naFolha("Gerar outro");
    await espera("outro código", `(document.querySelector(".parear-outro .codigo-de-parear")?.innerText ?? ${JSON.stringify(primeiro)}) !== ${JSON.stringify(primeiro)}`, 30);
    const outraChave = deUsoUnico();
    if (outraChave.length !== 1 || outraChave[0] === umaChave[0]) throw new Error(`o código novo não trocou a chave de uso único: ${JSON.stringify(outraChave)}`);
    const tablet = join(dirname(chaves), "tablet");
    execFileSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-C", "", "-f", tablet]);
    const publicaDoTablet = readFileSync(`${tablet}.pub`, "utf8").trim().split(/\s+/).slice(0, 2).join(" ");
    const forcado = outraChave[0].match(/command="([^"]+)"/)?.[1];
    if (!forcado?.includes(" host aceitar-aparelho ")) throw new Error(`a chave de uso único não tem o comando do aceite: ${outraChave[0]}`);
    execFileSync("/bin/sh", ["-c", forcado], { input: `${publicaDoTablet} Tablet-e2e\n` });
    await espera("o tablet na lista e o aviso do pareado", `${naLista("Tablet-e2e")} && [...document.querySelectorAll(".aparelhos-e-servidores [role=status]")].some((s) => s.innerText.startsWith("Pareado:")) && !document.querySelector(".parear-outro svg.qr")`, 30);
    await esperaProtecao("o código aceito", false);
    if (deUsoUnico().length) throw new Error("a chave de uso único ficou depois do aceite");
    // The tablet let go again from here: only its line goes.
    await tocaNoElemento(`document.querySelector('.aparelhos-e-servidores button[aria-label="Revogar “Tablet-e2e”"]')`, "Revogar o tablet");
    await naFolha("Sim");
    await espera("o tablet fora da lista", `!${naLista("Tablet-e2e")}`, 30);
    if (readFileSync(chaves, "utf8").includes("Tablet-e2e")) throw new Error("a linha do tablet ficou no authorized_keys");
    await naFolha("Parear outro aparelho");
    await espera("um código de novo", `!!document.querySelector(".parear-outro svg.qr")`, 30);
    if (deUsoUnico().length !== 1) throw new Error("o código de novo não pôs a chave de uso único");
    await naFolha("Fechar");
    const largado = Date.now() + 10_000;
    while (deUsoUnico().length) {
      if (Date.now() > largado) throw new Error("o código largado deixou a chave de uso único lá");
      await dorme(200);
    }
    await voltar();
    await espera("a folha fechada", `!document.querySelector(".aparelhos-e-servidores")`);
    passo("Aparelhos e servidores: este aparelho marcado, outro revogado (só a linha dele sai do authorized_keys de lá), e um servidor nomeado e tirado do hosts.json de lá");
    passo("Parear outro aparelho: o QR na tela (fora das capturas) diz o código de uso único; Gerar outro troca a chave de lá; o código aceito pareia o tablet, que entra na lista (e sai, revogado); o largado não deixa chave");
    await voltar();
    await espera("a lista de novo", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);

    console.log("==> o rodapé");
    // Under the list, the computer's memory as `keep restauro memoria` there measures it (this Mac, on the test's
    // daemon): the bar's percent is the core's in use (as the Mac's bar sums it), within what the memory moves
    // between the two readings.
    await espera("a barra de RAM do computador", `!!document.querySelector('.rodape [role=meter][aria-label^="Memória RAM"]')`, 40);
    const naBarra = await avalia(`Number(document.querySelector('.rodape [role=meter][aria-label^="Memória RAM"]').getAttribute("aria-valuenow"))`);
    const medida = JSON.parse(execFileSync(KEEP, ["restauro", "memoria"], { encoding: "utf8" })).leitura;
    const doNucleo = ((medida.usado ?? medida.total - medida.disponivel) / medida.total) * 100;
    if (!(Math.abs(naBarra - doNucleo) <= 10)) throw new Error(`a barra de RAM diz ${naBarra}%, e o núcleo de lá, ${doNucleo.toFixed(0)}%`);
    const textoDaRam = await avalia(`document.querySelector(".rodape .memoria .detalhe").innerText`);
    if (!/^\d+,\d GB \/ \d+,\d GB$/.test(textoDaRam)) throw new Error(`a RAM não diz quanto de quanto: ${textoDaRam}`);
    // And how old it is (pedido de 10/12/2026): read every 5 s, it says "lida agora", or a late one "lida há 12 s".
    const idadeDaRam = await avalia(`document.querySelector(".rodape .memoria .idade").innerText`);
    if (!/^lida (agora|há \d+ s)$/.test(idadeDaRam)) throw new Error(`a RAM não diz há quanto foi lida: ${idadeDaRam}`);
    passo(`o rodapé do computador: a RAM de lá (${textoDaRam}, ${naBarra}% na barra, ${doNucleo.toFixed(0)}% no núcleo, ${idadeDaRam})`);
    // A config.lua with a mistake there (the test's): the footer says so, in the core's words; fixed, it goes.
    const configLua = join(process.env.XDG_CONFIG_HOME, "keep", "config.lua");
    mkdirSync(dirname(configLua), { recursive: true });
    writeFileSync(configLua, 'keep.ao("nada", 3)\n');
    const avisoDoLua = `(document.querySelector('.rodape [role=alert]')?.innerText ?? "")`;
    await espera("o problema do config.lua no rodapé", `${avisoDoLua}.includes("config.lua") && ${avisoDoLua}.includes("não há esse evento")`, 45);
    rmSync(configLua);
    await espera("o aviso do config.lua fora", `!${avisoDoLua}.includes("config.lua")`, 45);
    passo("o rodapé diz o que há de errado no config.lua do computador, nas palavras do keep lua conferir, e o aviso sai com ele certo");

    await abreAAba();

    console.log("==> voltar e backup");
    await voltar();
    await espera("a lista de novo", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);
    passo("o voltar do Android sai da aba para a lista, sem fechar o app");
    semBackup();

    console.log("==> a fonte do Android");
    await aFonteMuda(() => espera("a lista depois da fonte", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`));

    console.log("==> os avisos das abas");
    await voltar();
    await espera("a tela inicial", `!!${botao("Avisos das abas")}`);
    await ligaOsAvisos(() => toca("Avisos das abas"));
    await espera("a chave ligada", `document.querySelector(".chave")?.getAttribute("aria-checked") === "true"`);
    await oAvisoAbreAAba(async () => {
      await espera("a aba aberta pela notificação", `!!document.querySelector(".xterm-rows") && document.querySelector(".main .barra p")?.innerText.startsWith(${JSON.stringify(WORKSPACE + " · ")})`, 30);
    });
    await oResponderDoAviso(async (nome) => {
      await espera("a folha da pergunta pelo Responder", `document.querySelector(".resposta h2")?.innerText.replace(/^\\d+ /, "") === ${JSON.stringify(nome)}`, 30);
      await espera("as opções da pergunta na folha", `JSON.stringify([...document.querySelectorAll(".resposta .opcao")].map((b) => b.textContent)) === '["Yes","No"]'`, 30);
      await dorme(1000);
      await tocaNoElemento(`[...document.querySelectorAll(".resposta .opcao")].find((b) => b.textContent === "Yes")`, "a opção Yes");
      await espera("a folha fechada", `!document.querySelector(".folha")`, 30);
    });
    console.log("==> a senha pedida pela IA");
    await aSenhaPeloCelular(async (comando) => {
      await espera("a folha do pedido de senha", `!!document.querySelector(".comando-da-senha")?.innerText.includes(${JSON.stringify(comando)})`, 30);
      await toca("Negar");
      await espera("a folha do pedido fechada", `!document.querySelector(".comando-da-senha")`, 30);
    });
    console.log("==> os avisos com o Android em repouso");
    await oAvisoComOAndroidEmRepouso();
    console.log("==> a aba fora da tela");
    await aAbaDescansaForaDaTela(async () => {
      // The app comes back on the screen it was left on: the tab a notice opened before is left for the list. Back
      // from it returns to the screen the notice opened it over, the start screen here: then the computer's line.
      if (await avalia(`!!document.querySelector(".xterm-rows")`)) {
        await voltar();
        await espera("a lista ou a tela inicial depois da aba", `!document.querySelector(".xterm-rows") && (!!document.querySelector(".workspace") || !!${botao("Avisos das abas")})`);
        if (!(await avalia(`!!document.querySelector(".workspace")`))) {
          await tocaNoElemento(`document.querySelector(".lista button.linha")`, "o computador na tela inicial");
          await espera("a lista antes de abrir a aba", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);
        }
      }
      await abreAAba();
    }, (marca) =>
      espera(`o que a aba escreveu fora da tela (${marca})`, `document.querySelector(".xterm-rows")?.innerText.includes(${JSON.stringify(marca)})`, 30));
    await voltar();
    await espera("a lista depois da aba", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);
    await tiradoDosRecentes();
    inspecao.fecha();
    inspecao = await inspetor();
    await espera("a tela inicial do app aberto de novo", `!!${botao("Avisos das abas")}`, 30);
    await espera("a chave ainda ligada", `document.querySelector(".chave")?.getAttribute("aria-checked") === "true"`);
    passo("aberto de novo, os avisos voltam sozinhos: a chave ligada e o serviço de pé");
    await toca("Avisos das abas");
    await espera("a chave desligada", `document.querySelector(".chave")?.getAttribute("aria-checked") === "false"`);
    await esperaServico("desligados os avisos", false);
    passo("desligados, o serviço para");

    console.log("==> as teclas da barra");
    await toca("Teclas da barra");
    await avalia(`(() => {
      const t = document.querySelector("textarea");
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(t, "Esc  git F10 Joy");
      t.dispatchEvent(new Event("input", { bubbles: true }));
    })()`);
    await toca("Salvar");
    await espera("a tela inicial de novo", `!!${botao("Teclas da barra")} && !!document.querySelector(".lista .linha")`);
    await tocaNoElemento(`document.querySelector(".lista .linha")`, "o computador na tela inicial");
    await espera("a lista de novo", `!!document.querySelector(".workspace")`);
    await abreAAba();
    await espera("a barra escrita", `${JSON.stringify(JSON.stringify(["Esc", "git", "F10", "✥"]))} === JSON.stringify([...document.querySelectorAll(".teclas .tecla")].map((b) => b.textContent))`);
    passo("a barra da aba é a escrita em Teclas da barra: Esc git F10 ✥");
    await voltar();
    await espera("a lista de novo", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);

    console.log("==> a aparência");
    // A theme of the computers' catalogue and a bigger font, chosen in Aparência, reach the open terminal; back to
    // the phone's light or dark and the default size, the terminal follows again.
    await abrePaleta();
    await digitaNaPaleta("aparência");
    await naPaleta("Aparência: tema e tamanho do texto");
    await espera("a tela Aparência", `!!document.querySelector(".temas .linha")`, 30);
    // From the default (Padrão disabled there), A+ is 14 px. Until 0.3.269 the pinch, earlier, left the font here too.
    if (await avalia(`!!${botao("Padrão")}`)) await toca("Padrão");
    await espera("o texto no padrão", `localStorage.getItem("keep.fonte") === "13"`);
    await toca("A+");
    await espera("o texto maior", `localStorage.getItem("keep.fonte") === "14"`);
    await avalia(`(() => {
      const i = document.querySelector(".campo input");
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, "dracula");
      i.dispatchEvent(new Event("input", { bubbles: true }));
    })()`);
    await espera("o Dracula na busca", `[...document.querySelectorAll(".temas .linha")].some((b) => b.innerText === "Dracula")`);
    await tocaNoElemento(`[...document.querySelectorAll(".temas .linha")].find((b) => b.innerText === "Dracula")`, "o Dracula");
    // Opened from the palette, Aparência goes back to the computer's list.
    await voltar();
    await espera("a lista de novo", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);
    await abreAAba();
    const fundo = `getComputedStyle(document.querySelector(".xterm-scrollable-element")).backgroundColor`;
    await espera("o fundo do Dracula no terminal", `${fundo} === "rgb(40, 42, 54)"`, 15);
    await espera("o texto de 14 px no terminal", `getComputedStyle(document.querySelector(".xterm-rows")).fontSize === "14px"`, 15);
    await voltar();
    await espera("a lista de novo", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);
    await abrePaleta();
    await digitaNaPaleta("aparência");
    await naPaleta("Aparência: tema e tamanho do texto");
    await toca("Usar o claro ou o escuro do celular");
    await toca("Padrão");
    await espera("o tema e a fonte de volta", `!localStorage.getItem("keep.tema") && localStorage.getItem("keep.fonte") === "13"`);
    await voltar();
    passo("Aparência: o Dracula do catálogo e o texto de 14 px chegam ao terminal; de volta ao tema do celular e ao padrão");

    console.log("==> os atalhos de um teclado");
    // A keyboard plugged into the phone: Ctrl+Shift+Alt+P opens the palette, and Ctrl+= makes the text bigger, as on
    // the computer (the table packages/ui/atalhos.cases.json), before the terminal gets the keys.
    const peloTeclado = async (code, key, mods) => {
      for (const type of ["rawKeyDown", "keyUp"]) {
        await manda("Input.dispatchKeyEvent", { type, code, key, modifiers: mods, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0) });
      }
    };
    await espera("a lista", `!!document.querySelector(".workspace")`);
    await peloTeclado("KeyP", "P", 2 | 1 | 8);
    await espera("a paleta aberta pelo teclado", `!!document.querySelector(".paleta")`);
    await voltar();
    await espera("a paleta fechada", `!document.querySelector(".paleta")`);
    await peloTeclado("Equal", "=", 2);
    await espera("o texto maior pelo teclado", `localStorage.getItem("keep.fonte") === "14"`);
    await peloTeclado("Minus", "-", 2);
    await espera("o texto de volta pelo teclado", `localStorage.getItem("keep.fonte") === "13"`);
    passo("um teclado ligado ao celular: Ctrl+Shift+Alt+P abre a paleta e Ctrl+= e Ctrl+- mudam o texto, como no computador");

    console.log("==> os atalhos do ícone");
    // A long press on Keep's icon lists the tabs opened last (the phone's quick view of a tab): the test's are there,
    // as dynamic shortcuts of the app, each straight to its tab.
    const atalhos = adb("shell", "dumpsys", "shortcut");
    const doKeep = atalhos.split(/ShortcutInfo \{/).filter((x) => x.includes(`packageName=${PACOTE}`) && /flags=[^,]*Dyn/.test(x));
    if (!doKeep.some((x) => x.includes(`/${WORKSPACE}/`))) {
      throw new Error(`os atalhos do ícone não têm as abas abertas: ${doKeep.map((x) => x.slice(0, 160)).join(" | ") || "nenhum"}`);
    }
    passo(`os atalhos do ícone do Keep trazem as abas abertas por último (${doKeep.length})`);

    console.log("==> o computador que só aceita senha");
    // An sshd that takes no key, not even the code's (tools/android-e2e.sh: the tests' russh server, with a host key of
    // its own, before the same daemon): the app asks for the password, keeps it sealed by a key of the Keystore, and
    // logs in with it from then on, the app opened again included.
    const parearSenha = spawn(KEEP, ["host", "parear", "--sem-qr", "--porta", PORTA_SENHA, "--endereco", "10.0.2.2",
      "--chaves", CHAVES_SENHA, "--chave-do-host", `${CHAVE_SENHA}.pub`, "--nome", "computador-de-senha"],
      { stdio: ["ignore", "pipe", "pipe"] });
    let ditoPeloParear = "";
    parearSenha.stdout.on("data", (b) => (ditoPeloParear += b));
    parearSenha.stderr.on("data", (b) => (ditoPeloParear += b));
    try {
      let codigoSenha = "";
      for (let i = 0; i < 100 && !codigoSenha; i++) {
        codigoSenha = ditoPeloParear.split("\n").find((l) => l.startsWith("keep-parear:")) ?? "";
        if (!codigoSenha) await dorme(100);
      }
      if (!codigoSenha) throw new Error(`o keep host parear do servidor de senha não mostrou o código: ${ditoPeloParear}`);
      const impressaoSenha = execFileSync("ssh-keygen", ["-lf", `${CHAVE_SENHA}.pub`], { encoding: "utf8" }).split(" ")[1];
      await mataLogoDepois(async () => {});
      inspecao.fecha();
      inspecao = await inspetor();
      await espera("a tela inicial", `!!${botao("Parear um computador")}`, 30);
      await toca("Parear um computador");
      await espera("o campo do código", `!!document.querySelector("textarea")`);
      await avalia(`(() => {
        const t = document.querySelector("textarea");
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(t, ${JSON.stringify(codigoSenha)});
        t.dispatchEvent(new Event("input", { bubbles: true }));
      })()`);
      await toca("Continuar");
      const mostradaSenha = await espera("a impressão digital do servidor de senha", `document.querySelector(".impressao")?.innerText`);
      if (mostradaSenha.replace(/\s+/g, "") !== impressaoSenha) {
        throw new Error(`a impressão mostrada (${mostradaSenha}) não é a do servidor de senha (${impressaoSenha})`);
      }
      await toca("É a mesma: parear");
      await espera("o campo da senha", `!!document.querySelector("input[type=password]")`, 60);
      await esperaProtecao("o campo da senha", true);
      await avalia(`(() => {
        const t = document.querySelector("input[type=password]");
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(t, ${JSON.stringify(SENHA_TESTE)});
        t.dispatchEvent(new Event("input", { bubbles: true }));
      })()`);
      await toca("Entrar e parear");
      // By the section's name: the title also says the state of the workspace's general tab ("terminou").
      const peloDeSenha = `document.querySelector(".barra h1")?.innerText === "computador-de-senha" &&
        [...document.querySelectorAll(".workspace")].some((w) => w.dataset.workspace === ${JSON.stringify(WORKSPACE)})`;
      await espera(`o workspace ${WORKSPACE} pelo servidor de senha`, peloDeSenha, 60);
      for (let i = 0; i < 50 && !ditoPeloParear.includes("Pareado: keep-aparelho:"); i++) await dorme(100);
      if (!ditoPeloParear.includes("Pareado: keep-aparelho:")) {
        throw new Error(`o keep host parear do servidor de senha não viu o aparelho: ${ditoPeloParear}`);
      }
      passo("um computador que só aceita senha: o app pede a senha da conta, pareia com ela e lista o workspace do teste");

      // Kept sealed: the app's file of computers has it only as the Keystore's AES sealed it.
      const guardados = execFileSync(ADB, ["-s", SERIAL, "exec-out",
        `run-as ${PACOTE} sh -c 'cat $(find . -name computadores.json | head -1)'`], { encoding: "utf8" });
      const deSenha = JSON.parse(guardados).find((c) => c.nome === "computador-de-senha");
      if (!deSenha?.senha) throw new Error(`o computador de senha foi guardado sem a senha: ${guardados.slice(0, 400)}`);
      if (guardados.includes(SENHA_TESTE) || Buffer.from(deSenha.senha, "base64").toString("latin1").includes(SENHA_TESTE)) {
        throw new Error("a senha do computador foi guardada às claras");
      }
      passo("a senha fica no aparelho só selada pelo Keystore, nunca às claras");

      await mataLogoDepois(async () => {});
      inspecao.fecha();
      inspecao = await inspetor();
      const linhaDeSenha = `[...document.querySelectorAll(".lista .linha")].find((b) => b.querySelector(".nome")?.innerText === "computador-de-senha")`;
      await espera("o computador de senha na tela inicial do app aberto de novo", `!!${linhaDeSenha}`, 30);
      await tocaNoElemento(linhaDeSenha, "o computador de senha na tela inicial");
      await espera(`o workspace ${WORKSPACE} pelo servidor de senha, com o app aberto de novo`, peloDeSenha, 60);
      passo("aberto de novo, o app entra no computador de senha com a senha guardada");

      console.log("==> o nome do computador neste celular");
      // The computer called something else on this phone alone: everywhere its name shows and with the app opened
      // again. What it is reached by (its addresses, its host key, the sealed password) and its place in the list stay
      // as they were, and an empty name brings its own back.
      const pareados = () => JSON.parse(execFileSync(ADB, ["-s", SERIAL, "exec-out",
        `run-as ${PACOTE} sh -c 'cat $(find . -name computadores.json | head -1)'`], { encoding: "utf8" }));
      const semNome = (cs) => JSON.stringify(cs.map(({ nome, nome_de_la, ...resto }) => resto));
      const daNome = async (nome) => {
        await toca("Renomear este computador");
        await espera("o campo do nome", `!!document.querySelector(".formulario input")`);
        await avalia(`(() => {
          const i = document.querySelector(".formulario input");
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, ${JSON.stringify(nome)});
          i.dispatchEvent(new Event("input", { bubbles: true }));
        })()`);
        await toca("Salvar");
      };
      const titulo = (nome) => `document.querySelector(".barra h1")?.innerText === ${JSON.stringify(nome)}`;
      const antes = pareados();
      await daNome("  Mac da sala ");
      await espera("o nome novo no título", titulo("Mac da sala"));
      const comNome = pareados();
      if (semNome(comNome) !== semNome(antes)) throw new Error("renomear mudou mais que o nome do computador guardado");
      await mataLogoDepois(async () => {});
      inspecao.fecha();
      inspecao = await inspetor();
      const naLista = `JSON.stringify([...document.querySelectorAll(".lista .linha .nome")].map((n) => n.innerText))`;
      const esperados = JSON.stringify(antes.map((c) => (c.nome === "computador-de-senha" ? "Mac da sala" : c.nome)));
      await espera(`a lista ${esperados} no app aberto de novo`, `${naLista} === ${JSON.stringify(esperados)}`, 30);
      await tocaNoElemento(`[...document.querySelectorAll(".lista .linha")].find((b) => b.querySelector(".nome")?.innerText === "Mac da sala")`, "o computador renomeado");
      await espera(`o workspace ${WORKSPACE} do computador renomeado, com a senha guardada`,
        `${titulo("Mac da sala")} && [...document.querySelectorAll(".workspace")].some((w) => w.dataset.workspace === ${JSON.stringify(WORKSPACE)})`, 60);
      await daNome("");
      await espera("o nome dele de volta", titulo("computador-de-senha"));
      if (JSON.stringify(pareados()) !== JSON.stringify(antes)) throw new Error("o nome vazio não devolveu o computador como era");
      passo("o computador renomeado no celular mostra o nome novo na lista e no título, com o app aberto de novo, e entra como antes; vazio, volta o nome dele");
    } finally {
      parearSenha.kill();
    }
  } finally {
    inspecao.fecha();
  }
}

// ---- MODO=release: the screen as Android's accessibility reads it.

const desfaz = (v) =>
  v
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)))
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&");

/** Each node on the screen: its text, its class, the middle of it and whether it takes a tap. */
function nos(janelas = false) {
  const saida = adb("shell", "uiautomator", "dump", ...(janelas ? ["--windows"] : []), "/data/local/tmp/keep-tela.xml");
  if (!saida.includes("dumped")) throw new Error(saida.trim());
  const xml = adb("shell", "cat", "/data/local/tmp/keep-tela.xml");
  return [...xml.matchAll(/<node ([^>]*?)\/?>/g)].map((m) => {
    const a = Object.fromEntries([...m[1].matchAll(/([\w-]+)="([^"]*)"/g)].map(([, k, v]) => [k, desfaz(v)]));
    const [x1, y1, x2, y2] = (a.bounds?.match(/\d+/g) ?? [0, 0, 0, 0]).map(Number);
    return { texto: a.text || a["content-desc"] || "", classe: a.class ?? "", pacote: a.package ?? "", x: (x1 + x2) >> 1, y: (y1 + y2) >> 1, x1, x2, ativo: a.enabled === "true" };
  });
}

/** The "isn't responding" dialog a slow emulator's System UI puts over everything: its Wait button, if it is up. */
const esperaOSistema = (ns) =>
  ns.some((n) => /isn.t responding|não está respondendo/.test(n.texto)) &&
  ns.find((n) => n.classe.endsWith("Button") && /^(Wait|Aguardar)$/i.test(n.texto));

function dispensaOSistema() {
  try {
    const espera = esperaOSistema(nos());
    if (espera) tocaEm(espera);
  } catch {}
}

async function esperaTela(descricao, teste, segundos = 20) {
  let fim = Date.now() + segundos * 1000;
  let vistos = [];
  while (Date.now() < fim) {
    try {
      vistos = nos();
      // Waited out as a person would, and the time it took is not the app's.
      const espera = esperaOSistema(vistos);
      if (espera) {
        tocaEm(espera);
        fim = Date.now() + segundos * 1000;
      } else {
        const v = teste(vistos);
        if (v) return v;
      }
    } catch {}
    await dorme(500);
  }
  const textos = vistos.map((n) => n.classe === "android.widget.EditText" ? "[campo de texto]" : n.texto).filter(Boolean);
  throw new Error(`${segundos} s sem ${descricao}; a tela: ${JSON.stringify(textos).slice(0, 800)}`);
}
const tocaEm = (n) => adb("shell", "input", "tap", String(n.x), String(n.y));
const botaoNa = (texto) => (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && n.texto.includes(texto));
/** A node of the app tapped where two looks in a row find it: the keyboard coming or going moves the page, for
 *  seconds on a busy machine (tocaNoElemento, in the debug flow). */
async function tocaParado(descricao, teste, segundos = 20) {
  let n = await esperaTela(descricao, teste, segundos);
  for (let i = 0; i < 10; i++) {
    const m = await esperaTela(descricao, teste, segundos);
    if (m.x === n.x && m.y === n.y) break;
    n = m;
  }
  tocaEm(n);
}
/** A tab's screen, by its header's button: the one thing on it and on no list. */
const abaAberta = (ns) => ns.some((n) => n.texto === "Ações desta aba");

async function tocaNo(texto) {
  await tocaParado(`o botão “${texto}”`, botaoNa(texto));
}

async function digitaCodigo() {
  const campo = (ns) => ns.find((n) => n.classe === "android.widget.EditText");
  for (let tentativa = 0; tentativa < 2; tentativa++) {
    await tocaParado("o campo do código", campo);
    if (tentativa) {
      adb("shell", "input", "keycombination", "113", "29"); // Ctrl+A
      adb("shell", "input", "keyevent", "67"); // Delete
    }
    // A WebView under load may drop keys from consecutive long `input text` calls.
    try {
      for (const parte of CODIGO.match(/.{1,24}/g)) {
        adb("shell", "input", "text", `'${parte}'`);
        await dorme(160);
      }
    } catch {
      throw new Error("Android não recebeu as teclas do código de teste");
    }
    try {
      await esperaTela("o código inteiro no campo", (ns) => campo(ns)?.texto === CODIGO, 12);
      return;
    } catch (erro) {
      if (tentativa) throw erro;
    }
  }
}
const ehOWorkspace = (n) => n.texto.toLowerCase() === WORKSPACE.toLowerCase();

async function esperaArquivo(descricao, caminho, conteudo, segundos = 20) {
  const fim = Date.now() + segundos * 1000;
  while (Date.now() < fim) {
    try {
      if (readFileSync(caminho, "utf8").trim() === conteudo) return;
    } catch {}
    await dorme(300);
  }
  throw new Error(`${segundos} s sem ${descricao}`);
}

/** The file at `caminho` is, byte for byte, the one at `original`. */
async function esperaIgual(descricao, caminho, original, segundos = 30) {
  const quer = readFileSync(original);
  const fim = Date.now() + segundos * 1000;
  while (Date.now() < fim) {
    try {
      if (readFileSync(caminho).equals(quer)) return;
    } catch {}
    await dorme(300);
  }
  throw new Error(`${segundos} s sem ${descricao}`);
}

/** Android's file picker (DocumentsUI): the file named `nome`, where the picker opened or in Downloads. */
async function escolheNoSeletor(nome) {
  const oArquivo = (ns) => ns.find((n) => n.texto === nome);
  const raizes = (ns) => ns.find((n) => /^(Show roots|Mostrar raízes)$/.test(n.texto));
  const visto = await esperaTela("o seletor de arquivos do Android", (ns) => oArquivo(ns) ?? raizes(ns), 30);
  if (visto.texto === nome) {
    tocaEm(visto);
    return;
  }
  tocaEm(visto);
  tocaEm(await esperaTela("Downloads entre os lugares do seletor", (ns) => ns.find((n) => /^(Downloads|Transferências)$/.test(n.texto))));
  tocaEm(await esperaTela(`o arquivo ${nome} em Downloads`, oArquivo, 30));
}

/** The footer's accounts on a phone 360 px wide (pedido de 15/12/2026), with two logins of the GPT made up in the test's
 *  home, one with a long name: each account's line is one line, the name cut and the figures, the switch and the
 *  arrows whole; open, the account's switch stands by its week's bar, and its bin by its address; the bin asks first,
 *  "Cancelar" deletes nothing, and the yes takes the login off the test's computer. KEEP_E2E_CAPTURAS=<pasta> keeps
 *  the screen folded and open there. */
async function oRodapeEstreito() {
  const casa = process.env.KEEP_IA_HOME;
  const jwt = (o) => `e30.${Buffer.from(JSON.stringify(o)).toString("base64url")}.x`;
  const LONGO = "conta-de-teste-com-um-nome-bem-comprido@example.com";
  const login = (pasta, email, id) => {
    mkdirSync(pasta, { recursive: true });
    const acesso = jwt({ exp: Math.floor(Date.now() / 1000) + 86400, "https://api.openai.com/profile": { email },
      "https://api.openai.com/auth": { chatgpt_account_id: id, chatgpt_plan_type: "plus" } });
    writeFileSync(join(pasta, "auth.json"), JSON.stringify({ tokens: { access_token: acesso, account_id: id } }), { mode: 0o600 });
    return join(pasta, "auth.json");
  };
  const doLongo = login(join(casa, ".codex"), LONGO, "conta-teste-1");
  login(join(casa, ".codex-contas", "segunda"), "bia@example.com", "conta-teste-2");
  // Their last measure, as the computer keeps it (uso.json): the phone only reads it.
  const lidas = JSON.parse(execFileSync(KEEP, ["ia", "uso", "--cache", "--json"], { encoding: "utf8" })).linhas;
  const agora = Date.now() / 1000;
  const medida = (a, b) => ({ measuredAt: agora, problem: null, reading: { limitReached: false, windows: [
    { label: "5h", title: "Sessão (5h)", percent: a, resetsAt: agora + 3600 },
    { label: "7d", title: "Semana (7d)", percent: b, resetsAt: agora + 2 * 86400 }] } });
  mkdirSync(join(casa, ".keep-ia-estado"), { recursive: true });
  writeFileSync(join(casa, ".keep-ia-estado", "uso.json"), JSON.stringify({ contas: Object.fromEntries(
    lidas.map((l) => [`codex:${l.account.key}`, l.account.email === LONGO ? medida(2, 97) : medida(10, 40)])) }));
  const lugar = lidas.findIndex((l) => l.account.email === LONGO) + 1;
  if (lugar < 1) throw new Error(`a conta de nome longo não está no rodapé de lá: ${JSON.stringify(lidas.map((l) => l.account.email))}`);
  const rotulo = `IA·${lugar} · GPT`;
  const captura = (nome) => {
    if (process.env.KEEP_E2E_CAPTURAS) {
      writeFileSync(join(process.env.KEEP_E2E_CAPTURAS, nome), execFileSync(ADB, ["-s", SERIAL, "exec-out", "screencap", "-p"]));
    }
  };
  // 945 px at the emulator's 420 dpi: 360 px of page.
  adb("shell", "wm", "size", "945x2400");
  try {
    const nome = (ns) => ns.find((n) => n.texto === `${lugar} · conta-de-teste-com-um-nome-bem-comprido`);
    // The figures by their label, or else (a WebView that names no span) the first of them nearest the name.
    const perto = (ns, texto, de) => ns.filter((n) => n.texto === texto).sort((a, b) => Math.abs(a.y - de.y) - Math.abs(b.y - de.y))[0];
    const numeros = (ns) => ns.find((n) => n.texto.startsWith(`${rotulo} 2% · 97%`)) ?? (nome(ns) && perto(ns, "2%", nome(ns)));
    const chave = (ns) => ns.find((n) => n.texto === `${rotulo} ligada`);
    const seta = (ns) => ns.find((n) => n.texto === `${lugar === 1 ? "Descer" : "Subir"} ${rotulo}`);
    const lixeira = (ns) => ns.find((n) => n.texto === `Excluir ${rotulo}`);
    const naLinha = (ns, ...nos) => nos.every((n) => n && Math.abs(n.y - nos[0].y) <= 12);
    // Down to the footer, under the list.
    let ns = [];
    for (let i = 0; i < 8; i++) {
      ns = await esperaTela("a lista", (v) => v.some(ehOWorkspace) || nome(v) ? v : null, 30);
      if (nome(ns) && chave(ns) && seta(ns)) break;
      adb("shell", "input", "swipe", "470", "1900", "470", "700", "300");
      await dorme(800);
    }
    ns = await esperaTela("a conta de nome longo no rodapé, numa linha", (v) => naLinha(v, nome(v), numeros(v), chave(v), seta(v)) ? v : null, 40);
    const n = nome(ns);
    if (!(n.x2 <= numeros(ns).x1 + 2)) throw new Error(`o nome passa por cima dos números: ${n.x1}-${n.x2} e ${numeros(ns).x1}`);
    if (lixeira(ns)) throw new Error("a lixeira aparece com a conta fechada");
    captura("rodape-fechado-360.png");
    passo(`fechada, a conta de nome longo fica numa linha de 360 px: o nome cortado (${n.x2 - n.x1} px), e os números, a chave e a seta inteiros; sem lixeira`);

    await tocaNo("Consumo de IA");
    const email = (v) => v.find((x) => x.texto === LONGO);
    // The week's bar by its meter's label, or else the first "7d" under the address.
    const semana = (v) => v.find((x) => x.texto.startsWith(`${rotulo} 7d 97%`)) ??
      (email(v) && v.filter((x) => x.texto === "7d" && x.y > email(v).y).sort((a, b) => a.y - b.y)[0]);
    ns = await esperaTela("a conta aberta, com a chave na barra da semana e a lixeira ao lado do e-mail", (v) =>
      naLinha(v, chave(v), semana(v)) && naLinha(v, lixeira(v), email(v)) && naLinha(v, nome(v), numeros(v), seta(v)) ? v : null, 20);
    if (Math.abs(chave(ns).y - nome(ns).y) <= 12) throw new Error("aberta, a chave ficou na linha do nome");
    captura("rodape-aberto-360.png");
    passo("aberta, a chave da conta fica ao lado da barra da semana, a lixeira ao lado do e-mail, e a linha do nome segue uma só");

    tocaEm(lixeira(ns));
    const pergunta = (v) => v.find((x) => x.texto.startsWith("Excluir a") && x.texto.includes("GPT") && x.texto.includes(LONGO));
    await esperaTela("a pergunta do núcleo antes de excluir", (v) => pergunta(v) && botaoNa("Excluir Conta")(v) && botaoNa("Cancelar")(v), 30);
    await tocaNo("Cancelar");
    await esperaTela("a pergunta fechada", (v) => !pergunta(v) && lixeira(v), 20);
    if (!existsSync(doLongo)) throw new Error("o Cancelar excluiu a conta");
    tocaEm(await esperaTela("a lixeira de novo", lixeira));
    await esperaTela("a pergunta de novo", (v) => pergunta(v) && botaoNa("Excluir Conta")(v), 30);
    await tocaNo("Excluir Conta");
    await esperaTela("a conta fora do rodapé", (v) => !nome(v) && v.some((x) => x.texto.includes("saiu do Keep")), 60);
    if (existsSync(doLongo)) throw new Error("a conta saiu do rodapé, mas o login dela ficou no computador");
    passo("a lixeira pergunta com o texto do núcleo; Cancelar não exclui, e o sim tira o login do computador e a conta do rodapé");
    await tocaNo("Consumo de IA");
  } finally {
    adb("shell", "wm", "size", "reset");
  }
}

async function pelaAcessibilidade() {
  console.log("==> parear");
  // The first screen of an app just installed, on an emulator short of memory, can take a minute to be read.
  tocaEm(await esperaTela("a tela inicial do app", botaoNa("Parear um computador"), 90));
  await esperaProtecao("a tela do código", true);
  passo("a tela do código não sai em captura");
  await abreEFechaOLeitor(tocaNo);
  await aFonteMuda(() => esperaTela("a tela de pareamento depois da fonte", botaoNa("Escanear o QR")));
  await digitaCodigo();
  await tocaNo("Continuar");
  await esperaTela("a impressão digital do computador", (ns) =>
    ns.map((n) => n.texto).join("").replace(/\s+/g, "").includes(IMPRESSAO),
  );
  passo(`a impressão digital mostrada é a do computador: ${IMPRESSAO}`);
  await tocaNo("É a mesma: parear");
  const titulo = await esperaTela(`o workspace ${WORKSPACE}`, (ns) => ns.find(ehOWorkspace), 60);
  await esperaProtecao("a lista", false);
  passo("pareado (a chave do Keystore assinou); a lista mostra o workspace do teste, e a tela volta a sair em captura");

  console.log("==> o rodapé num celular estreito");
  await oRodapeEstreito();

  console.log("==> as duas esperas, respondidas pela lista");
  await asDuasEsperas();
  // KEEP_E2E_SO=espera: only this far.
  if (process.env.KEEP_E2E_SO === "espera") return;

  console.log("==> a aba");
  const aba = nos().find((n) => n.classe.endsWith("Button") && n.ativo && n.y > titulo.y && !/^(Atualiza|Esquecer|Toque)/.test(n.texto));
  if (!aba) throw new Error("a aba do workspace do teste não está na lista");
  tocaEm(aba);
  await esperaTela(
    "a aba aberta",
    (ns) => abaAberta(ns) && !ns.some((n) => /^(Abrindo a aba|Sem conexão)/.test(n.texto)),
    60,
  );
  // The page focuses the terminal once the tab is attached, and Android's keyboard comes up for it: on a slow
  // emulator that takes seconds, and keys typed before go nowhere. It is waited for, not required.
  for (let i = 0; i < 50 && !adb("shell", "dumpsys", "input_method").includes("mInputShown=true"); i++) await dorme(300);
  await dorme(500);
  adb("shell", "input", "text", `'echo%sok-$((6*7))>${MARCA}'`);
  adb("shell", "input", "keyevent", "66");
  await esperaArquivo("o arquivo escrito pela aba", MARCA, "ok-42");
  passo("o que se digita pelo teclado do Android roda lá: a aba escreveu ok-42");

  console.log("==> a caixa de texto numa aba do Claude");
  await aCaixaDaIa(async () => {
    // Opened again, the app starts on its computers.
    await tocaNo("computador-de-teste");
    // The tab named by the Claude in it now.
    tocaEm(await esperaTela(`a aba do Claude no workspace ${WORKSPACE} de novo`, (ns) => ns.find(ehOWorkspace) &&
      ns.find((n) => n.classe.endsWith("Button") && n.ativo && /Claude Code|conversa-e2e/.test(n.texto) && !n.texto.startsWith("Ações")), 60));
    await esperaTela("a aba aberta de novo", (ns) => abaAberta(ns) && !ns.some((n) => /^(Abrindo a aba|Sem conexão)/.test(n.texto)), 60);
  });
  // KEEP_E2E_SO=caixa: only this far, for the box alone.
  if (process.env.KEEP_E2E_SO === "caixa") return;

  console.log("==> a barra de teclas");
  // Ctrl from the bar and c from Android's keyboard stop the sleep at once; the bar's left arrow puts the x before
  // the 1. Either missing, the file is not what it should be in time.
  adb("shell", "input", "text", "'sleep%s30'");
  adb("shell", "input", "keyevent", "66");
  await dorme(1000);
  await tocaNo("Ctrl");
  adb("shell", "input", "text", "c");
  adb("shell", "input", "text", `'>${MARCA}%secho%sbarra-1'`);
  await tocaNo("←");
  adb("shell", "input", "text", "x");
  adb("shell", "input", "keyevent", "66");
  await esperaArquivo("o arquivo da barra", MARCA, "barra-x1", 15);
  passo("Ctrl e c pararam o sleep, e a seta da barra editou a linha: a aba escreveu barra-x1");
  passo(`o teclado entrega cada tecla, sem sugestões nem palavras compostas (inputType 0x${semSugestoes()})`);

  await esperaTela("o clipe no começo da barra", (ns) => ns.some((n) => n.texto === "Anexar arquivo" && n.ativo));
  passo("o clipe está no começo da barra, sem abrir o Compor");

  console.log("==> a caixa de composição");
  // The last key of the bar, which rolls to the side.
  const ctrl = await esperaTela("a barra de teclas", (ns) => ns.find((n) => n.texto === "Ctrl"));
  for (let i = 0; i < 3; i++) adb("shell", "input", "swipe", "900", String(ctrl.y), "200", String(ctrl.y), "200");
  await tocaNo("Compor");
  await esperaTela("a caixa de composição", botaoNa("Anexar arquivos"));
  for (let i = 0; i < 50 && !adb("shell", "dumpsys", "input_method").includes("mInputShown=true"); i++) await dorme(300);
  adb("shell", "input", "text", `'echo%scomposto-$((6*7))>${MARCA}'`);
  await esperaTela("o texto na caixa", (ns) => ns.some((n) => n.classe === "android.widget.EditText" && n.texto.includes(MARCA)));
  await tocaNo("Enviar");
  await esperaArquivo("o arquivo escrito pelo que a caixa mandou", MARCA, "composto-42");
  await esperaTela("a caixa fechada", (ns) => !ns.some((n) => n.texto === "Anexar arquivos"));
  passo("Compor abre a caixa, e Enviar manda à aba o que se escreveu nela: a aba escreveu composto-42");

  console.log("==> o Enter e o Enviar numa aba de IA");
  await oEnterNaIa();

  console.log("==> a pergunta da IA");
  await rodaAPergunta();
  const no = (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && n.texto === "No");
  await esperaTela("a opção No sobre a barra", (ns) => ns.some((n) => n.texto === "Yes") && no(ns), 30);
  // A question drawn a moment ago takes no tap (the second of a double tap, meant for the one before): read first.
  await dorme(1000);
  await tocaParado("a opção No sobre a barra", no);
  await esperaArquivo("o que a pergunta recebeu", `${MARCA}.pergunta`, "escolheu:^[[B");
  await esperaTela("as opções fora, com a pergunta respondida", (ns) => !no(ns));
  passo("a pergunta no pé da aba vira botões sobre a barra, e No leva o ponteiro uma opção abaixo e aperta Enter: ^[[B");

  console.log("==> a gaveta");
  await tocaNo("Mostrar o painel de abas");
  await esperaTela("a gaveta com o workspace", (ns) => ns.some(ehOWorkspace) && botaoNa("Fechar o painel de abas")(ns));
  const dobravel = (ns) => ns.find((n) => ehOWorkspace(n) && n.classe.endsWith("Button") && n.ativo);
  const abaVisivel = (ns) => ns.some((n) => n.classe.endsWith("Button") && n.texto === aba.texto);
  await tocaParado("recolher o workspace", dobravel);
  await esperaTela("a gaveta sem a aba recolhida", (ns) => dobravel(ns) && !abaVisivel(ns));
  await tocaNo("Fechar o painel de abas");
  await tocaNo("Mostrar o painel de abas");
  await esperaTela("o workspace ainda recolhido", (ns) => dobravel(ns) && !abaVisivel(ns));
  await tocaParado("expandir o workspace", dobravel);
  await esperaTela("a aba reaparecer no workspace", abaVisivel);
  await tocaNo("Fechar o painel de abas");
  await esperaTela("a aba em tela cheia outra vez", botaoNa("Mostrar o painel de abas"));
  passo("no APK assinado, a gaveta manteve o workspace recolhido entre aberturas e a aba voltou à tela cheia");

  console.log("==> voltar e backup");
  await voltar();
  await esperaTela("a lista de novo", (ns) => ns.some(ehOWorkspace));
  passo("o voltar do Android sai da aba para a lista, sem fechar o app");
  semBackup();

  console.log("==> a fonte do Android");
  await aFonteMuda(() => esperaTela("a lista depois da fonte", (ns) => ns.some(ehOWorkspace)));

  console.log("==> a aba geral no APK assinado");
  const idGeral = criaGeral();
  // Blocked ends with the command that said it (keepd's STATE_QUIET_MS): said by one that keeps running, as a script.
  execFileSync(KEEP, ["enviar", WORKSPACE, idGeral, "--texto",
    `${KEEP} estado "estado do roteiro" --nivel bloqueado --workspace ${WORKSPACE} --aba ${idGeral} && sleep 900`,
    "--tecla", "enter"]);
  const geral = (ns) => ns.find((n) => n.ativo && n.classe.endsWith("Button") &&
    n.texto.toLowerCase().startsWith(WORKSPACE.toLowerCase()) && n.texto.includes("espera você"));
  const semDuplicata = (ns) => geral(ns) && abaVisivel(ns) && !ns.some((n) => n.texto.includes("Geral de teste"));
  await esperaTela("o cabeçalho com a espera da geral, sem a duplicata", semDuplicata, 45);
  await tocaNo("Recolher as abas de " + WORKSPACE);
  await esperaTela("só o cabeçalho, ainda marcando a espera", (ns) => geral(ns) && !abaVisivel(ns));
  await tocaNo("Mostrar as abas de " + WORKSPACE);
  await esperaTela("a aba secundária de volta", semDuplicata);
  await tocaParado("o título que abre a aba geral", geral);
  await esperaTela("a aba geral anexada", (ns) => botaoNa("Mostrar o painel de abas")(ns) &&
    !ns.some((n) => /^(Abrindo a aba|Sem conexão)/.test(n.texto)));
  const anexadas = JSON.parse(execFileSync(KEEP, ["ls", "--json"], { encoding: "utf8" })).abas;
  if (!anexadas.some((a) => a.workspace === WORKSPACE && a.aba === Number(idGeral) && a.clientes)) {
    throw new Error("o cabeçalho não abriu a aba geral indicada pelo host");
  }
  await voltar();
  await esperaTela("a lista depois da geral", semDuplicata);
  passo("cabeçalho e seta são ações separadas e o Keep abriu a aba geral do servidor");

  console.log("==> os avisos das abas");
  const chave = (ns) => ns.find((n) => n.ativo && n.texto.includes("Avisos das abas") && !n.texto.includes("ligados"));
  await voltar();
  await ligaOsAvisos(async () => tocaEm(await esperaTela("a chave dos avisos", chave)));
  await oAvisoAbreAAba(async () => {
    await esperaTela("a aba aberta pela notificação", (ns) => abaAberta(ns) && ns.some((n) => n.texto === WORKSPACE), 30);
  });
  await tiradoDosRecentes();
  // The switch's state does not reach uiautomator (the WebView gives it as a state description, not as checked): what
  // the switch does says it. Tapped, it turns them off, so it was on.
  tocaEm(await esperaTela("a chave dos avisos no app aberto de novo", chave, 30));
  await esperaServico("desligados os avisos", false);
  passo("aberto de novo, os avisos voltaram sozinhos, com a chave ligada: tocada, ela os desliga, e o serviço para");

  console.log("==> o APK assinado");
  const pid = adb("shell", "pidof", PACOTE).trim();
  const flags = pacote();
  if (flags.includes("DEBUGGABLE")) throw new Error(`o APK é de depuração: ${flags}`);
  // Nothing in the APK turns the WebView's inspector on: Wry calls setWebContentsDebuggingEnabled only when built for
  // debugging, and nothing else in the app calls it.
  const chamadas = execFileSync("sh", ["-c", 'unzip -p "$1" "lib/*" "classes*.dex" | grep -a -c setWebContentsDebuggingEnabled || true', "sh", APK], { encoding: "utf8" }).trim();
  if (chamadas !== "0") throw new Error("o APK liga o inspetor da WebView (setWebContentsDebuggingEnabled)");
  // On a userdebug or eng image, such as the emulator's, the WebView opens every app's inspector and won't close it
  // (Chromium, SharedStatics.setWebContentsDebuggingEnabled): there the socket says nothing about the APK.
  if (adb("shell", "getprop", "ro.debuggable").trim() === "1") {
    passo("sem depuração, e nada no APK liga o inspetor da WebView (nesta imagem userdebug, a WebView o abre para todos)");
  } else {
    if (adb("shell", "cat", "/proc/net/unix").includes(`webview_devtools_remote_${pid}`)) throw new Error("a WebView abre o inspetor");
    passo("sem depuração e sem o inspetor da WebView");
  }
}

try {
  if (MODO === "release") await pelaAcessibilidade();
  else await pelaPagina();
} catch (e) {
  // What the emulator showed when it failed, for whoever reads the failure (KEEP_E2E_TELA, a PNG's path).
  if (process.env.KEEP_E2E_TELA) {
    try {
      writeFileSync(process.env.KEEP_E2E_TELA, execFileSync(ADB, ["-s", SERIAL, "exec-out", "screencap", "-p"]));
      console.log(`    a tela na falha: ${process.env.KEEP_E2E_TELA}`);
    } catch {}
  }
  throw e;
}
console.log(`OK: o app pelo emulador (${MODO})`);
