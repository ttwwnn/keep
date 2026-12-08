import type { Terminal } from "@xterm/xterm";
import xterm from "@xterm/xterm/lib/xterm.mjs?raw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { corrigeOTeclado, mudanca } from "./teclado";

const evento = (tipo: string, keyCode: number) => Object.assign(new Event(tipo), { keyCode });

/** xterm.js's field inside the terminal, its CompositionHelper (the part teclado.ts replaces) and the line the shell
 *  has, fed by what the terminal sends: a DEL takes the last character, the rest goes at the end. */
function montado() {
  const campo = Object.assign(new EventTarget(), { value: "" });
  const caixa = new EventTarget();
  const enviados: string[] = [];
  let linha = "";
  const ajudante = {
    _textarea: campo,
    _isComposing: false,
    _dataAlreadySent: "",
    _coreService: {
      triggerDataEvent(dados: string) {
        enviados.push(dados);
        for (const c of dados) linha = c === "\x7f" ? Array.from(linha).slice(0, -1).join("") : linha + c;
      },
    },
    _handleAnyTextareaChanges() {
      throw new Error("o do xterm.js, que teclado.ts troca");
    },
  };
  const term = { _core: { _compositionHelper: ajudante }, element: caixa } as unknown as Terminal;
  expect(corrigeOTeclado(term)).toBe(true);
  // The key's keydown with keyCode 229 (through the terminal, then to this part, as xterm.js hands it when no
  // composition is on), the change in the field and the key's keyup: what Chromium does for each of the keyboard's
  // calls (ImeAdapterImpl).
  const desce = () => {
    caixa.dispatchEvent(evento("keydown", 229));
    ajudante._handleAnyTextareaChanges();
  };
  const sobe = () => campo.dispatchEvent(evento("keyup", 229));
  const tecla = (muda: (v: string) => string) => {
    desce();
    campo.value = muda(campo.value);
    sobe();
  };
  const escreve = (t: string) => tecla((v) => v + t); // commitText
  const apaga = (n: number) => tecla((v) => Array.from(v).slice(0, -n).join("")); // deleteSurroundingText
  const digita = (texto: string) => {
    for (const c of texto) escreve(c);
  };
  return { campo, caixa, ajudante, enviados, linha: () => linha, desce, sobe, escreve, apaga, digita };
}

