import { describe, expect, it } from "vitest";
import { pedeSenha } from "./senha";

describe("pedeSenha", () => {
  it("vê os pedidos de senha dos programas de sempre", () => {
    for (const linha of [
      "Password:",
      "[sudo] password for ana: ",
      "Enter passphrase for key '/home/ana/.ssh/id_ed25519': ",
      "Senha: ",
      "Digite a senha do cofre:",
      "Enter PIN for 'PIV Card Holder pin (PIV_II)': ",
      "Verification code: ",
      "Password for 'https://ana@github.com': ",
      "Contraseña:",
    ]) {
      expect(pedeSenha(linha), linha).toBe(true);
    }
  });

  it("não vê pedido onde não há", () => {
    for (const linha of [
      "",
      "ana@mac ~ % ",
      "$ echo password",
      "password changed successfully",
      "Esqueci a senha do e-mail e agora",
      "Continue? [y/N] ",
      "a".repeat(400) + " password:",
    ]) {
      expect(pedeSenha(linha), linha).toBe(false);
    }
  });
});
