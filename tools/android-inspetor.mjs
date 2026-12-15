// The page of the app on the emulator, through its WebView's inspector, for tools/android-e2e-controle.mjs and
// tools/android-e2e-tailscale.mjs (`adb`: runs adb on that emulator and gives what it printed).

const dorme = (ms) => new Promise((ok) => setTimeout(ok, ms));

export async function inspetor(adb, PACOTE) {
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
  // The page up, with Tauri's bridge in it: the inspector may come before it.
  for (let i = 0; !(await avalia(`typeof window.__TAURI_INTERNALS__?.invoke === "function"`).catch(() => false)); i++) {
    if (i >= 120) throw new Error("a página do app não carregou");
    await dorme(500);
  }
  /** A command of the app (src-tauri/src/lib.rs), as the page calls it. */
  const invoca = (comando, args = {}) =>
    avalia(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(comando)}, ${JSON.stringify(args)})`);
  return { avalia, invoca, fecha: () => ws.close() };
}
