import { expect, test } from "vitest";
import { FOLLOW_ORDER } from "@keep/ui/usage";
import { adormecida, contaDaAba, nomeDaConta, pedeTroca } from "./iaDaAba";

const r = (v: Record<string, unknown>) => ({ versao: 1, _saida: 0, ok: true, ...v });

test("a conta da aba como o keep ia abas diz: a pedida e a em uso, só da aba certa", () => {
  const abas = r({ ia: [{ workspace: "w", aba: 2, conta: "claude:ordem", atual: "claude:b" }, { workspace: "w", aba: 3, conta: "claude:a" }] });
  expect(contaDaAba(abas, "w", 2)).toEqual({ conta: "claude:ordem", atual: "claude:b" });
  expect(contaDaAba(abas, "w", 3)).toEqual({ conta: "claude:a", atual: null });
  expect(contaDaAba(abas, "x", 2)).toBeNull();
  expect(contaDaAba({ ...abas, ok: false }, "w", 2)).toBeNull();
});

test("a troca pede a forma única que o núcleo do app deixa passar, com o interromper só quando dito", () => {
  expect(pedeTroca("meu w", 3, "claude:a", false)).toEqual(["ia", "trocar", "--ws=meu w", "--aba=3", "--para=claude:a", "--por=menu"]);
  expect(pedeTroca("w", 3, FOLLOW_ORDER, true)).toEqual(["ia", "trocar", "--ws=w", "--aba=3", "--para=claude:ordem", "--interromper", "--por=menu"]);
});

test("adormecida e o nome da conta", () => {
  expect(adormecida({ abas: [{ workspace: "w", aba: 2 }] }, "w", 2)).toBe(true);
  expect(adormecida({ abas: [{ workspace: "w", aba: 2 }] }, "w", 3)).toBe(false);
  const linha = (alias: string) => ({ account: { engine: "claude", key: alias, alias, aliases: [alias], orderKey: `claude:${alias}` } });
  const linhas = [linha("a"), linha("b")] as unknown as Parameters<typeof nomeDaConta>[1];
  expect(nomeDaConta("claude:b", linhas)).toBe("IA·2 · Claude");
  expect(nomeDaConta(FOLLOW_ORDER, linhas)).toBe("a ordem de prioridade");
  expect(nomeDaConta("claude:z", linhas)).toBe("claude:z");
});
