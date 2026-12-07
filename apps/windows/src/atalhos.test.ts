import { afterEach, describe, expect, it } from "vitest";
import data from "@keep/ui/atalhos.cases.json";
import { DEFAULT_KEYS, chordFor, editFile, keyCaps, keyOfEvent, planKey, readFile, readKey, refusal, resolve } from "./atalhos";
import { COMMANDS } from "./commands";
import { COMMAND_OF, shortcut, type KeyLike } from "./keys";
import { useLayout } from "./kittyKeys";

// The cases the Mac app (tools/atalhos-test.sh) and the core (`keep lua conferir`) run too. The Mac's own refusals and
// drawings are the Mac reader's: this app takes Windows' keys only, on a Mac as well (⌘ for Ctrl).

const windows = <T extends { plataforma: string }>(list: T[]) => list.filter((c) => c.plataforma === "windows");

describe("a key in text, the cases the three readers run", () => {
  it("reads every case as the others read it", () => {
    expect(data.leitura.length).toBeGreaterThan(20);
    for (const c of data.leitura as { texto: string; tecla?: string; erro?: string }[]) {
      expect(readKey(c.texto), JSON.stringify(c)).toEqual(c.tecla !== undefined ? { key: c.tecla } : { error: c.erro });
    }
  });

  it("refuses Windows' refused keys for the case's reason, and takes the accepted ones", () => {
    const refused = windows(data.recusas);
    expect(refused.length).toBeGreaterThan(40);
    for (const c of refused) expect(refusal(c.tecla), c.tecla).toBe(c.por);
    for (const c of windows(data.aceitas)) expect(refusal(c.tecla), c.tecla).toBeNull();
  });

  it("draws Windows' keys as the cases draw them", () => {
    for (const c of windows(data.exibir)) expect(keyCaps(c.tecla), c.tecla).toEqual(c.teclas);
    expect(keyCaps("")).toEqual([]);
  });
});

/** The keypress a key in text is, as keys.ts and atalhos.ts read one: by the place on the keyboard. */
const CODE_OF: Record<string, string> = {
  "[": "BracketLeft",
  "]": "BracketRight",
  ";": "Semicolon",
  "'": "Quote",
  ",": "Comma",
  ".": "Period",
  "/": "Slash",
  "\\": "Backslash",
  "-": "Minus",
  "=": "Equal",
  "`": "Backquote",
  plus: "NumpadAdd",
  enter: "Enter",
  tab: "Tab",
  esc: "Escape",
  space: "Space",
  backspace: "Backspace",
  delete: "Delete",
  up: "ArrowUp",
  down: "ArrowDown",
  left: "ArrowLeft",
  right: "ArrowRight",
  home: "Home",
  end: "End",
  pageup: "PageUp",
  pagedown: "PageDown",
};

function press(key: string, mac = false): KeyLike {
  const mods = key.split("+");
  const last = mods.pop()!;
  const code = /^[a-z]$/.test(last) ? `Key${last.toUpperCase()}` : /^[0-9]$/.test(last) ? `Digit${last}` : /^f\d+$/.test(last) ? last.toUpperCase() : CODE_OF[last];
  const ctrl = mods.includes("ctrl");
  const win = mods.includes("cmd");
  return {
    key: last,
    code,
    ctrlKey: mac ? win : ctrl,
    metaKey: mac ? ctrl : win,
    altKey: mods.includes("alt"),
    shiftKey: mods.includes("shift"),
  };
}

