import { expect, test } from "vitest";
import { BarraDeTeclas } from "./barra";
import type { Tecla } from "./teclas";

test("o Enviar, fixo depois das teclas, manda o Enter como uma tecla da barra", () => {
  const apertadas: Tecla[] = [];
  const barra = BarraDeTeclas({
    anexa: () => {}, teclas: [], mods: { ctrl: false, alt: false }, aperta: (t) => apertadas.push(t), seta: () => {},
  });
  const enviar = (barra.props.children as { props: Record<string, unknown> }[]).at(-1)!.props;
  expect(enviar["aria-label"]).toBe("Enviar");
  (enviar.onClick as () => void)();
  expect(apertadas).toEqual([{ tipo: "texto", rotulo: "Enviar", dados: "\r" }]);
});
