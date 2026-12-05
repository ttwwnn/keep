// The Android app driven as a person would drive it (tools/android-e2e.sh gives the emulator, the code `keep host
// parear` showed, the fingerprint, the workspace and a file of the test's): taps on what the person sees, the keys
// through the WebView's input and through Android's, and what the screen shows read back.
//
// MODO=debug drives the page through the WebView's inspector. MODO=release, for the signed APK, which has none,
// reads the screen as Android's accessibility reads it; xterm.js keeps its rows out of that, so what is typed there
// shows by what it does on the computer: a file written by the tab.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const { ADB, SERIAL, CODIGO, IMPRESSAO, WORKSPACE, MARCA, MODO = "debug" } = process.env;
const PACOTE = "br.ttwwnn.keep";
const adb = (...args) => execFileSync(ADB, ["-s", SERIAL, ...args], { encoding: "utf8" });
const dorme = (ms) => new Promise((ok) => setTimeout(ok, ms));
const passo = (texto) => console.log(`    ${texto}`);

/** Whether the app's window is kept from captures: FLAG_SECURE, as the window manager says it. */
function protegida() {
  const janelas = adb("shell", "dumpsys", "window", "windows");
  const blocos = janelas.split(/\n(?=  Window #)/).filter((b) => b.includes(`${PACOTE}/`));
  return blocos.some((b) => /fl=[^\n]*\bSECURE\b/.test(b));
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

/** The QR reader opens over the app, with the camera allowed, and closed with back hands the code screen back. */
async function abreEFechaOLeitor(toca) {
  adb("shell", "pm", "grant", PACOTE, "android.permission.CAMERA");
  await toca("Escanear o QR");
  await esperaFrente("o leitor de QR", "CaptureActivity");
  await dorme(1000);
  adb("shell", "input", "keyevent", "4");
  await esperaFrente("a volta do leitor", "MainActivity");
  passo("o leitor de QR abre por cima do app e, fechado, devolve a tela do código");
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
  adb("forward", "tcp:9333", `localabstract:webview_devtools_remote_${pid}`);
  let pagina;
  for (let i = 0; i < 60 && !pagina; i++) {
    try {
      const paginas = await (await fetch("http://127.0.0.1:9333/json")).json();
      pagina = paginas.find((p) => p.type === "page" && p.webSocketDebuggerUrl);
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
  const { manda, fecha } = await inspetor();

  async function avalia(expressao) {
    const r = await manda("Runtime.evaluate", { expression: expressao, awaitPromise: true, returnByValue: true });
    if (r.result?.exceptionDetails) throw new Error(`${expressao}: ${JSON.stringify(r.result.exceptionDetails)}`);
    return r.result?.result?.value;
  }

  async function espera(descricao, expressao, segundos = 20) {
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
  const toca = async (texto) => {
    await espera(`o botão “${texto}”`, `!!${botao(texto)}`);
    await avalia(`${botao(texto)}.click()`);
  };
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

  // The drops and the comebacks, as the bar over the terminal said them: noted by the page as they happen.
  const anotaAvisos = `
    window.__avisos = [];
    new MutationObserver(() => {
      const a = document.querySelector(".aviso")?.innerText ?? "";
      if (window.__avisos[window.__avisos.length - 1] !== a) window.__avisos.push(a);
    }).observe(document.body, { subtree: true, childList: true, characterData: true });
    true`;

  try {
    console.log("==> parear");
    await toca("Parear um computador");
    await esperaProtecao("a tela do código", true);
    passo("a tela do código não sai em captura");
    await abreEFechaOLeitor(toca);
    if (await avalia(`document.querySelector(".erro")?.innerText ?? ""`)) throw new Error("fechar o leitor deu erro na página");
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

    console.log("==> a aba");
    await avalia(`[...document.querySelectorAll(".workspace")].find((s) => s.querySelector("h2").innerText.toLowerCase() === ${JSON.stringify(WORKSPACE)}.toLowerCase()).querySelector("button.linha").click()`);
    await espera("o terminal", `!!document.querySelector(".xterm-rows") && !document.querySelector(".aviso")`, 60);
    await avalia(anotaAvisos);
    await digita("echo marca-$((40+2))");
    await espera("a saída do comando", `document.querySelector(".xterm-rows").innerText.includes("marca-42")`);
    passo("o que se digita pela WebView roda lá: marca-42");
    adb("shell", "input", "text", "'echo%sadb-$((5*5))'");
    adb("shell", "input", "keyevent", "66");
    await espera("a saída do teclado do Android", `document.querySelector(".xterm-rows").innerText.includes("adb-25")`);
    passo("o que se digita pelo teclado do Android também: adb-25");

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
    await avalia("window.__avisos = []");
    adb("shell", "cmd", "connectivity", "airplane-mode", "enable");
    await espera("o aviso sem rede", `(document.querySelector(".aviso")?.innerText ?? "").startsWith("Sem conexão")`, 60);
    await dorme(5000);
    if ((await aviso()) === "") throw new Error("sem rede nenhuma, a aba disse que estava conectada");
    passo(`sem rede nenhuma: ${await aviso()}`);
    adb("shell", "cmd", "connectivity", "airplane-mode", "disable");
    await espera("a volta da rede", `!document.querySelector(".aviso")`, 90);
    const depois = await tela();
    if (!depois.includes("marca-42") || !depois.includes("adb-25")) throw new Error(`a tela não voltou como era: ${depois}`);
    passo("de volta, com a tela como era");
    await digita("echo volta-$((6*7))");
    await espera("a saída depois da volta", `document.querySelector(".xterm-rows").innerText.includes("volta-42")`);
    passo("e o teclado de novo: volta-42");

    console.log("==> voltar e backup");
    adb("shell", "input", "keyevent", "4");
    await espera("a lista de novo", `!document.querySelector(".xterm-rows") && !!document.querySelector(".workspace")`);
    passo("o voltar do Android sai da aba para a lista, sem fechar o app");
    semBackup();
  } finally {
    fecha();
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
function nos() {
  const saida = adb("shell", "uiautomator", "dump", "/data/local/tmp/keep-tela.xml");
  if (!saida.includes("dumped")) throw new Error(saida.trim());
  const xml = adb("shell", "cat", "/data/local/tmp/keep-tela.xml");
  return [...xml.matchAll(/<node ([^>]*?)\/?>/g)].map((m) => {
    const a = Object.fromEntries([...m[1].matchAll(/([\w-]+)="([^"]*)"/g)].map(([, k, v]) => [k, desfaz(v)]));
    const [x1, y1, x2, y2] = (a.bounds?.match(/\d+/g) ?? [0, 0, 0, 0]).map(Number);
    return { texto: a.text || a["content-desc"] || "", classe: a.class ?? "", x: (x1 + x2) >> 1, y: (y1 + y2) >> 1, ativo: a.enabled === "true" };
  });
}

async function esperaTela(descricao, teste, segundos = 20) {
  const fim = Date.now() + segundos * 1000;
  let vistos = [];
  while (Date.now() < fim) {
    try {
      vistos = nos();
      const v = teste(vistos);
      if (v) return v;
    } catch {}
    await dorme(500);
  }
  throw new Error(`${segundos} s sem ${descricao}; a tela: ${JSON.stringify(vistos.map((n) => n.texto).filter(Boolean)).slice(0, 800)}`);
}
const tocaEm = (n) => adb("shell", "input", "tap", String(n.x), String(n.y));
const botaoNa = (texto) => (ns) => ns.find((n) => n.classe.endsWith("Button") && n.ativo && n.texto.includes(texto));
async function tocaNo(texto) {
  tocaEm(await esperaTela(`o botão “${texto}”`, botaoNa(texto)));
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

async function pelaAcessibilidade() {
  console.log("==> parear");
  await tocaNo("Parear um computador");
  await esperaProtecao("a tela do código", true);
  passo("a tela do código não sai em captura");
  await abreEFechaOLeitor(tocaNo);
  tocaEm(await esperaTela("o campo do código", (ns) => ns.find((n) => n.classe === "android.widget.EditText")));
  // The code has only letters, digits, `-._~/:@?&=,` and `%` with two hex digits: no `%s`, which `input text`
  // types as a space.
  adb("shell", "input", "text", `'${CODIGO}'`);
  await tocaNo("Continuar");
  await esperaTela("a impressão digital do computador", (ns) =>
    ns.map((n) => n.texto).join("").replace(/\s+/g, "").includes(IMPRESSAO),
  );
  passo(`a impressão digital mostrada é a do computador: ${IMPRESSAO}`);
  await tocaNo("É a mesma: parear");
  const titulo = await esperaTela(`o workspace ${WORKSPACE}`, (ns) => ns.find(ehOWorkspace), 60);
  await esperaProtecao("a lista", false);
  passo("pareado (a chave do Keystore assinou); a lista mostra o workspace do teste, e a tela volta a sair em captura");

  console.log("==> a aba");
  const aba = nos().find((n) => n.classe.endsWith("Button") && n.ativo && n.y > titulo.y && !/^(Atualiza|Esquecer|Toque)/.test(n.texto));
  if (!aba) throw new Error("a aba do workspace do teste não está na lista");
  tocaEm(aba);
  await esperaTela(
    "a aba aberta",
    (ns) => ns.some((n) => n.texto.includes(`${WORKSPACE} · `)) && !ns.some((n) => /^(Abrindo a aba|Sem conexão)/.test(n.texto)),
    60,
  );
  await dorme(1000);
  adb("shell", "input", "text", `'echo%sok-$((6*7))>${MARCA}'`);
  adb("shell", "input", "keyevent", "66");
  await esperaArquivo("o arquivo escrito pela aba", MARCA, "ok-42");
  passo("o que se digita pelo teclado do Android roda lá: a aba escreveu ok-42");

  console.log("==> voltar e backup");
  adb("shell", "input", "keyevent", "4");
  await esperaTela("a lista de novo", (ns) => ns.some(ehOWorkspace));
  passo("o voltar do Android sai da aba para a lista, sem fechar o app");
  semBackup();

  console.log("==> o APK assinado");
  const pid = adb("shell", "pidof", PACOTE).trim();
  const flags = pacote();
  if (flags.includes("DEBUGGABLE")) throw new Error(`o APK é de depuração: ${flags}`);
  if (adb("shell", "cat", "/proc/net/unix").includes(`webview_devtools_remote_${pid}`)) throw new Error("a WebView abre o inspetor");
  passo("sem depuração e sem o inspetor da WebView");
}

if (MODO === "release") await pelaAcessibilidade();
else await pelaPagina();
console.log(`OK: o app pelo emulador (${MODO})`);