describe("the defaults", () => {
  const defaults = Object.entries(DEFAULT_KEYS);

  it("are the palette's commands, all but the drop-down window's, whose key the system holds", () => {
    expect(Object.keys(DEFAULT_KEYS).sort()).toEqual(COMMANDS.map((c) => c.id).filter((id) => id !== "quickWindow").sort());
  });

  it("are written as the reading writes them, and no two commands share one", () => {
    for (const [id, key] of defaults) expect(readKey(key), id).toEqual({ key });
    const keys = defaults.map(([, key]) => key).filter((key) => key !== "");
    expect(new Set(keys).size).toBe(keys.length);
  });

  it("are what the keyboard does: each default, pressed, is its command's chord, on Windows and on the Mac it is developed on", () => {
    let pressed = 0;
    for (const [id, key] of defaults) {
      if (key === "") continue;
      for (const mac of [false, true]) {
        const event = press(key, mac);
        expect(keyOfEvent(event, mac), `${id} ${key}`).toBe(key);
        const action = shortcut(event, mac);
        expect(action && COMMAND_OF[action.kind], `${id} ${key}${mac ? " (Mac)" : ""}`).toBe(id);
      }
      pressed++;
    }
    expect(pressed).toBeGreaterThan(15);
  });

  it("every chord of the keyboard that is a command's is that command's default", () => {
    for (const [kind, id] of Object.entries(COMMAND_OF)) expect(DEFAULT_KEYS[id!], `${kind} → ${id}`).not.toBe("");
  });
});

describe("a keypress, written", () => {
  it("names the key by its place on the keyboard, the modifiers in the file's order", () => {
    expect(keyOfEvent(press("ctrl+shift+k"))).toBe("ctrl+shift+k");
    expect(keyOfEvent({ key: "ª", code: "BracketRight", ctrlKey: true, altKey: true, shiftKey: false, metaKey: false })).toBe("ctrl+alt+]");
    expect(keyOfEvent({ key: "+", code: "NumpadAdd", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false })).toBe("ctrl+plus");
    expect(keyOfEvent({ key: "5", code: "Numpad5", ctrlKey: true, altKey: true, shiftKey: false, metaKey: false })).toBe("ctrl+alt+5");
    expect(keyOfEvent({ key: "F5", code: "F5", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false })).toBe("f5");
  });

  it("has no name for a key only some layouts have", () => {
    expect(keyOfEvent({ key: "\\", code: "IntlBackslash", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false })).toBeNull();
    expect(keyOfEvent({ key: "F13", code: "F13", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false })).toBeNull();
  });

  it("on a Mac takes ⌘ for Ctrl, and Ctrl for the Windows key", () => {
    expect(keyOfEvent({ key: "d", code: "KeyD", ctrlKey: false, altKey: false, shiftKey: true, metaKey: true }, true)).toBe("ctrl+shift+d");
    expect(keyOfEvent({ key: "c", code: "KeyC", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }, true)).toBe("cmd+c");
  });
});

