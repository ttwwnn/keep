import { describe, expect, it } from "vitest";
import { footerLine, lineOf, mergeLook, named, parseReading, themeNames, type Look, type LuaEstado } from "./luaConfig";

// The same cases as the Mac's model (tools/lua-config-test/main.swift).

describe("the answer of keep lua conferir --json", () => {
  it("reads the theme, the font, the keys and the problems", () => {
    const r = parseReading({
      ok: false,
      arquivo: "C:\\Users\\voce\\AppData\\Roaming\\keep\\config.lua",
      existe: true,
      config: { tema: "Nord", fonte: { familia: "JetBrains Mono", tamanho: 14 }, atalhos: { splitRight: "ctrl+shift+e", closePane: "" } },
      layouts: [{ workspace: "api", abas: 2 }],
      eventos: {},
      modulos: [],
      problemas: ["keep.config.cor: campo desconhecido"],
    });
    expect(r).toEqual({
      file: "C:\\Users\\voce\\AppData\\Roaming\\keep\\config.lua",
      ran: true,
      theme: "Nord",
      family: "JetBrains Mono",
      size: 14,
      shortcuts: { splitRight: "ctrl+shift+e", closePane: "" },
      problems: ["keep.config.cor: campo desconhecido"],
    });
  });

  it("spells a pair as the state does, and takes nothing of a file that did not run", () => {
    const pair = parseReading({ arquivo: "/c.lua", config: { tema: { escuro: "Catppuccin Mocha", claro: "Catppuccin Latte" } } });
    expect(pair?.theme).toBe("dark:Catppuccin Mocha,light:Catppuccin Latte");
    const broken = parseReading({ arquivo: "/c.lua", config: null, problemas: ["config.lua:2: unexpected symbol near <eof>"] });
    expect([broken?.ran, broken?.theme]).toEqual([false, null]);
    expect(parseReading("não há config.lua")).toBeNull();
    expect(parseReading({ ok: true })).toBeNull();
  });

  it("looks for both halves of a pair", () => {
    expect(themeNames("Nord")).toEqual(["Nord"]);
    expect(themeNames("dark:Catppuccin Mocha,light:Catppuccin Latte")).toEqual(["Catppuccin Mocha", "Catppuccin Latte"]);
  });
});

describe("the footer's line", () => {
  const file = "C:\\Users\\voce\\AppData\\Roaming\\keep\\config.lua";
  it("names the file when the problem does not, and says how many more", () => {
    expect(footerLine([], file)).toBeNull();
    expect(footerLine(["keep.config.cor: campo desconhecido"], file)).toBe("config.lua: keep.config.cor: campo desconhecido");
    expect(footerLine(["config.lua:3: attempt to call a nil value"], file)).toBe("config.lua:3: attempt to call a nil value");
    expect(named("tema.lua:1: boom", file)).toBe("tema.lua:1: boom");
    expect(named(`${file}: passou de 5 s rodando (ao aba_nova)`, file)).toBe("config.lua: passou de 5 s rodando (ao aba_nova)");
    expect(footerLine(["config.lua:3: a", "keep.config.b: c", "keep.config.d: e"], file)).toBe("config.lua:3: a (e mais 2)");
  });

  const estado = (over: Partial<LuaEstado>): LuaEstado => ({
    leitura: { arquivo: file, config: {}, problemas: ["keep.config.cor: campo desconhecido"] },
    leituras: 1,
    doRodar: null,
    dispensada: null,
    aplicado: { theme: null, family: null, size: null },
    ...over,
  });
  it("says what the runner said over the reading, what this window misses too, and nothing put away", () => {
    expect(lineOf(estado({}), ["keep.config.tema: não há X neste computador"])).toBe(
      "config.lua: keep.config.cor: campo desconhecido (e mais 1)",
    );
    expect(lineOf(estado({ doRodar: "config.lua:9: falhou (ao aba_nova)" }), [])).toBe("config.lua:9: falhou (ao aba_nova)");
    expect(lineOf(estado({ dispensada: "config.lua: keep.config.cor: campo desconhecido" }), [])).toBeNull();
    expect(lineOf(null, [])).toBeNull();
  });
});

describe("the file's look over the palette's", () => {
  const look = (theme: string | null, family: string | null, size: number | null): Look => ({ theme, family, size });
  it("takes what the file names, and lets go of what it no longer names unless the palette changed it", () => {
    let step = mergeLook(look("Dracula", "Consolas", 18), look(null, null, null), look("Nord", null, 14));
    expect(step).toEqual({ next: look("Nord", "Consolas", 14), applied: look("Nord", null, 14) });
    step = mergeLook(step.next, step.applied, look(null, null, 14));
    expect(step).toEqual({ next: look(null, "Consolas", 14), applied: look(null, null, 14) });
    step = mergeLook(look(null, "Consolas", 15), step.applied, look(null, null, null));
    expect(step).toEqual({ next: look(null, "Consolas", 15), applied: look(null, null, null) });
  });

  it("leaves a theme this computer does not have, and what the file had given", () => {
    expect(mergeLook(look("Nord", null, null), look("Nord", null, null), look("Nordd", null, null), ["theme"])).toEqual({
      next: look("Nord", null, null),
      applied: look("Nord", null, null),
    });
  });
});
