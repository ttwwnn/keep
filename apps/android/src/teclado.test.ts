import type { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";
import { espelhaOTeclado, mudanca, trocaDoEnter } from "./teclado";

/** xterm.js's field inside the terminal, and the line the program in the tab has, fed by what the terminal sends: a
 *  DEL takes the last letter, the rest goes at the end. Each call of the keyboard's is what Chromium 124 hands the page
 *  for it (read on the emulator, from a keyboard of the test's own calling Android's InputConnection). */
function montado() {
  const campo = { value: "" };
  const caixa = new EventTarget();
  const enviados: string[] = [];
  let linha = "";
  let naTecla = (_: { key: string }) => {};
  const manda = (dados: string) => {
    enviados.push(dados);
    for (const c of dados.split(/(\x7f)/)) {
      linha = c === "\x7f" ? Array.from(new Intl.Segmenter().segment(linha), (s) => s.segment).slice(0, -1).join("") : linha + c;
    }
  };
  const term = {
    element: caixa,
    textarea: campo,
    modes: { mouseTrackingMode: "none" },
    input: manda,
    onKey: (f: typeof naTecla) => (naTecla = f),
  };
  const esquece = espelhaOTeclado(term as unknown as Terminal);
  /** What reached xterm.js's own listeners, on the field: of the keyboard's events, none. */
  const doXterm: string[] = [];
  const evento = (tipo: string, keyCode?: number) => {
    const e = Object.assign(new Event(tipo, { bubbles: true, cancelable: true }), { keyCode });
    caixa.dispatchEvent(e);
    if (!e.cancelBubble) doXterm.push(`${tipo}${keyCode ?? ""}`);
    return e;
  };
  const muda = (novo: string) => {
    evento("beforeinput");
    campo.value = novo;
    evento("input");
  };
  return {
    campo, enviados, doXterm, term, esquece,
    linha: () => linha,
    evento,
    /** commitText over `[de, ate)`, or at the end. */
    poe(texto: string, de = campo.value.length, ate = campo.value.length) {
      evento("keydown", 229);
      muda(campo.value.slice(0, de) + texto + campo.value.slice(ate));
      evento("keyup", 229);
    },
    /** setComposingRegion over `[de, ate)`, which changes nothing, then setComposingText or commitText over it. */
    recompoe(texto: string, de: number, ate: number) {
      evento("compositionstart");
      evento("compositionupdate");
      evento("keydown", 229);
      evento("compositionupdate");
      muda(campo.value.slice(0, de) + texto + campo.value.slice(ate));
      evento("compositionend");
      evento("keyup", 229);
    },
    /** A key of a keyboard plugged in that xterm.js sends at its keypress, which Chromium then writes in the field. */
    fisica(c: string) {
      evento("keydown", c.charCodeAt(0));
      naTecla({ key: c });
      manda(c);
      if (!evento("keypress", c.charCodeAt(0)).defaultPrevented) muda(campo.value + c);
    },
    /** A key xterm.js sends itself. */
    tecla(key: string) {
      evento("keydown", key.charCodeAt(0));
      if (key === "\r") campo.value = "";
      naTecla({ key });
      manda(key);
    },
  };
}

describe("o teclado do Android no terminal", () => {
  it("a sugestão no fim da palavra troca a palavra, apagada e escrita ou composta de novo", () => {
    const t = montado();
    for (const c of "echo oi helo") t.poe(c);
    t.poe("", 8, 12);
    t.poe("hello ");
    expect(t.linha()).toBe("echo oi hello ");
    for (const c of "wrold") t.poe(c);
    t.recompoe("world", 14, 19);
    t.poe(" ");
    expect(t.linha()).toBe("echo oi hello world ");
    expect(t.linha()).toBe(t.campo.value);
  });

  it("no meio da palavra, com texto depois dela", () => {
    const t = montado();
    t.poe("oi helo mundo");
    t.recompoe("hello", 3, 7);
    expect(t.linha()).toBe("oi hello mundo");
    t.poe("bom", 0, 2);
    expect(t.linha()).toBe("bom hello mundo");
  });

  it("com acento, do mesmo tamanho e menor", () => {
    const t = montado();
    t.poe("voce nao esta");
    t.recompoe("você", 0, 4);
    t.recompoe("não", 5, 8);
    t.recompoe("está", 9, 13);
    t.poe(" ");
    expect(t.linha()).toBe("você não está ");
    t.recompoe("tá", 9, 13);
    expect(t.linha()).toBe("você não tá ");
  });

  it("um emoji de vários caracteres sai inteiro com um DEL só", () => {
    const t = montado();
    t.poe("oi ❤️ 👨‍👩‍👧");
    t.recompoe("👍🏽", 6, 14);
    expect(t.enviados.at(-1)).toBe("\x7f👍🏽");
    expect(t.linha()).toBe("oi ❤️ 👍🏽");
  });

  it("a composição sem fim chega letra a letra, e o xterm.js não a vê", () => {
    const t = montado();
    t.poe("oi ");
    t.recompoe("m", 3, 3);
    t.recompoe("mu", 3, 4);
    t.recompoe("mundo", 3, 5);
    expect(t.linha()).toBe("oi mundo");
    expect(t.doXterm.filter((e) => !/^(beforeinput|keyup229)$/.test(e))).toEqual([]);
  });

  it("depois do Backspace que o xterm.js manda, a sugestão troca só o que a aba tem", () => {
    const t = montado();
    t.poe("oi helop");
    t.tecla("\x7f");
    expect(t.campo.value).toBe("oi helo");
    t.poe("", 3, 7);
    t.poe("hello ");
    expect(t.linha()).toBe("oi hello ");
  });

  it("a tecla de um teclado ligado ao celular vai uma vez só", () => {
    const t = montado();
    t.poe("oi");
    for (const c of " A ") t.fisica(c);
    expect(t.linha()).toBe("oi A ");
    t.poe("b");
    expect(t.linha()).toBe("oi A b");
  });

  it("depois de mover o cursor, o teclado não tem mais o que trocar", () => {
    const t = montado();
    t.poe("oi helo");
    t.tecla("\x1b[D");
    expect(t.campo.value).toBe("");
    // The bar's keys, by the function the terminal calls.
    t.poe("xis");
    t.esquece();
    expect(t.campo.value).toBe("");
    t.poe("a");
    expect(t.enviados.at(-1)).toBe("a");
    // A tap is the program's to read only with its mouse on.
    t.evento("mousedown");
    expect(t.campo.value).toBe("a");
    t.term.modes.mouseTrackingMode = "any";
    t.evento("mousedown");
    expect(t.campo.value).toBe("");
  });

  it("escolhido o que se digita, o Backspace de um teclado o tira da aba inteiro, e o xterm.js não manda o dele", () => {
    const t = montado();
    t.poe("echo apagar-isto");
    // A long press chose all of it in the field (terminal.tsx).
    Object.assign(t.campo, { selectionStart: 0, selectionEnd: t.campo.value.length });
    t.evento("keydown", 8);
    expect(t.linha()).toBe("");
    expect(t.campo.value).toBe("");
    expect(t.doXterm).not.toContain("keydown8");
    // Over a part, only that part.
    t.poe("echo oi mundo");
    Object.assign(t.campo, { selectionStart: 5, selectionEnd: 8 });
    t.evento("keydown", 46);
    expect(t.linha()).toBe("echo mundo");
    // Nothing chosen, the key is xterm.js's.
    Object.assign(t.campo, { selectionStart: 10, selectionEnd: 10 });
    t.evento("keydown", 8);
    expect(t.doXterm.at(-1)).toBe("keydown8");
  });

  it("logo após o Enter, a sugestão vale só para a mensagem nova", () => {
    const t = montado();
    t.poe("primeira mensagem");
    t.tecla("\r");
    t.poe("segnda");
    t.recompoe("segunda", 0, 6);
    expect(t.linha()).toBe("primeira mensagem\rsegunda");
  });
});

describe("a mudança do texto", () => {
  it("é o que sobra depois do começo comum", () => {
    expect(mudanca("abc", "abcd")).toEqual({ apaga: 0, poe: "d" });
    expect(mudanca("abc", "ab")).toEqual({ apaga: 1, poe: "" });
    expect(mudanca("oi helo", "oi hello ")).toEqual({ apaga: 1, poe: "lo " });
    expect(mudanca("abc", "abc")).toEqual({ apaga: 0, poe: "" });
    expect(mudanca("", "x")).toEqual({ apaga: 0, poe: "x" });
    expect(mudanca("❤️", "❤️‍🔥")).toEqual({ apaga: 1, poe: "❤️‍🔥" });
  });
});

describe("o Enter digitado", () => {
  const enter = { type: "keydown", keyCode: 13 };
  it("quebra a linha na caixa de uma IA, sem enviar", () => {
    expect(trocaDoEnter(enter, "claude", () => false)).toBe("\x1b\r");
    expect(trocaDoEnter(enter, "codex", () => false)).toBe("\x1b\r");
    // Only Enter, and once for each press.
    expect(trocaDoEnter({ type: "keydown", keyCode: 65 }, "claude", () => false)).toBeNull();
    expect(trocaDoEnter({ type: "keyup", keyCode: 13 }, "claude", () => false)).toBeNull();
  });

  it("segue o do terminal numa aba sem IA", () => {
    expect(trocaDoEnter(enter, null, () => false)).toBeNull();
  });

  it("segue o do terminal com uma pergunta na tela", () => {
    expect(trocaDoEnter(enter, "claude", () => true)).toBeNull();
  });
});
