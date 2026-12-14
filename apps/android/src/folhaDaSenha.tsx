// A use of a kept password the AI asked on the computer (`keep ia senha usar`, pedido de 13/12/2026), answered on the
// phone as on the computer's window: the tab, the password's name and the very command, with "Permitir uma vez",
// "Permitir 15 min nesta aba" (only for a tab) and "Negar". The answer goes signed with this device's key
// (api.decideSenha), and the first answer, here or there, stands: answered on the computer, the sheet goes. The
// password never comes to the phone.

import { useState } from "preact/hooks";
import type { DecisaoDeSenha, PedidoDeSenha } from "./api";

export function FolhaDaSenha({ pedido, aba, nomeDoComputador, responde, fecha }: {
  pedido: PedidoDeSenha;
  /** The tab, as the list names it; null for a program outside the tabs. */
  aba: string | null;
  nomeDoComputador: string;
  responde: (decisao: DecisaoDeSenha) => Promise<void>;
  fecha: () => void;
}) {
  const [fazendo, setFazendo] = useState(false);
  const escolhe = async (d: DecisaoDeSenha) => {
    setFazendo(true);
    try {
      await responde(d);
    } finally {
      setFazendo(false);
    }
  };
  return (
    <>
      <div class="folha-fundo" aria-hidden="true" onClick={fecha} />
      <section class="folha senha-pedida" role="alertdialog" aria-modal="true" aria-labelledby="senha-titulo">
        <h2 id="senha-titulo">Usar a senha “{pedido.senha}”?</h2>
        <p class="detalhe">
          {aba !== null
            ? `A aba “${aba}” de ${nomeDoComputador} quer rodar:`
            : `Um programa fora das abas do Keep em ${nomeDoComputador} quer rodar:`}
        </p>
        <pre class="comando-da-senha">{pedido.comando}</pre>
        <p class="detalhe">
          O Keep entrega a senha só a este comando, no computador; ela não vem ao celular. Sem resposta em 2 minutos,
          fica negado.
        </p>
        <button disabled={fazendo} onClick={() => void escolhe("uma")}>
          Permitir uma vez
        </button>
        {aba !== null && (
          <button disabled={fazendo} onClick={() => void escolhe("15min")}>
            Permitir 15 min nesta aba
          </button>
        )}
        <button disabled={fazendo} onClick={() => void escolhe("negar")}>
          Negar
        </button>
      </section>
    </>
  );
}
