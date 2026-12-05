// The part of the settings that is the notifications (notifyStore.ts): on unless switched off, for every window.

import { setNotifications } from "../notifyStore";
import { gui } from "../store";

export function NotifySettings() {
  const on = gui.value.notify;
  return (
    <fieldset>
      <legend>Notificações</legend>
      <div class="choice">
        <span class="choice-name">Avisar o que acontece numa aba fora de vista</span>
        <div class="segmented">
          {([[false, "Desligado"], [true, "Ligado"]] as const).map(([value, label]) => (
            <button key={String(value)} class={on === value ? "on" : ""} onClick={() => setNotifications(value)}>
              {label}
            </button>
          ))}
        </div>
      </div>
      <p class="hint">
        Uma notificação do Windows com o nome da aba quando o Claude ou o Codex termina o turno ou espera você, quando a aba
        diz que concluiu (keep estado) e quando um comando de mais de 30 s termina. Nunca o texto da conversa; nada da aba
        que está à vista. O clique abre a aba.
      </p>
    </fieldset>
  );
}
