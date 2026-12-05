// The keyboard's copy mode (apps/macos/Sources/Keep/Model/CopyMode.swift, compiled on its own by
// tools/copy-mode-test.sh), run through the cases the Windows app's copyMode.test.ts runs too
// (apps/windows/src/copyMode.cases.json), and then what only the Mac does: cutting a terminal's text into rows by
// how many cells each character takes.
import Foundation

var failures = 0, cases = 0
func check(_ ok: Bool, _ name: String, _ detail: @autoclosure () -> String = "") {
    cases += 1
    if ok { print("ok    \(name)") } else { failures += 1; print("FAIL  \(name) \(detail())") }
}

/// `3w<C-v>j<Esc>` as keys.
func keys(_ notation: String) -> [CopyMode.Key] {
    var out: [CopyMode.Key] = []
    var chars = Array(notation)[...]
    let named: [String: CopyMode.Key] = [
        "Esc": .escape, "CR": .enter, "BS": .backspace, "Up": .up, "Down": .down, "Left": .left, "Right": .right,
        "PageUp": .pageUp, "PageDown": .pageDown, "Home": .home, "End": .end,
    ]
    while let c = chars.first {
        chars = chars.dropFirst()
        if c == "<", let close = chars.firstIndex(of: ">") {
            let name = String(chars[chars.startIndex..<close])
            chars = chars[chars.index(after: close)...]
            if name.hasPrefix("C-") { out.append(.control(String(name.dropFirst(2)).lowercased())) }
            else if let key = named[name] { out.append(key) }
            continue
        }
        out.append(.text(String(c)))
    }
    return out
}

let path = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "apps/windows/src/copyMode.cases.json"
guard let data = FileManager.default.contents(atPath: path),
      let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      let buffers = root["buffers"] as? [String: [String: Any]],
      let list = root["cases"] as? [[String: Any]]
else {
    print("FAIL  could not read \(path)")
    exit(1)
}

func rows(_ buffer: [String: Any]) -> [CopyMode.Row] {
    (buffer["rows"] as? [Any] ?? []).map { item in
        if let text = item as? String { return CopyMode.Row(cells: text.map(String.init)) }
        let object = item as? [String: Any] ?? [:]
        let cells = (object["cells"] as? [String]) ?? (object["cells"] as? String).map { $0.map(String.init) } ?? []
        return CopyMode.Row(cells: cells, wrapped: object["wrapped"] as? Bool ?? false)
    }
}

for c in list {
    let name = c["name"] as? String ?? "?"
    guard let buffer = buffers[c["buffer"] as? String ?? ""], let at = c["at"] as? [Int] else {
        check(false, name, "malformed case")
        continue
    }
    var mode = CopyMode(
        rows: rows(buffer), columns: buffer["columns"] as? Int ?? 80, height: buffer["height"] as? Int ?? 24,
        cursor: .init(row: at[0], col: at[1]), top: c["top"] as? Int ?? 0)
    var effect = CopyMode.Effect.none
    for key in keys(c["keys"] as? String ?? "") {
        effect = mode.press(key)
        if effect != .none { break }
    }
    var problems: [String] = []
    if let want = c["cursor"] as? [Int], [mode.cursor.row, mode.cursor.col] != want {
        problems.append("cursor \([mode.cursor.row, mode.cursor.col]) != \(want)")
    }
    if let want = c["top_after"] as? Int, mode.top != want { problems.append("top \(mode.top) != \(want)") }
    if let want = c["selection"] as? String, "\(mode.selection)" != want {
        problems.append("selection \(mode.selection) != \(want)")
    }
    if let want = c["status"] as? String, mode.status != want { problems.append("status \(mode.status) != \(want)") }
    if let want = c["copy"] as? String, effect != .copy(want) { problems.append("effect \(effect) != copy(\(want))") }
    if c["exit"] as? Bool == true, effect != .exit { problems.append("effect \(effect) != exit") }
    if c["copy"] == nil, c["exit"] == nil, effect != .none { problems.append("left the mode: \(effect)") }
    check(problems.isEmpty, name, problems.joined(separator: "; "))
}

// Only the Mac cuts rows out of the terminal's text itself (the Windows app reads xterm's cells).
let cut = CopyMode.rows(of: "abcdef\n日本語x\n", columns: 4)
check(cut.map(\.cells) == [["a", "b", "c", "d"], ["e", "f"], ["日", "", "本", ""], ["語", "", "x"], []],
      "a line is cut every four cells, a wide character taking two", "\(cut.map(\.cells))")
check(cut.map(\.wrapped) == [true, false, true, false, false], "the cut rows wrap into one another",
      "\(cut.map(\.wrapped))")
let marks = CopyMode.rows(of: "e\u{301}x", columns: 10)
check(marks.first?.cells == ["e\u{301}", "x"], "a joining mark stays with its letter", "\(marks.first?.cells ?? [])")
check(CopyMode.width("a") == 1 && CopyMode.width("日") == 2 && CopyMode.width("😀") == 2
      && CopyMode.width("─") == 1 && CopyMode.width("é") == 1, "widths")
let ten = CopyMode.rows(of: "0123456789", columns: 10)
check(ten.count == 1 && ten[0].wrapped == false, "a line that fills the row exactly is not cut", "\(ten)")

print("\(cases - failures)/\(cases) ok")
exit(failures == 0 ? 0 : 1)
