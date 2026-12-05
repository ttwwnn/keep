// The keyboard's model on the Mac — the shortcuts file's grammar, what a command's key may not be, how a key is drawn
// (apps/macos/Sources/Keep/Model/Shortcuts.swift) and the window's focus history (Model/FocusHistory.swift), compiled
// on their own by tools/atalhos-test.sh — through the cases the Windows app and the core run too
// (apps/windows/src/atalhos.cases.json and focusHistory.cases.json), and then what only the Mac does with them:
// reading and writing its atalhos.json.
import Foundation

var failures = 0, cases = 0
func check(_ ok: Bool, _ name: String, _ detail: @autoclosure () -> String = "") {
    cases += 1
    if ok { print("ok    \(name)") } else { failures += 1; print("FAIL  \(name) \(detail())") }
}

func load(_ path: String) -> [String: Any] {
    guard let data = FileManager.default.contents(atPath: path),
          let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    else {
        print("FAIL  could not read \(path)")
        exit(1)
    }
    return root
}

let arguments = CommandLine.arguments
let shortcuts = load(arguments.count > 1 ? arguments[1] : "apps/windows/src/atalhos.cases.json")
let history = load(arguments.count > 2 ? arguments[2] : "apps/windows/src/focusHistory.cases.json")

func parsed(_ text: String) -> Chord? { (try? Chord.parse(text)) ?? nil }

// The commands and their keys: the same names and the same defaults as the file says.
let listed = (shortcuts["comandos"] as? [String: Any])?["mac"] as? [String: String] ?? [:]
check(Set(listed.keys) == Set(Command.allCases.map(\.id)), "the Mac's commands are the ones the cases list",
      "only in the cases: \(Set(listed.keys).subtracting(Command.allCases.map(\.id)).sorted()), "
      + "only here: \(Set(Command.allCases.map(\.id)).subtracting(listed.keys).sorted())")
for command in Command.allCases {
    let own = Shortcuts.defaults[command]
    check(own == listed[command.id], "\(command.id) answers to “\(listed[command.id] ?? "?")”", "here: \(own ?? "none")")
    if let own, !own.isEmpty {
        check(parsed(own)?.text == own, "\(command.id)'s key is written the way the file writes it")
        if let chord = parsed(own) {
            check(Shortcuts.refusal(of: chord, for: command) == nil, "\(command.id) may keep its own key")
        }
    }
}
let defaults = Command.allCases.compactMap { Shortcuts.defaultChord($0) }
check(Set(defaults).count == defaults.count, "no two commands share a key")

// The grammar.
for c in shortcuts["leitura"] as? [[String: String]] ?? [] {
    let text = c["texto"] ?? ""
    do {
        let chord = try Chord.parse(text)
        if let wanted = c["erro"] {
            check(false, "“\(text)” is refused (\(wanted))", "read as \(chord?.text ?? "none")")
        } else {
            check((chord?.text ?? "") == c["tecla"], "“\(text)” reads as “\(c["tecla"] ?? "")”", "\(chord?.text ?? "")")
        }
    } catch {
        let code = (error as? Chord.Problem)?.rawValue ?? "\(error)"
        check(code == c["erro"], "“\(text)” is refused (\(c["erro"] ?? "should read as \(c["tecla"] ?? "")"))", code)
    }
}

// What a key may not be.
let mine = (shortcuts["recusas"] as? [[String: String]] ?? []).filter { $0["plataforma"] == "mac" }
for c in mine {
    let key = c["tecla"] ?? ""
    let why = parsed(key)?.refusal?.rawValue
    check(why == c["por"], "\(key) is refused: \(c["por"] ?? "")", why ?? "accepted")
}
let system = Set(mine.filter { $0["por"] == "sistema" }.compactMap { $0["tecla"] })
let fixed = Set(mine.filter { $0["por"] == "keep" }.compactMap { $0["tecla"] })
check(Chord.system == system, "the macOS's keys are the cases' whole list",
      "only in the cases: \(system.subtracting(Chord.system).sorted()), only here: \(Chord.system.subtracting(system).sorted())")