describe("atalhos.json", () => {
  const layerOf = (text: string) => {
    const read = readFile(text);
    if ("unreadable" in read) throw new Error(read.unreadable);
    return read;
  };

  it("gives the keys it names, and none for \"\" and false", () => {
    const { layer, problems } = layerOf('{"splitRight": "Ctrl+Shift+K", "closePane": "ctrl+alt+w", "newTab": "", "fontBigger": false}');
    expect([...layer]).toEqual([
      ["splitRight", "ctrl+shift+k"],
      ["closePane", "ctrl+alt+w"],
      ["newTab", ""],
      ["fontBigger", ""],
    ]);
    expect(problems).toEqual([]);
  });

  it("leaves out, and says, each entry it cannot take, and keeps the rest", () => {
    const { layer, problems } = layerOf(
      JSON.stringify({
        splitRight: "ctrl+c",
        splitDown: "ctrl+shift+p",
        newTab: "cmd+t",
        newWorkspace: "ctrl+hyper+n",
        toggleFloat: 3,
        cursorEffect: "ctrl+alt+e",
        quickWindow: "ctrl+alt+q",
        closeTab: "ctrl+alt+shift+w",
      }),
    );
    expect([...layer]).toEqual([["closeTab", "ctrl+alt+shift+w"]]);
    expect(problems).toEqual([
      "splitRight: Ctrl+C é do programa do terminal: no Windows todo atalho leva o Ctrl, e o Ctrl sozinho só com F1–F12",
      "splitDown: Ctrl+Shift+P é do Keep e não muda",
      "newTab: Win+T é do sistema",
      'newWorkspace: "ctrl+hyper+n": antes da tecla só vão cmd, ctrl, alt (opt) e shift',
      "toggleFloat: a tecla vai em texto, ou false para nenhuma",
      "cursorEffect: não há esse comando no Keep do Windows",
      "quickWindow: a tecla da janela rápida se escolhe nas Configurações",
    ]);
  });

  it("always lets a command have its own default, even one the terminal's rule would refuse to another", () => {
    expect(layerOf('{"settings": "ctrl+,", "fullscreen": "F11"}')).toEqual({
      layer: new Map([
        ["settings", "ctrl+,"],
        ["fullscreen", "f11"],
      ]),
      problems: [],
    });
    expect(layerOf('{"newTab": "ctrl+,"}').problems).toHaveLength(1);
  });

  it("does not read what is not an object, and reads a blank file as an empty one", () => {
    expect(readFile("{")).toEqual({ unreadable: "não é JSON" });
    expect(readFile('["splitRight"]')).toEqual({ unreadable: "não é um objeto JSON" });
    expect(readFile("null")).toEqual({ unreadable: "não é um objeto JSON" });
    expect(readFile("  \n")).toEqual({ layer: new Map(), problems: [] });
  });
});

describe("the keys in force", () => {
  it("are the defaults, with what config.lua and then the file chose over them", () => {
    const { keys, problems } = resolve([new Map([["splitRight", "ctrl+shift+k"], ["newTab", "ctrl+shift+j"]]), new Map([["splitRight", "ctrl+alt+k"]])]);
    expect(keys.get("splitRight")).toBe("ctrl+alt+k");
    expect(keys.get("newTab")).toBe("ctrl+shift+j");
    expect(keys.get("splitDown")).toBe(DEFAULT_KEYS.splitDown);
    expect(problems).toEqual([]);
  });

  it("give a key chosen over another command's default to the one it was chosen for, the other left with none", () => {
    const { keys, problems } = resolve([new Map(), new Map([["splitRight", "ctrl+shift+e"]])]);
    expect(keys.get("splitRight")).toBe("ctrl+shift+e");
    expect(keys.get("splitDown")).toBe("");
    expect(problems).toEqual([]);
  });

  it("give one key chosen twice in the same file to the first in the table of defaults, and say so", () => {
    const { keys, problems } = resolve([new Map(), new Map([["newTab", "ctrl+shift+k"], ["splitRight", "ctrl+shift+k"]])]);
    expect(keys.get("splitRight")).toBe("ctrl+shift+k");
    expect(keys.get("newTab")).toBe("");
    expect(problems).toEqual(["splitRight e newTab com a mesma tecla, Ctrl+Shift+K: fica com splitRight"]);
  });
});

