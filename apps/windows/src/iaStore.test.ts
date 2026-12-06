import { afterEach, expect, it, vi } from "vitest";

vi.mock("./store", () => ({ ask: vi.fn(), iaInfo: { value: { available: true } } }));
vi.mock("./api", () => ({ iaAsk: vi.fn(), iaSignature: vi.fn() }));
vi.mock("./luaStore", () => ({}));
vi.mock("./ui/AccountMenu", () => ({}));
vi.mock("./terminals", () => ({}));

afterEach(() => { vi.unstubAllGlobals(); });

it("starts with Skills collapsed and remembers both choices when reopened", async () => {
  const saved = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => saved.get(key) ?? null,
    setItem: (key: string, value: string) => saved.set(key, value),
  });
  const open = async () => {
    vi.resetModules();
    return import("./iaStore");
  };

  let footer = await open();
  expect(footer.skillsExpanded.value).toBe(false);
  footer.toggleSkills();
  footer = await open();
  expect(footer.skillsExpanded.value).toBe(true);
  footer.toggleSkills();
  footer = await open();
  expect(footer.skillsExpanded.value).toBe(false);
});

it("shows minutes in the Claude footer and submits the account's time of 1%", async () => {
  const { ask } = await import("./store");
  const { iaAsk } = await import("./api");
  const { measureNow } = await import("./iaStore");
  const { PaceButton } = await import("./ui/UsageFooter");
  const line = {
    account: {
      engine: "claude" as const, key: "principal", orderKey: "claude:principal", alias: "principal", aliases: [],
      email: null, plan: null, isActive: true, isPreferred: true, warning: null, hasToken: false,
    },
    reading: null, measuredAt: null, problem: null,
  };
  const usage = { ok: true, versao: 1, _saida: 0, linhas: [line], tempo1pct: 120 };
  vi.mocked(iaAsk).mockResolvedValue(usage);
  measureNow();
  await vi.waitFor(() => expect(PaceButton({})?.props.children.join("")).toBe("Tempo de 1% do Claude · 120 min"));

  const button = PaceButton({ line })!;
  expect(button.props.children.join("")).toBe("Tempo de 1% · 120 min (global)");
  vi.mocked(ask).mockResolvedValueOnce({ button: "save", values: { minutes: "1h30" } });
  button.props.onClick();
  expect(ask).toHaveBeenCalledWith(expect.objectContaining({
    message: expect.stringContaining("horas e minutos (1h30)"),
    fields: [{ name: "minutes", label: "Tempo de 1% (minutos)", value: "120" }],
  }));
  await vi.waitFor(() => expect(iaAsk).toHaveBeenCalledWith(["ia", "ordem", "tempo-1pct", "1h30", "claude:principal", "--json"]));

  const off = { ...line, account: { ...line.account, minutesPerPercent: 0 } };
  expect(PaceButton({ line: off })?.props.children.join("")).toBe("Tempo de 1% · 0 min");
});
