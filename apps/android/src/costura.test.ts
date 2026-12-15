import { describe, expect, it } from "vitest";
import { ondeComeca } from "./caixaDaIa";
import { Costura } from "./costura";

const REGUA = "─".repeat(30);
const linhas = (tela: string[]) => tela.map((l) => ({ cells: [...l] }));
const textos = (c: Costura) => c.linhas.map((l) => l.cells.join(""));
const pe = (t: string[]) => ondeComeca(t, "claude");

/** The Claude Code 2.1.347's whole screen over a conversation, its view starting at row `de` (measured in it): the
 *  message pinned on the first row, "Jump to bottom" over the last, a notice, its box and its status line. */
function tela(conversa: string[], de: number, altura: number): string[] {
  const vista = conversa.slice(de, de + altura);
  if (de > 0) vista[0] = "❯ a mensagem presa no alto";
  if (de + altura < conversa.length) vista[altura - 1] = `${vista[altura - 1].slice(0, 8).padEnd(8)}Jump to bottom (click) ↓`;
  return [...vista, "             ◐ medium · /effort", REGUA, "❯ ", REGUA, "  ⏵⏵ auto mode on"];
}
// Every third row blank and every seventh alike, as a conversation has.
const conversa = Array.from({ length: 200 }, (_, i) => (i % 3 === 2 ? "" : i % 7 === 0 ? "  igual" : `  linha ${i}`));

describe("a conversa juntada enquanto o dedo escolhe", () => {
  it("subindo em rajadas desiguais e descendo de novo, cada linha entra uma vez, sem o que fica por cima delas", () => {
    const altura = 20;
    let de = conversa.length - altura;
    const c = new Costura(linhas(tela(conversa, de, altura)), pe);
    const passos = [1, 5, 2, 8, 3, 11, 4];
    let antes = 0;
    for (let i = 0; de > 0; i++) {
      de = Math.max(0, de - passos[i % passos.length]);
      antes += c.le(linhas(tela(conversa, de, altura)))!.antes;
    }
    c.acabou[-1] = true;
    expect(antes).toBe(conversa.length - altura);
    expect(c.alcance[0]).toBe(0);
    // The last row is the notice over the box, seen with the screen at the end.
    expect(textos(c).slice(0, conversa.length)).toEqual(conversa);
    for (let i = 0; de < conversa.length - altura; i++) {
      de = Math.min(conversa.length - altura, de + passos[i % passos.length]);
      expect(c.le(linhas(tela(conversa, de, altura)))).toMatchObject({ antes: 0 });
      expect(c.topo).toBe(de);
    }
    expect(textos(c).slice(0, conversa.length)).toEqual(conversa);
  });

  it("começada no meio, as linhas novas entram também por baixo, e o dedo não alcança as cobertas", () => {
    const altura = 12;
    const c = new Costura(linhas(tela(conversa, 60, altura)), pe);
    for (let de = 62; de <= 110; de += 2) c.le(linhas(tela(conversa, de, altura)));
    const [primeira, ultima] = c.alcance;
    expect(textos(c).slice(1, ultima + 1)).toEqual(conversa.slice(61, 61 + ultima));
    expect(primeira).toBe(c.topo + 1);
  });

  it("a tela desenhada pela metade não é lida, e a que não tem nada em comum também não", () => {
    const altura = 20;
    const c = new Costura(linhas(tela(conversa, 100, altura)), pe);
    const nova = tela(conversa, 94, altura);
    const metade = [...nova.slice(0, 11), ...tela(conversa, 100, altura).slice(11)];
    const antes = textos(c);
    expect(c.le(linhas(metade))).toBeNull();
    expect(c.le(linhas(tela(conversa, 10, altura)))).toBeNull();
    expect(textos(c)).toEqual(antes);
    expect(c.le(linhas(nova))).toEqual({ antes: 6, andou: -6 });
  });
});
