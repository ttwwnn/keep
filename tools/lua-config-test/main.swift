// The app's reading of config.lua (apps/macos/Sources/Keep/Model/LuaConfig.swift), built with that file and nothing
// else: the answer of `keep lua conferir --json`, the footer's line, what `keep lua rodar` says, the theme and font laid
// over the palette's, the files' marks and the runner's waits. Every expected value is written out by hand.
import Foundation

var failures = 0
func check(_ what: String, _ got: String, _ wanted: String) {
    if got == wanted {
        print("  ok    \(what)")
    } else {
        print("  FAIL  \(what): wanted \(wanted), got \(got)")
        failures += 1
    }
}
func show(_ value: String?) -> String { value ?? "nil" }
func show(_ value: Double?) -> String { value.map { String(format: "%g", $0) } ?? "nil" }
func show(_ look: TerminalLook) -> String {
    "\(show(look.theme))/\(show(look.fontFamily))/\(show(look.fontSize))"
}
func reading(_ json: String) -> LuaReading? { LuaReading.parse(Data(json.utf8)) }

print("the answer of keep lua conferir --json")
let full = reading("""
    {"ok":false,"arquivo":"/u/.config/keep/config.lua","existe":true,
     "config":{"tema":"Nord","fonte":{"familia":"JetBrains Mono","tamanho":14},"atalhos":{"splitRight":"cmd+e","closePane":""}},
     "layouts":[{"workspace":"api","abas":2}],"eventos":{},"modulos":["/u/.config/keep/tema.lua"],
     "problemas":["keep.config.cor: campo desconhecido"]}
    """)
check("read", full == nil ? "nil" : "read", "read")
if let full {
    check("the file", full.file, "/u/.config/keep/config.lua")
    check("ran", "\(full.exists) \(full.ran)", "true true")
    check("theme", show(full.theme), "Nord")
    check("font", "\(show(full.fontFamily)) \(show(full.fontSize))", "JetBrains Mono 14")
    check("shortcuts, one without a key", full.shortcuts.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }
        .joined(separator: " "), "closePane= splitRight=cmd+e")
    check("a layout is work for the runner", "\(full.automates)", "true")
    check("modules", full.modules.joined(separator: " "), "/u/.config/keep/tema.lua")
    check("problems", full.problems.joined(separator: " | "), "keep.config.cor: campo desconhecido")
}
let pair = reading("""
    {"arquivo":"/c.lua","existe":true,"config":{"tema":{"escuro":"Catppuccin Mocha","claro":"Catppuccin Latte"},
     "fonte":{"tamanho":16.25},"atalhos":{}},"layouts":[],"eventos":{"comando_terminou":2},"modulos":[],"problemas":[]}
    """)
check("a pair, as Ghostty names it", show(pair?.theme), "dark:Catppuccin Mocha,light:Catppuccin Latte")
check("a size with a fraction, no family", "\(show(pair?.fontFamily)) \(show(pair?.fontSize))", "nil 16.25")
check("a function for an event is work for the runner", "\(pair?.automates ?? false)", "true")
let broken = reading("""
    {"arquivo":"/c.lua","existe":true,"config":null,"layouts":[],"eventos":{},"modulos":[],
     "problemas":["config.lua:2: unexpected symbol near <eof>"]}
    """)
check("a file that did not run: nothing taken", "\(broken?.ran ?? true) \(show(broken?.theme))", "false nil")
let none = reading("""
    {"ok":true,"arquivo":"/c.lua","existe":false,"config":{},"layouts":[],"eventos":{},"modulos":[],"problemas":[]}
    """)
check("no file: ran, nothing to run", "\(none?.exists ?? true) \(none?.ran ?? false) \(none?.automates ?? true)",
      "false true false")
let older = reading("""
    {"arquivo":"/c.lua","existe":true,"config":{"atalhos":{}},"problemas":[]}
    """)
check("an older core: no modules, nothing to run", "\(older?.modules.count ?? -1) \(older?.automates ?? true)", "0 false")
check("not the answer", "\(reading("não há config.lua") == nil) \(reading("{\"ok\":true}") == nil)", "true true")

print("the theme names to look for")
check("one", LuaReading.themeNames("Nord").joined(separator: "|"), "Nord")
check("a pair", LuaReading.themeNames("dark:Catppuccin Mocha,light:Catppuccin Latte").joined(separator: "|"),
      "Catppuccin Mocha|Catppuccin Latte")

print("the footer's line")
let file = "/u/.config/keep/config.lua"
check("nothing wrong", show(LuaReading.line([], file: file)), "nil")
check("an entry of keep.config, with the file", show(LuaReading.line(["keep.config.cor: campo desconhecido"], file: file)),
      "config.lua: keep.config.cor: campo desconhecido")