check(Chord.fixed == fixed, "Keep's fixed keys are the cases' whole list",
      "only in the cases: \(fixed.subtracting(Chord.fixed).sorted()), only here: \(Chord.fixed.subtracting(fixed).sorted())")
for c in (shortcuts["aceitas"] as? [[String: String]] ?? []) where c["plataforma"] == "mac" {
    let key = c["tecla"] ?? ""
    let chord = parsed(key)
    check(chord != nil && chord?.refusal == nil, "\(key) may be a command's", chord?.refusal?.rawValue ?? "")
}

// How a key is drawn.
for c in (shortcuts["exibir"] as? [[String: Any]] ?? []) where c["plataforma"] as? String == "mac" {
    let key = c["tecla"] as? String ?? ""
    let wanted = c["teclas"] as? [String] ?? []
    check(parsed(key)?.caps == wanted, "\(key) is drawn \(wanted.joined())", parsed(key)?.caps.joined() ?? "unread")
}

// The focus history.
for c in history["casos"] as? [[String: Any]] ?? [] {
    let name = c["nome"] as? String ?? "?"
    var path = FocusHistory<String>(limit: c["limite"] as? Int ?? 100)
    var shown: String?
    var closed: Set<String> = []
    var problems: [String] = []
    for (n, step) in (c["passos"] as? [[Any]] ?? []).enumerated() {
        let verb = step.first as? String ?? ""
        let place = step.count > 1 ? step[1] as? String : nil
        switch verb {
        case "visita":
            path.visit(place ?? "")
            shown = place
        case "fecha":
            closed.insert(place ?? "")
        case "volta", "avança":
            let went = path.step(verb == "volta" ? -1 : 1, from: shown) { !closed.contains($0) }
            if went != place { problems.append("step \(n + 1) (\(verb)): \(went ?? "nowhere") != \(place ?? "nowhere")") }
            if let went { shown = went }
        default:
            problems.append("step \(n + 1): unknown verb \(verb)")
        }
    }
    check(problems.isEmpty, "focus history: \(name)", problems.joined(separator: "; "))
}

// Only the Mac's: reading its atalhos.json and writing it back.
func key(_ text: String) -> Chord { parsed(text)! }
var read = Shortcuts.reading(["splitRight": "cmd+e"])
check(read.chord(for: .splitRight) == key("cmd+e") && read.command(answering: key("cmd+d")) == nil
      && read.problems.isEmpty, "a key chosen in the file replaces the default, which answers to nothing then")
read = Shortcuts.reading(["splitDown": "cmd+d"])
check(read.chord(for: .splitDown) == key("cmd+d") && read.chord(for: .splitRight) == nil
      && read.command(answering: key("shift+cmd+d")) == nil, "a default taken by another command leaves its own without one")
read = Shortcuts.reading(["splitDown": "cmd+d", "splitRight": "shift+cmd+d"])
check(read.chord(for: .splitDown) == key("cmd+d") && read.chord(for: .splitRight) == key("shift+cmd+d")
      && read.problems.isEmpty, "two defaults swapped")
read = Shortcuts.reading(["newTab": "", "newWindow": false])
check(read.chord(for: .newTab) == nil && read.chord(for: .newWindow) == nil && read.problems.isEmpty,
      "\"\" and false leave a command without a key")
read = Shortcuts.reading(["newTab": "cmd+q", "newWindow": "cmd+e", "reopenClosedTab": "cmd+e", "nothing": "cmd+y",
                          "copyMode": "cmd+enterr", "fontReset": true, "splitRight": 3])
check(read.chord(for: .newTab) == key("cmd+t") && read.chord(for: .newWindow) == key("cmd+e")
      && read.chord(for: .reopenClosedTab) == key("shift+cmd+t") && read.chord(for: .copyMode) == key("shift+cmd+c")
      && read.chord(for: .fontReset) == nil && read.chord(for: .splitRight) == key("cmd+d"),
      "what cannot be used is left out, and the command keeps its own key", "\(read)")
