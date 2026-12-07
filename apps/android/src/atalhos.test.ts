import { expect, test } from "vitest";
import cases from "@keep/ui/atalhos.cases.json";
import { atalhoDe, tecla } from "./atalhos";

const aperta = (code: string, mods: string[] = []) =>
  ({ code, ctrlKey: mods.includes("ctrl"), altKey: mods.includes("alt"), shiftKey: mods.includes("shift"), metaKey: false });

test("a tecla como a tabela a escreve vira o lugar no teclado", () => {
  expect(tecla("ctrl+alt+[")).toEqual({ ctrl: true, alt: true, shift: false, code: "BracketLeft" });
  expect(tecla("ctrl+shift+d")).toEqual({ ctrl: true, alt: false, shift: true, code: "KeyD" });
  expect(tecla("f11")).toEqual({ ctrl: false, alt: false, shift: false, code: "F11" });
  expect(tecla("ctrl+=")?.code).toBe("Equal");
  expect(tecla("cmd+k")).toBeNull();
  expect(tecla("ctrl+ç")).toBeNull();
});

test("os comandos do celular nas teclas padrão do Windows, lidas da tabela comum", () => {
  const w = cases.comandos.windows as Record<string, string>;
  const de = (id: string) => {
    const t = tecla(w[id])!;
    return atalhoDe(aperta(t.code, [t.ctrl && "ctrl", t.alt && "alt", t.shift && "shift"].filter(Boolean) as string[]));
  };
  expect(de("splitRight")).toBe("dividir-direita");
  expect(de("newTab")).toBe("nova-aba");
  expect(de("reopenClosedTab")).toBe("reabrir");
  expect(de("copyMode")).toBe("modo-de-copia");
  expect(de("focusBack")).toBe("voltar");
  expect(de("fontBigger")).toBe("fonte-maior");
});

test("as fixas, e o resto vai para o terminal", () => {
  expect(atalhoDe(aperta("KeyP", ["ctrl", "alt", "shift"]))).toBe("paleta");
  expect(atalhoDe(aperta("F2"))).toBe("renomear");
  expect(atalhoDe(aperta("KeyC", ["ctrl"]))).toBeNull();
  expect(atalhoDe(aperta("KeyD", ["ctrl", "shift", "alt"]))).toBeNull();
  expect(atalhoDe({ ...aperta("KeyT", ["ctrl", "shift"]), metaKey: true })).toBeNull();
});
