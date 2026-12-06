import { ask } from "../store";

const title = "Parear o celular";

export function PairingKey() {
  return (
    <button
      type="button"
      class="round-button password-key"
      title={title}
      aria-label={title}
      data-id="pair-cellphone"
      onClick={() => void ask({
        title,
        message: "O Keep ainda só gera o QR de pareamento no Mac e no Linux. No Mac, use este botão. No Linux, rode keep host parear fora de uma aba do Keep.",
        buttons: [{ label: "Fechar", value: "close", primary: true }],
      })}
    >
      <svg width="15" height="15" viewBox="0 0 14 14" aria-hidden="true" class="icon-glyph">
        <path fill="currentColor" fill-rule="evenodd"
          d="M1 1h5v5H1zM2.5 2.5v2h2v-2zM8 1h5v5H8zM9.5 2.5v2h2v-2zM1 8h5v5H1zM2.5 9.5v2h2v-2zM8 8h2v2H8zM11 8h2v2h-2zM8 11h2v2H8zM11 10h2v3h-2z" />
      </svg>
    </button>
  );
}