describe("choosing a key in the palette", () => {
  const defaults = resolve([]).keys;

  it("refuses what cannot be a command's, saying why", () => {
    expect(planKey("splitRight", "ctrl+c", defaults)).toEqual({ refused: "terminal" });
    expect(planKey("splitRight", "ctrl+shift+p", defaults)).toEqual({ refused: "keep" });
    expect(planKey("splitRight", "alt+f4", defaults)).toEqual({ refused: "sistema" });
    // Another command's default the terminal's rule would refuse is refused, whoever has it.
    expect(planKey("newTab", "ctrl+,", defaults)).toEqual({ refused: "terminal" });
  });

  it("writes a free key for the command", () => {
    expect(planKey("closePane", "ctrl+alt+w", defaults)).toEqual({ changes: { closePane: "ctrl+alt+w" } });
  });

  it("takes the entry out for the command's own default, which is going back to it", () => {
    expect(planKey("settings", "ctrl+,", defaults)).toEqual({ changes: { settings: null } });
    expect(planKey("closePane", "", defaults)).toEqual({ changes: { closePane: null } });
  });

  it("takes another command's key only once it is said, leaving that one with none", () => {
    expect(planKey("closePane", "ctrl+shift+e", defaults)).toEqual({ changes: { closePane: "ctrl+shift+e", splitDown: "" }, taken: "splitDown" });
    // One whose default is no key goes back to it, out of the file.
    const chosen = resolve([new Map([["closeTab", "ctrl+alt+shift+w"]])]).keys;
    expect(planKey("closePane", "ctrl+alt+shift+w", chosen)).toEqual({ changes: { closePane: "ctrl+alt+shift+w", closeTab: null }, taken: "closeTab" });
  });

  it("going back to a default another command took takes it back, said first", () => {
    const keys = resolve([new Map([["closePane", "ctrl+shift+e"], ["splitDown", ""]])]).keys;
    expect(planKey("splitDown", DEFAULT_KEYS.splitDown, keys)).toEqual({ changes: { splitDown: null, closePane: null }, taken: "closePane" });
  });
});

describe("the keyboard, with the keys in force", () => {
  const defaults = resolve([]).keys;

  it("does what it always did while nobody chose a key", () => {
    expect(chordFor(press("ctrl+shift+d"), false, defaults)).toEqual({ kind: "splitRight" });
    expect(chordFor(press("ctrl+shift+p"), false, defaults)).toEqual({ kind: "picker" });
    expect(chordFor(press("ctrl+c"), false, defaults)).toBeNull();
  });

  it("runs the command a key was given, and leaves the program the command's old chord", () => {
    const keys = resolve([new Map([["splitRight", "ctrl+shift+k"]])]).keys;
    expect(chordFor(press("ctrl+shift+k"), false, keys)).toEqual({ kind: "command", id: "splitRight" });
    expect(chordFor(press("ctrl+shift+d"), false, keys)).toBeNull();
    // The other commands keep theirs, and so do the window's fixed chords.
    expect(chordFor(press("ctrl+shift+e"), false, keys)).toEqual({ kind: "splitDown" });
    expect(chordFor(press("ctrl+shift+p"), false, keys)).toEqual({ kind: "picker" });
  });

  it("takes another command's default for the one it was given to, and leaves a command with no key without its chord", () => {
    const keys = resolve([new Map([["closePane", "ctrl+shift+e"], ["newTab", ""]])]).keys;
    expect(chordFor(press("ctrl+shift+e"), false, keys)).toEqual({ kind: "command", id: "closePane" });
    expect(chordFor(press("ctrl+shift+t"), false, keys)).toBeNull();
    // Every way of the zoom's chord goes with its command.
    const smaller = resolve([new Map([["fontBigger", ""]])]).keys;
    expect(chordFor({ key: "+", code: "NumpadAdd", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }, false, smaller)).toBeNull();
  });

  it("on the Mac it is developed on, with ⌘ for Ctrl", () => {
    const keys = resolve([new Map([["focusBack", "ctrl+alt+shift+b"]])]).keys;
    expect(chordFor(press("ctrl+alt+shift+b", true), true, keys)).toEqual({ kind: "command", id: "focusBack" });
    expect(chordFor(press("ctrl+alt+[", true), true, keys)).toBeNull();
    expect(chordFor(press("ctrl+alt+]", true), true, keys)).toEqual({ kind: "focusForward" });
  });
});

