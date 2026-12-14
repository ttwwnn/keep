// Voice dictation's text (apps/macos/Sources/Keep/Model/DictationText.swift, compiled on its own by
// tools/dictation-test.sh): each guess replaces the last one, a finished utterance stays, what was there before is
// never erased, no line break is ever typed, and it goes off after a minute of silence.
import Foundation

var failures = 0, cases = 0
func check(_ ok: Bool, _ name: String, _ detail: @autoclosure () -> String = "") {
    cases += 1
    if ok { print("ok    \(name)") } else { failures += 1; print("FAIL  \(name) \(detail())") }
}

/// A prompt the edits land on, as a terminal's line editor takes them, with the text the person had written before.
struct Prompt {
    var line: String
    let before: String
    init(_ before: String) { line = before; self.before = before }
    mutating func apply(_ edit: DictationText.Edit) {
        line = String(line.dropLast(edit.erase)) + edit.type
    }
}

func run(_ before: String, _ hearings: [(String, Bool)]) -> (Prompt, [DictationText.Edit]) {
    var text = DictationText(at: 0)
    var prompt = Prompt(before)
    var edits: [DictationText.Edit] = []
    for (i, (heard, final)) in hearings.enumerated() {
        let edit = text.hear(heard, final: final, at: TimeInterval(i))
        edits.append(edit)
        prompt.apply(edit)
    }
    return (prompt, edits)
}

// Each guess replaces the one before, only as far as they differ.
do {
    let (prompt, edits) = run("", [("olá", false), ("olá mundo", false), ("olá mundial", false)])
    check(prompt.line == "olá mundial", "a guess replaces the one before", "got \(prompt.line.debugDescription)")
    check(edits[1] == .init(erase: 0, type: " mundo") && edits[2] == .init(erase: 1, type: "ial"),
          "only what differs is erased and typed", "got \(edits)")
}

// The final one stays; the next utterance starts after a space and does not touch it.
do {
    let (prompt, _) = run("", [("ola", false), ("Olá.", true), ("tudo", false), ("tudo bem", false), ("Tudo bem?", true)])
    check(prompt.line == "Olá. Tudo bem?", "a finished utterance stays, the next follows a space",
          "got \(prompt.line.debugDescription)")
}

// A task that goes on guessing at all it heard, and one that starts each utterance afresh, type the same.
do {
    let whole = run("", [("Olá.", true), ("Olá. Tudo", false), ("Olá. Tudo bem?", true)]).0.line
    let afresh = run("", [("Olá.", true), ("Tudo", false), ("Tudo bem?", true)]).0.line
    check(whole == "Olá. Tudo bem?" && afresh == whole, "an utterance the task repeats is not typed twice",
          "got \(whole.debugDescription) and \(afresh.debugDescription)")
    var text = DictationText(at: 0)
    var prompt = Prompt("")
    prompt.apply(text.hear("Olá.", final: true, at: 0))
    text.newTask()
    prompt.apply(text.hear("Olá. De novo", final: false, at: 1))
    check(prompt.line == "Olá. Olá. De novo", "a new task owes nothing to the one before", "got \(prompt.line.debugDescription)")
}

// What the person had written is never erased, however the guesses change.
do {
    let before = "git commit -m "
    let (prompt, _) = run(before, [("corrige", false), ("c", false), ("", false), ("Corrige o teste.", true),
                                   ("e", false), ("", true)])
    check(prompt.line.hasPrefix(before), "what was written before stays", "got \(prompt.line.debugDescription)")
    check(prompt.line == before + "Corrige o teste.", "an utterance taken back leaves nothing of itself",
          "got \(prompt.line.debugDescription)")
}

// Typed, never run: no line break nor control character ever reaches the tab.
do {
    let (prompt, _) = run("", [("um\ndois", false), ("um\ndois\r\ttrês\u{1b}", true)])
    check(!prompt.line.contains { $0.isNewline || $0.unicodeScalars.contains { $0.value < 0x20 } },
          "no line break nor control character is typed", "got \(prompt.line.debugDescription)")
    check(prompt.line == "um dois  três", "a line break said is a space", "got \(prompt.line.debugDescription)")
}

// Accents as one character each, however the recognizer spells them.
do {
    var text = DictationText(at: 0)
    let first = text.hear("cafe\u{301}", final: false, at: 0)
    let second = text.hear("café com", final: false, at: 1)
    // A terminal's line editor erases one code point per backspace: "é" must go as one, not "e" and an accent.
    check(first.type.unicodeScalars.count == 4 && second == .init(erase: 0, type: " com"), "an accent is one character",
          "got \(first), \(second)")
}

// Off after a minute of silence, counted from the last thing heard.
do {
    var text = DictationText(at: 100)
    check(!text.silent(at: 159) && text.silent(at: 160), "a minute of silence turns it off")
    _ = text.hear("oi", final: false, at: 150)
    check(!text.silent(at: 200) && text.silent(at: 210), "hearing something starts the minute again")
}

print("\(cases - failures)/\(cases) passed")
exit(failures == 0 ? 0 : 1)
