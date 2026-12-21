import Foundation

/// The questions a tab wrote in its last message when it declared that it waits (`keep estado --nivel bloqueado`), read
/// as the phone reads them (apps/android/src/perguntasEscritas.ts): each option is a button under the tab, so nothing
/// has to be written (pedido de 21/12/2026: "as perguntas do claude não estão com opções de eu clicar aqui no keep").
struct WrittenQuestion: Equatable {
    struct Option: Equatable {
        var name: String
        var recommended: Bool
        /// What choosing it does.
        var effect: String
    }

    /// Its number in the message; nil for the only one, written without it.
    var number: Int?
    var title: String
    var text: String
    var options: [Option]

    /// The questions of a message, in order. A list is a question's options only when one of them says it is the
    /// recommended one: the lists of a report are text.
    static func of(_ message: String) -> [WrittenQuestion] {
        var found: [WrittenQuestion] = []
        var loose: [String] = []
        var item: (number: Int?, raw: [String], text: [String], options: [String])?

        func close() {
            guard let current = item else { return }
            item = nil
            guard current.options.count >= 2, current.options.contains(where: { recommendedMark($0) }) else {
                loose += current.raw
                return
            }
            var text = current.text
            // Without a number, what it asks is the paragraph just over its options.
            if current.number == nil {
                while loose.last?.trimmingCharacters(in: .whitespaces) == "" { loose.removeLast() }
                while let last = loose.last, !last.trimmingCharacters(in: .whitespaces).isEmpty {
                    text.insert(loose.removeLast(), at: 0)
                }
            }
            loose = []
            let all = text.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            let (title, rest) = all.hasPrefix("**") ? split(all) : ("", plain(all))
            found.append(WrittenQuestion(number: current.number, title: title, text: rest, options: current.options.map {
                let (name, effect) = split($0)
                return Option(name: unmarked(name), recommended: recommendedMark($0), effect: unmarked(effect))
            }))
        }

        for line in message.components(separatedBy: "\n") {
            if let m = line.firstMatch(of: #/^(\d{1,2})[.)]\s+(.*)$/#) {
                close()
                item = (Int(m.1), [line], [String(m.2)], [])
            } else if let m = line.firstMatch(of: #/^(\s*)[-*•]\s+(.*)$/#) {
                // Back at the margin after a numbered one: another list.
                if let current = item, current.number != nil, m.1.isEmpty,
                   current.raw.last?.trimmingCharacters(in: .whitespaces) == "" { close() }
                if item == nil { item = (nil, [], [], []) }
                item!.raw.append(line)
                item!.options.append(String(m.2))
            } else if item != nil, line.trimmingCharacters(in: .whitespaces).isEmpty || line.first?.isWhitespace == true {
                item!.raw.append(line)
                let trimmed = line.trimmingCharacters(in: .whitespaces)
                if trimmed.isEmpty { continue }
                if item!.options.isEmpty { item!.text.append(trimmed) } else { item!.options[item!.options.count - 1] += " \(trimmed)" }
            } else {
                close()
                loose.append(line)
            }
        }
        close()
        return found
    }

    /// What goes to the tab: each chosen option after its question's number and title, as the phone sends it. Never a
    /// number first: "❯ 1. …" is how the Claude draws an option.
    /// `written`: what the person typed besides (or instead of) the options, last, as the phone sends it.
    static func answer(_ questions: [WrittenQuestion], chosen: [Int: Int], written: String = "") -> String {
        let typed = written.trimmingCharacters(in: .whitespacesAndNewlines)
        return (questions.enumerated().compactMap { index, q -> String? in
            guard let choice = chosen[index], q.options.indices.contains(choice) else { return nil }
            let which = [q.number.map { "Pergunta \($0)" } ?? "", q.title].filter { !$0.isEmpty }.joined(separator: ", ")
            return which.isEmpty ? q.options[choice].name : "\(which): \(q.options[choice].name)"
        } + (typed.isEmpty ? [] : [typed])).joined(separator: "\n")
    }

    private static func recommendedMark(_ text: String) -> Bool {
        text.range(of: #"\(recomendad[ao]\)"#, options: [.regularExpression, .caseInsensitive]) != nil
    }

    private static func plain(_ text: String) -> String {
        text.replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "`", with: "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Without the "(recomendado)" mark.
    private static func unmarked(_ text: String) -> String {
        text.replacingOccurrences(of: #"\s*\(recomendad[ao]\)"#, with: "", options: [.regularExpression, .caseInsensitive])
            .trimmingCharacters(in: .whitespaces)
    }

    /// "**Name:** the rest" (or "Name: the rest") in its two.
    private static func split(_ text: String) -> (String, String) {
        if let m = text.firstMatch(of: #/^\*\*(.+?)\*\*:?\s*([\s\S]*)$/#) ?? text.firstMatch(of: #/^([^:\n]{1,60}):\s+([\s\S]*)$/#) {
            var name = plain(String(m.1))
            if name.hasSuffix(":") { name.removeLast() }
            return (name, plain(String(m.2)))
        }
        return (plain(text), "")
    }
}
