import Foundation

// CodexRules (apps/macos/Sources/Keep/UI/CodexRules.swift) against screens read off a real Codex 0.173 and Claude
// Code 2.1.337 in Keep (06/12 and 09/12/2026), cut to what matters.
var failed = 0
func check(_ name: String, _ got: (above: Int, below: Int)?, _ want: (Int, Int)?) {
    let same = got.map { [$0.above, $0.below] } == want.map { [$0.0, $0.1] }
    print(same ? "ok   \(name)" : "FAIL \(name): \(String(describing: got)) != \(String(describing: want))")
    if !same { failed += 1 }
}
/// The rows a screen of `lines` gives, with the rows past the text empty, as the terminal reads them.
var reads = 0
func checkReads(_ name: String, _ want: Int) {
    print(reads == want ? "ok   \(name)" : "FAIL \(name): \(reads) rows read, not \(want)")
    if reads != want { failed += 1 }
}
func on(_ lines: [String], height: Int? = nil, cursor: Int?) -> (above: Int, below: Int)? {
    reads = 0
    return CodexRules.rows(height: height ?? lines.count, cursor: cursor) { i in
        reads += 1
        return i < lines.count ? lines[i] : ""
    }
}

let conversation = [
    "  >_ OpenAI Codex (v0.173.0)",
    "",
    "› Amostra visual. Responda com uma frase curta, uma lista de",
    "  dois itens, uma tabela de duas colunas.",
    "",
    "• Esta é uma amostra visual.",
    "",
    "  Worked for 4s • 16:40",
]
let box = ["", "› Ask Codex to do anything", ""]
let footer = ["  GPT-6.2-Sol low · /tmp/conversa", "  ← for agents · ? for shortcuts"]

let idle = conversation + box + footer
check("the box at the foot of the screen", on(idle, cursor: 9), (8, 10))
check("rows at the end left out of the text", on(idle, height: idle.count + 1, cursor: 9), (8, 10))
check("where the cursor is not known: no rules", on(idle, cursor: nil), nil)

let draft = conversation + ["", "› uma linha comprida que o Codex", "  quebra em duas", ""] + footer
check("a draft of two rows: the rules go round both", on(draft, cursor: 10), (8, 11))
check("the same with the cursor on the draft's first row", on(draft, cursor: 9), (8, 11))

// A new conversation: Codex keeps its box at the foot of the screen, under empty rows.
let fresh = ["", "  >_ OpenAI Codex (v0.173.0)", "     /tmp/conversa"] + Array(repeating: "", count: 17)
    + box + ["  ? for shortcuts"]
check("a new conversation", on(fresh, cursor: 21), (20, 22))

// The person's message up in the conversation starts with `›` too: with the box gone (a question on screen, or Codex
// gone and the shell's prompt under a short answer) there must be no rules round the message.
let question = conversation + ["", "  Would you like to run the following command?", "", "› 1. Yes, proceed (y)",
    "  2. No, and tell Codex what to do differently (esc)", "", "  Press enter to confirm or esc to cancel"]
check("a question in place of the box: no rules", on(question, cursor: 2), nil)
check("the cursor on the question's choice: no rules", on(question, cursor: 11), nil)
let message = ["", "› Amostra visual.", ""] + Array(repeating: "• uma linha da resposta", count: 8)
check("the person's message with the conversation under it: no rules", on(message, cursor: 1), nil)
let gone = conversation + ["", "› oi", "", "• Olá!", "", "Token usage: total=10", "To continue this session, run codex resume 01",
    "pessoa@mac conversa % "]
check("Codex gone, the cursor at the shell's prompt: no rules", on(gone, cursor: gone.count - 1), nil)

// Claude Code draws its own rules; a shell draws none. Either costs the cursor's row alone.
let claude = ["⏺ Aqui está.", "", String(repeating: "─", count: 61), "❯ ", String(repeating: "─", count: 61),
    "  ⏸ manual mode on · ? for shortcuts"]
check("Claude Code: no rules of ours", on(claude, cursor: 3), nil)
checkReads("Claude Code: one row read", 1)
let shell = ["pessoa@mac ~ % ls", "Desktop Documents", "pessoa@mac ~ % "]
check("a shell: no rules", on(shell, cursor: 2), nil)
checkReads("a shell: one row read", 1)
check("nothing on screen", on([], height: 40, cursor: 0), nil)

// What is drawn after each look, kept as the view keeps it: changed only where two looks in a row agree. A look taken
// while Codex is in the middle of redrawing found the box rows away from where it was (seen: 26 and 31 for 28 and 30).
func drawn(after looks: [(above: Int, below: Int)?], from start: (above: Int, below: Int)?) -> (above: Int, below: Int)? {
    var last = start, shown = start
    for found in looks {
        if CodexRules.agreed(found, last) { shown = found }
        last = found
    }
    return shown
}
check("a look in the middle of Codex's redraw moves nothing", drawn(after: [(26, 31)], from: (28, 30)), (28, 30))
check("nor does the next, back at the box", drawn(after: [(26, 31), (28, 30)], from: (28, 30)), (28, 30))
check("the box moved: the rules follow it on the second look", drawn(after: [(27, 30), (27, 30)], from: (28, 30)), (27, 30))
check("one look without the box takes nothing away", drawn(after: [nil], from: (28, 30)), (28, 30))
check("two in a row take the rules away", drawn(after: [nil, nil], from: (28, 30)), nil)
check("a box seen twice gets them", drawn(after: [(8, 10), (8, 10)], from: nil), (8, 10))

exit(failed == 0 ? 0 : 1)
