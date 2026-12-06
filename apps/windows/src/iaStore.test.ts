import { afterEach, expect, it, vi } from "vitest";

vi.mock("./store", () => ({}));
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