describe("AltGr, which Windows sends as Ctrl and Alt", () => {
  afterEach(() => useLayout(undefined));

  /** A key with AltGr held, as Chromium has it on a layout that has AltGr. */
  const altGr = (code: string, key: string, shiftKey = false): KeyLike => ({
    key,
    code,
    ctrlKey: true,
    altKey: true,
    shiftKey,
    metaKey: false,
    getModifierState: (modifier) => modifier === "AltGraph",
  });

  it("types the character the layout has on the key, and is no chord", () => {
    // German: ~ is AltGr on the key of Ctrl+Alt+].
    useLayout(new Map([["BracketLeft", "ü"], ["BracketRight", "+"], ["KeyF", "f"], ["KeyT", "t"], ["KeyQ", "q"]]));
    expect(shortcut(altGr("BracketRight", "~"))).toBeNull();
    expect(keyOfEvent(altGr("BracketRight", "~"))).toBeNull();
    // Spanish: [ and ] are AltGr on the keys of Ctrl+Alt+[ and ].
    useLayout(new Map([["BracketLeft", "`"], ["BracketRight", "+"]]));
    expect(shortcut(altGr("BracketLeft", "["))).toBeNull();
    expect(shortcut(altGr("BracketRight", "]"))).toBeNull();
    // ABNT2: ª is AltGr on the key of Ctrl+Alt+].
    useLayout(new Map([["BracketLeft", "´"], ["BracketRight", "["]]));
    expect(shortcut(altGr("BracketRight", "ª"))).toBeNull();
  });

  it("is the chord on a key that has no character with AltGr, which comes as its own", () => {
    useLayout(new Map([["BracketLeft", "ü"], ["KeyF", "f"], ["KeyT", "t"]]));
    expect(shortcut(altGr("BracketLeft", "ü"))).toEqual({ kind: "focusBack" });
    expect(shortcut(altGr("KeyF", "f"))).toEqual({ kind: "findOnScreen" });
    expect(shortcut(altGr("KeyT", "T", true))).toEqual({ kind: "reopenTab" });
    // A dead key says no character: the ABNT2's ´, under Ctrl+Alt+[.
    useLayout(new Map([["BracketLeft", "´"]]));
    expect(shortcut(altGr("BracketLeft", "Dead"))).toEqual({ kind: "focusBack" });
  });

  it("is the chord where it cannot tell: no layout, or Shift on a key that is not a letter", () => {
    expect(shortcut(altGr("BracketRight", "~"))).toEqual({ kind: "focusForward" });
    useLayout(new Map([["BracketRight", "["]]));
    expect(keyOfEvent(altGr("BracketRight", "{", true))).toBe("ctrl+alt+shift+]");
  });

  it("is no AltGr without it, nor on the Mac it is developed on", () => {
    useLayout(new Map([["BracketRight", "+"]]));
    expect(shortcut({ ...altGr("BracketRight", "~"), getModifierState: () => false })).toEqual({ kind: "focusForward" });
    expect(shortcut({ ...altGr("BracketRight", "~"), ctrlKey: false, metaKey: true }, true)).toEqual({ kind: "focusForward" });
  });

  it("takes from a key given to a command what AltGr types, and leaves it the chord when AltGr types nothing there", () => {
    useLayout(new Map([["KeyQ", "q"]]));
    const keys = resolve([new Map([["splitRight", "ctrl+alt+q"]])]).keys;
    expect(chordFor(altGr("KeyQ", "@"), false, keys)).toBeNull();
    expect(chordFor(altGr("KeyQ", "q"), false, keys)).toEqual({ kind: "command", id: "splitRight" });
  });
});

describe("the file written", () => {
  it("changes the entries chosen and keeps every other one as it was, by hand or not", () => {
    const before = '{"zzz": 1, "splitRight": "ctrl+shift+k", "closeTab": "bad key"}';
    expect(JSON.parse(editFile(before, { splitRight: null, splitDown: "" }) as string)).toEqual({ zzz: 1, closeTab: "bad key", splitDown: "" });
  });

  it("starts one where there is none, and leaves alone one that does not read", () => {
    expect(editFile(null, { newTab: "ctrl+alt+t" })).toBe('{\n  "newTab": "ctrl+alt+t"\n}\n');
    expect(editFile("{oops", { newTab: "ctrl+alt+t" })).toEqual({ unreadable: "não é JSON" });
  });
});
