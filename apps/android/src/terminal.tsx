// A tab on the screen: xterm.js fed by the tab's events, what is typed sent to it, and its size the screen's.

import { useEffect, useRef, useState } from "preact/hooks";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { anexa, protege, type Anexada } from "./api";
import { pedeSenha } from "./senha";

export const FUNDO = "#282c34";

interface Props {
  computador: string;
  nomeDoComputador: string;
  workspace: string;
  aba: number;
}

/** What the bar over the terminal says: nothing while the tab is live. */
type Aviso = { texto: string; fim: boolean } | null;

export function TelaDaAba({ computador, nomeDoComputador, workspace, aba }: Props) {
  const caixa = useRef<HTMLDivElement>(null);
  const [aviso, setAviso] = useState<Aviso>({ texto: `Abrindo a aba em ${nomeDoComputador}…`, fim: false });

  useEffect(() => {
    const term = new Terminal({
      fontFamily: "monospace",
      fontSize: 13,
      cursorBlink: true,
      scrollback: 10000,
      theme: { background: FUNDO },
    });
    const ajuste = new FitAddon();
    term.loadAddon(ajuste);
    term.open(caixa.current!);
    ajuste.fit();

    let aberta: Anexada | null = null;
    let fechada = false;
    let protegida = false;
    const codificador = new TextEncoder();

    // While the cursor sits after a prompt for a secret, nothing of the screen may be captured.
    const confereSenha = () => {
      const b = term.buffer.active;
      const linha = b.getLine(b.baseY + b.cursorY)?.translateToString(false, 0, b.cursorX) ?? "";
      const pede = pedeSenha(linha);
      if (pede !== protegida) {
        protegida = pede;
        void protege(pede).catch(() => {});
      }
    };
    term.onWriteParsed(confereSenha);

    const tamanho = () => (document.visibilityState === "visible" ? [term.cols, term.rows] : [0, 0]);
    const manda = (dados: Uint8Array) => aberta?.escreve(dados);
    term.onData((d) => manda(codificador.encode(d)));
    term.onBinary((d) => manda(Uint8Array.from(d, (c) => c.charCodeAt(0) & 0xff)));

    const [cols, rows] = tamanho();
    void anexa(computador, workspace, aba, cols, rows, (e) => {
      switch (e.tipo) {
        case "tela":
          // The whole screen, history first: what was here goes, so nothing is there twice.
          term.reset();
          term.write(e.dados);
          setAviso(null);
          break;
        case "saida":
          term.write(e.dados);
          break;
        case "caiu":
          setAviso({ texto: `Sem conexão com ${nomeDoComputador}: refazendo… (${e.motivo})`, fim: false });
          break;
        case "acabou":
          setAviso({ texto: "Esta aba terminou.", fim: true });
          break;
        case "erro":
          setAviso({ texto: e.motivo, fim: true });
          break;
        case "anexada":
          break;
      }
    }).then(
      (a) => {
        aberta = a;
        if (fechada) a.fecha();
      },
      (e) => setAviso({ texto: String(e), fim: true }),
    );

    const reajusta = () => {
      ajuste.fit();
      const [c, r] = tamanho();
      aberta?.tamanho(c, r);
    };
    const observador = new ResizeObserver(reajusta);
    observador.observe(caixa.current!);
    document.addEventListener("visibilitychange", reajusta);
    term.focus();

    return () => {
      fechada = true;
      observador.disconnect();
      document.removeEventListener("visibilitychange", reajusta);
      aberta?.fecha();
      term.dispose();
      if (protegida) void protege(false).catch(() => {});
    };
  }, [computador, workspace, aba]);

  return (
    <div class="aba">
      {aviso && <div class={aviso.fim ? "aviso fim" : "aviso"}>{aviso.texto}</div>}
      <div class="terminal" ref={caixa} />
    </div>
  );
}
