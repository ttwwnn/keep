import { expect, test } from "vitest";
import { desenhoDoQr } from "./parearOutro";

test("cada módulo escuro do QR é um quadrado no lugar dele, com quatro módulos de margem em volta", () => {
  // 3×3: the corners and the centre dark.
  const { tamanho, caminho } = desenhoDoQr(3, "101010101");
  expect(tamanho).toBe(11);
  expect(caminho).toBe("M4 4h1v1h-1zM6 4h1v1h-1zM5 5h1v1h-1zM4 6h1v1h-1zM6 6h1v1h-1z");
});

test("um QR todo claro não desenha nada, e o lado vem do núcleo, não do texto", () => {
  expect(desenhoDoQr(21, "0".repeat(21 * 21))).toEqual({ tamanho: 29, caminho: "" });
});
