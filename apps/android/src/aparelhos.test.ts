import { expect, test } from "vitest";
import { lista, nomeDeServidor } from "./folhaDeAparelhos";

const resposta = (v: Record<string, unknown>) => ({ versao: 1, _saida: 0, ...v });

test("os aparelhos e os servidores como o keep host de lá os diz, sem o que não se lê", () => {
  const r = resposta({ ok: true, aparelhos: [{ nome: "Pixel", impressao: "SHA256:a" }, { nome: 3 }, null, "x"] });
  expect(lista(r, "aparelhos", (v) => (typeof v.nome === "string" ? v.nome : null))).toEqual(["Pixel"]);
  expect(lista(resposta({ ok: true }), "hosts", () => 1)).toEqual([]);
});

test("a recusa de lá vira o erro que a folha mostra", () => {
  expect(() => lista(resposta({ ok: false, detalhe: "sem HOME" }), "hosts", () => 1)).toThrow("sem HOME");
});

test("o nome e o destino de um servidor, como o keep host add os aceita", () => {
  for (const bom of ["estudio", "ana@estudio.local", "kit_linux", "a%b+c"]) expect(nomeDeServidor(bom), bom).toBe(true);
  for (const ruim of ["", "-x", "a b", "a;b", "ã"]) expect(nomeDeServidor(ruim), ruim).toBe(false);
});
