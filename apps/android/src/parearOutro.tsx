// Another device paired with the computer from here (docs/android.md, "Parear outro aparelho"), as the Mac's
// "Parear o celular" does it: a one-use code made there (`keep host parear --pela-janela`), shown as a QR and as
// text, good for ten minutes or until another device takes it. Closing this, or asking for another, gives it up there.

import { useEffect, useRef, useState } from "preact/hooks";
import * as api from "./api";

const dito = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The QR's dark modules as one SVG path, with the quiet zone of four modules around them: the side, and the path. */
export function desenhoDoQr(lado: number, modulos: string): { tamanho: number; caminho: string } {
  const partes: string[] = [];
  for (let y = 0; y < lado; y++) {
    for (let x = 0; x < lado; x++) {
      if (modulos[y * lado + x] === "1") partes.push(`M${x + 4} ${y + 4}h1v1h-1z`);
    }
  }
  return { tamanho: lado + 8, caminho: partes.join("") };
}

type Estado =
  | { qual: "parado" }
  | { qual: "gerando" }
  | { qual: "mostrando"; codigo: api.CodigoNovo }
  | { qual: "erro"; motivo: string };

export function ParearOutro({ computador, nomeDoComputador, pareou }: {
  computador: string;
  nomeDoComputador: string;
  /** Another device took the code: the list is read again. */
  pareou: () => void;
}) {
  const [estado, setEstado] = useState<Estado>({ qual: "parado" });
  const [copiado, setCopiado] = useState(false);
  // The code of the last request: a late word about one given up is not this one's.
  const vez = useRef(0);
  const ativo = estado.qual === "gerando" || estado.qual === "mostrando";

  // The code carries the one-use key: out of screenshots while it is on the screen, as the pairing screen's.
  useEffect(() => {
    if (estado.qual !== "mostrando") return;
    const dono = {};
    void api.protege(dono, true).catch(() => {});
    return () => void api.protege(dono, false).catch(() => {});
  }, [estado.qual]);

  // The sheet closed, or this computer's sheet gone: the code goes there.
  useEffect(() => () => void api.parearOutroPara().catch(() => {}), []);

  const gera = async () => {
    const esta = ++vez.current;
    setCopiado(false);
    setEstado({ qual: "gerando" });
    try {
      const codigo = await api.parearOutro(computador, (fim) => {
        if (vez.current !== esta) return;
        if (fim.aceito) {
          setEstado({ qual: "parado" });
          pareou();
        } else {
          setEstado({ qual: "erro", motivo: fim.erro || "O código não vale mais." });
        }
      });
      if (vez.current === esta) setEstado({ qual: "mostrando", codigo });
    } catch (e) {
      if (vez.current === esta) setEstado({ qual: "erro", motivo: `Não consegui gerar o código: ${dito(e)}` });
    }
  };
  const fecha = () => {
    vez.current++;
    setEstado({ qual: "parado" });
    void api.parearOutroPara().catch(() => {});
  };

  if (!ativo && estado.qual !== "erro") {
    return (
      <button class="parear-outro" onClick={() => void gera()}>
        Parear outro aparelho
      </button>
    );
  }
  return (
    <div class="parear-outro" role="group" aria-label="Parear outro aparelho">
      <p class="detalhe">
        No Keep do outro aparelho, escaneie o QR ou cole o código. Confira a impressão digital antes de parear.
      </p>
      {estado.qual === "gerando" && <p class="detalhe" role="status">Gerando um código de uso único…</p>}
      {estado.qual === "erro" && (
        <p class="erro" role="alert">
          {estado.motivo}
        </p>
      )}
      {estado.qual === "mostrando" && <Codigo codigo={estado.codigo} nomeDoComputador={nomeDoComputador} copiado={copiado}
        copia={() => void api.copia(estado.codigo.codigo).then(() => setCopiado(true), () => {})} />}
      <span class="botoes">
        <button disabled={estado.qual === "gerando"} onClick={() => void gera()}>
          Gerar outro
        </button>
        <button onClick={fecha}>Fechar</button>
      </span>
    </div>
  );
}

function Codigo({ codigo, nomeDoComputador, copiado, copia }: {
  codigo: api.CodigoNovo;
  nomeDoComputador: string;
  copiado: boolean;
  copia: () => void;
}) {
  const { tamanho, caminho } = desenhoDoQr(codigo.lado, codigo.modulos);
  const ate = new Date(codigo.vence * 1000).toLocaleTimeString("pt-BR");
  return (
    <>
      <svg class="qr" viewBox={`0 0 ${tamanho} ${tamanho}`} shape-rendering="crispEdges" role="img"
        aria-label="Código QR de pareamento">
        <rect width={tamanho} height={tamanho} fill="#fff" />
        <path d={caminho} fill="#000" />
      </svg>
      <p class="detalhe" role="status">
        Uso único. Válido até {ate}.
        <br />
        Este computador ({nomeDoComputador}): <span class="impressao-pequena">{codigo.impressao}</span>
      </p>
      <p class="codigo-de-parear" aria-label="Código de pareamento">
        {codigo.codigo}
      </p>
      <button onClick={copia}>{copiado ? "Copiado" : "Copiar o código"}</button>
    </>
  );
}