check("a Lua error names it already", show(LuaReading.line(["config.lua:3: attempt to call a nil value"], file: file)),
      "config.lua:3: attempt to call a nil value")
check("a module's error too", show(LuaReading.line(["tema.lua:1: boom"], file: file)), "tema.lua:1: boom")
check("the file's whole path, its name", show(LuaReading.line(["\(file): passou de 5 s rodando (ao aba_nova)"], file: file)),
      "config.lua: passou de 5 s rodando (ao aba_nova)")
check("how many more", show(LuaReading.line(["config.lua:3: a", "keep.config.b: c", "keep.config.d: e"], file: file)),
      "config.lua:3: a (e mais 2)")

print("what keep lua rodar says")
check("a function's error", show(LuaReading.runnerProblem("keep lua rodar: config.lua:10: keep.rodar: falhou (ao aba_nova)")),
      "config.lua:10: keep.rodar: falhou (ao aba_nova)")
check("what the file prints is not a problem", show(LuaReading.runnerProblem("olá do config.lua")), "nil")
check("nothing after the name", show(LuaReading.runnerProblem("keep lua rodar: ")), "nil")

print("the file's theme and font over the palette's")
let palette = TerminalLook(theme: "Dracula", fontFamily: "Menlo", fontSize: 18)
var step = TerminalLook.merge(current: palette, applied: TerminalLook(),
                              file: TerminalLook(theme: "Nord", fontFamily: nil, fontSize: 14))
check("what the file names wins", show(step.next), "Nord/Menlo/14")
check("and is the file's", show(step.applied), "Nord/nil/14")
step = TerminalLook.merge(current: step.next, applied: step.applied, file: TerminalLook(theme: nil, fontSize: 14))
check("a theme the file no longer names goes back to unset", show(step.next), "nil/Menlo/14")
check("and is the file's no more", show(step.applied), "nil/nil/14")
step = TerminalLook.merge(current: TerminalLook(theme: nil, fontFamily: "Menlo", fontSize: 15.4),
                          applied: step.applied, file: TerminalLook())
check("a size zoomed since stays the zoom's", show(step.next), "nil/Menlo/15.4")
check("nothing is the file's", show(step.applied), "nil/nil/nil")
step = TerminalLook.merge(current: TerminalLook(theme: "Nord"), applied: TerminalLook(theme: "Nord"),
                          file: TerminalLook(theme: "Nordd"), kept: [\TerminalLook.theme])
check("a theme this Mac does not have changes nothing", show(step.next), "Nord/nil/nil")
check("and what the file gave stays its", show(step.applied), "Nord/nil/nil")
step = TerminalLook.merge(current: palette, applied: TerminalLook(), file: TerminalLook())
check("a file that names nothing leaves the palette's", show(step.next), "Dracula/Menlo/18")

print("the files' marks")
let folder = NSTemporaryDirectory() + "keep-lua-config-test-\(getpid())"
try? FileManager.default.removeItem(atPath: folder)
try! FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
let config = folder + "/config.lua"
check("a file not there", show(LuaFiles.marks([config])[0]), "nil")
try! "keep.config.tema = 'Nord'".write(toFile: config, atomically: false, encoding: .utf8)
// A whole second: a time with a fraction is not always set back as it was read.
let then = Date(timeIntervalSince1970: 1_790_000_000)
try! FileManager.default.setAttributes([.modificationDate: then], ofItemAtPath: config)
let first = LuaFiles.marks([config])[0]
check("made", first == nil ? "nil" : "a mark", "a mark")
check("the same file, the same mark", "\(LuaFiles.marks([config])[0] == first)", "true")
// Saved the way editors save — another file put in its place —, the same size and the same time: still another mark.
let saved = folder + "/config.lua.novo"
try! "keep.config.tema = 'Zoom'".write(toFile: saved, atomically: false, encoding: .utf8)
try! FileManager.default.setAttributes([.modificationDate: then], ofItemAtPath: saved)
_ = rename(saved, config)
check("saved in place of the old one, same size and time", "\(LuaFiles.marks([config])[0] == first)", "false")
try? FileManager.default.removeItem(atPath: folder)

print("the runner's waits")
var waits = RunnerBackoff()
check("longer each stop", [0, 0, 0, 0, 0, 0, 0].map { show(waits.stopped(after: $0)) }.joined(separator: " "),
      "1 2 5 10 30 60 60")
check("the shortest again after a minute running", show(waits.stopped(after: 61)), "1")
check("and longer again from there", show(waits.stopped(after: 3)), "2")

print(failures == 0 ? "all ok" : "\(failures) failed")
exit(failures == 0 ? 0 : 1)