describe("o teclado do Android no terminal", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.runAllTimers();
    vi.useRealTimers();
  });

  it("a sugestão tocada troca a palavra, sem colar de novo o que já estava escrito", () => {
    const t = montado();
    t.digita("echo oi helo");
    expect(t.linha()).toBe("echo oi helo");
    // Gboard's suggestion: the word deleted, then the one chosen and a space put.
    t.apaga(4);
    t.escreve("hello ");
    expect(t.linha()).toBe("echo oi hello ");
    // Tapped again on the next word, it does not grow either.
    t.digita("wrold");
    t.apaga(5);
    t.escreve("world ");
    vi.runAllTimers();
    expect(t.linha()).toBe("echo oi hello world ");
    expect(t.linha()).toBe(t.campo.value);
  });

  it("as duas teclas da sugestão antes de o xterm.js olhar e antes dos keyups", () => {
    const t = montado();
    t.digita("oi helo");
    t.desce();
    t.campo.value = "oi ";
    t.desce();
    t.campo.value = "oi hello ";
    vi.runAllTimers();
    t.sobe();
    t.sobe();
    expect(t.linha()).toBe("oi hello ");
    expect(t.enviados.slice(-2)).toEqual(["\x7f\x7f\x7f\x7f", "hello "]);
  });

  it("a mudança que chega depois de o xterm.js olhar vai no keyup da mesma tecla", () => {
    const t = montado();
    t.desce();
    vi.runAllTimers();
    t.campo.value = "a";
    t.sobe();
    expect(t.linha()).toBe("a");
    // A key that changes nothing (its keyup ends the wait) leaves the next one as it would be.
    t.desce();
    vi.runAllTimers();
    t.sobe();
    t.escreve("b");
    expect(t.linha()).toBe("ab");
  });

  it("o Enter e a saída do foco mandam antes a mudança que ainda faltava", () => {
    const t = montado();
    t.desce();
    vi.runAllTimers();
    t.campo.value = "ls";
    // xterm.js empties the field on Enter: the look comes before it, on the terminal around the field.
    t.caixa.dispatchEvent(evento("keydown", 13));
    t.campo.value = "";
    t.ajudante._coreService.triggerDataEvent("\r");
    expect(t.enviados).toEqual(["ls", "\r"]);
    t.desce();
    vi.runAllTimers();
    t.campo.value = "x";
    t.caixa.dispatchEvent(new Event("blur"));
    t.campo.value = "";
    t.sobe();
    vi.runAllTimers();
    expect(t.enviados).toEqual(["ls", "\r", "x"]);
  });

  it("a correção do mesmo tamanho e a composição terminada antes da sugestão", () => {
    const t = montado();
    t.digita("teh");
    t.apaga(3);
    t.escreve("the");
    expect(t.linha()).toBe("the");
    // A word composed and committed as it was (finishComposingText), and only then changed by the suggestion: the
    // composition sent its word itself (xterm.js), so the field and the line agree before the suggestion.
    t.campo.value += " helo";
    t.ajudante._coreService.triggerDataEvent(" helo");
    t.apaga(4);
    t.escreve("hello ");
    expect(t.linha()).toBe("the hello ");
  });

  it("apagar uma palavra inteira apaga todas as letras dela, não uma só", () => {
    const t = montado();
    t.digita("oi hello ");
    t.apaga(6);
    expect(t.linha()).toBe("oi ");
  });

  it("acentos e emoji contam como um caractere cada", () => {
    const t = montado();
    t.digita("cafe 😀");
    t.desce();
    t.campo.value = "café 👍";
    t.sobe();
    expect(t.linha()).toBe("café 👍");
    expect(t.enviados.at(-1)).toBe("\x7f\x7f\x7fé 👍");
  });

  it("uma composição começada nesse meio-tempo manda o próprio texto, e o que foi mandado ela não manda de novo", () => {
    const t = montado();
    t.digita("ab");
    t.desce();
    t.ajudante._isComposing = true;
    t.campo.value = "abc";
    vi.runAllTimers();
    t.sobe();
    expect(t.enviados).toEqual(["a", "b"]);
    t.ajudante._isComposing = false;
    t.escreve("d");
    // xterm.js skips this much of the field when a composition ends right after the look.
    expect(t.ajudante._dataAlreadySent).toBe("d");
  });

  it("o terminal segue como o xterm.js o tem quando a peça não existe mais", () => {
    const aviso = vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(corrigeOTeclado({ _core: {} } as unknown as Terminal)).toBe(false);
    expect(aviso).toHaveBeenCalledOnce();
    aviso.mockRestore();
  });

  it("o xterm.js empacotado tem a peça trocada com esses nomes, chamada pelo próprio objeto", () => {
    expect(xterm).toContain("this._compositionHelper=this._instantiationService.createInstance(");
    expect(xterm).toContain("this._handleAnyTextareaChanges(),!1");
    expect(xterm).toMatch(/_handleAnyTextareaChanges\(\)\{let \w=this\._textarea\.value;setTimeout\(/);
    expect(xterm).toContain("this._dataAlreadySent=");
    expect(xterm).toContain("this._coreService.triggerDataEvent(");
  });
});

describe("a mudança do texto", () => {
  it("é o que sobra depois do começo comum", () => {
    expect(mudanca("abc", "abcd")).toEqual({ apaga: 0, poe: "d" });
    expect(mudanca("abc", "ab")).toEqual({ apaga: 1, poe: "" });
    expect(mudanca("oi helo", "oi hello ")).toEqual({ apaga: 1, poe: "lo " });
    expect(mudanca("abc", "abc")).toEqual({ apaga: 0, poe: "" });
    expect(mudanca("", "x")).toEqual({ apaga: 0, poe: "x" });
    expect(mudanca("😀", "👍")).toEqual({ apaga: 1, poe: "👍" });
  });
});
