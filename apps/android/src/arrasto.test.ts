import { describe, expect, test } from "vitest";
import { antesDoLugar } from "./arrasto";
import { antesDe } from "./operacoes";

describe("o workspace arrastado na lista", () => {
  test("solto num lugar, vai logo antes de quem fica depois dele, ou para o fim", () => {
    const nomes = ["a", "b", "c", "d"];
    expect(antesDoLugar(nomes, 0, 2)).toBe("d");
    expect(antesDoLugar(nomes, 3, 0)).toBe("a");
    expect(antesDoLugar(nomes, 1, 3)).toBeNull();
    expect(antesDoLugar(nomes, 2, 1)).toBe("b");
  });

  test("e o computador o põe no lugar em que foi solto", () => {
    const nomes = ["a", "b", "c", "d"];
    for (let de = 0; de < nomes.length; de++) {
      for (let para = 0; para < nomes.length; para++) {
        expect(antesDe(nomes, nomes[de], antesDoLugar(nomes, de, para)).indexOf(nomes[de])).toBe(para);
      }
    }
  });
});