check(read.problems.count == 6, "and each is said", read.problems.joined(separator: " | "))
check(read.problems.first?.contains("nothing") == true, "an unknown name is said first", read.problems.first ?? "")
read = Shortcuts.reading(["killWorkspace": "ctrl+cmd+k"])
check(read.chord(for: .killWorkspace) == key("ctrl+cmd+k"), "a command that does not undo may have a key")
read = Shortcuts.reading(["fontSmaller": "CMD + -"])
check(read.chord(for: .fontSmaller) == key("cmd+-") && read.problems.isEmpty, "the file may write a key its own way")

// config.lua's keys, under the file's (docs/lua.md).
func layered(lua: [String: Any], file: [String: Any]) -> Shortcuts {
    var both = Shortcuts.reading(file)
    both.lua = Shortcuts.reading(lua).chosen
    return both
}
read = layered(lua: ["splitRight": "cmd+e", "closePane": "alt+cmd+x"], file: ["closePane": "alt+cmd+y"])
check(read.chord(for: .splitRight) == key("cmd+e") && read.chord(for: .closePane) == key("alt+cmd+y")
      && read.command(answering: key("cmd+d")) == nil, "config.lua's key replaces the default, and the file's beats it")
read = layered(lua: ["newTab": "cmd+d"], file: [:])
check(read.chord(for: .newTab) == key("cmd+d") && read.chord(for: .splitRight) == nil,
      "a default config.lua gives another command is taken from its own")
read = layered(lua: ["splitRight": "cmd+e"], file: ["closePane": "cmd+e"])
check(read.chord(for: .closePane) == key("cmd+e") && read.chord(for: .splitRight) == nil,
      "a key the file gives another command is that one's")
read = layered(lua: ["splitRight": ""], file: [:])
check(read.chord(for: .splitRight) == nil, "\"\" in config.lua leaves a command without a key")

var file: [String: Any] = ["someone": "else", "newTab": "cmd+e"]
file = Shortcuts.writing(file, .newTab, key("cmd+t"))
check(file["newTab"] == nil && file["someone"] as? String == "else",
      "choosing a command's own key again takes it out of the file, and leaves the rest")
file = Shortcuts.writing(file, .splitRight, nil)
check(file["splitRight"] as? String == "", "no key is written as \"\"")
file = Shortcuts.writing(file, .closeTab, nil)
check(file["closeTab"] == nil, "a command that never had a key, left without one, is not written")
file = Shortcuts.writing(file, .closeTab, key("alt+cmd+w"))
check(file["closeTab"] == nil, "a key that may not be a command's is not written")
file = Shortcuts.writing(file, .closeTab, key("alt+cmd+x"))
check(file["closeTab"] as? String == "alt+cmd+x", "a key is written as the file spells it")

// The cursor's effects: the eight, each a whole shader for libghostty, written out for tools/atalhos-test.sh to
// compile against libghostty's own prefix.
check(CursorEffect.allCases.map(\.rawValue) == ["warp", "sweep", "comet", "blaze", "tapered", "rainbow", "gradient", "frozen"],
      "the eight cursor effects", "\(CursorEffect.allCases)")
for effect in CursorEffect.allCases {
    let source = effect.source
    check(source.components(separatedBy: "void mainImage(").count == 2, "\(effect.title) has one mainImage")
    // Only for a moment after a jump, and never in a pane without the keyboard: every effect asks `keepLeft`, which
    // the part they share defines — so once there, and called at least once more.
    let asks = source.components(separatedBy: "keepLeft(").count - 1
    check(asks >= 2, "\(effect.title) only draws after the cursor jumps", "keepLeft( appears \(asks) time(s)")
}
if arguments.count > 3 {
    let directory = URL(fileURLWithPath: arguments[3], isDirectory: true)
    for effect in CursorEffect.allCases {
        let lines = effect.configLines(writingInto: directory)
        let written = directory.appendingPathComponent("cursor-\(effect.rawValue).glsl")
        check(lines == ["custom-shader = \(written.path)"]
              && (try? String(contentsOf: written, encoding: .utf8)) == effect.source,
              "\(effect.title) is written where the config line says")
    }
}

print("\(cases - failures)/\(cases) ok")
exit(failures == 0 ? 0 : 1)
