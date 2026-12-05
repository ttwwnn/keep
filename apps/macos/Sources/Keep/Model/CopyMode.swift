import Foundation

/// The keyboard's copy mode, vim's way: a cursor over the pane's text — its history and its screen — moved by
/// vim's keys, a selection made from it by character, by line or as a block, and the text it holds when yanked.
///
/// Pure: the rows are read off the terminal when the mode starts, and what the mode does to the terminal — scroll
/// it to `top`, draw the cursor and the selection over it, put the text on the clipboard — is the view's. The same
/// rules run in the Windows app (`apps/windows/src/copyMode.ts`), tested against the same cases.
struct CopyMode {
    /// One row as the terminal has it: a character per cell — "" for the cell a wide character's right half takes,
    /// " " for a blank — and whether it runs on into the next row (the terminal wrapped it there).
    struct Row: Equatable {
        var cells: [String]
        var wrapped: Bool = false
    }

    struct Point: Equatable, Comparable {
        var row: Int
        var col: Int
        static func < (a: Point, b: Point) -> Bool { (a.row, a.col) < (b.row, b.col) }
    }

    enum Selection: Equatable {
        case none
        /// `v`: from the anchor to the cursor, in reading order.
        case chars
        /// `V`: whole rows.
        case lines
        /// ⌃V: the rectangle between the anchor and the cursor.
        case block
    }

    enum Key: Equatable {
        /// A character typed, with no control held.
        case text(String)
        /// A letter with control held: ⌃U is `.control("u")`.
        case control(String)
        case escape, enter, backspace, up, down, left, right, pageUp, pageDown, home, end
    }

    enum Effect: Equatable {
        /// Something moved: draw again.
        case none
        /// Out of the mode, nothing copied.
        case exit
        /// Out of the mode, with this text for the clipboard.
        case copy(String)
    }

    private(set) var rows: [Row]
    /// The terminal's width, in cells: the cursor goes anywhere up to it, as in tmux.
    let columns: Int
    /// How many rows the screen shows.
    private(set) var height: Int
    private(set) var cursor: Point
    private(set) var anchor: Point?
    private(set) var selection: Selection = .none
    /// The first row on screen: the view scrolls the terminal to it.
    private(set) var top: Int
    /// A count being typed (`12j`).
    private(set) var count: Int?
    /// The search being typed after `/` or `?`.
    private(set) var search: (forward: Bool, query: String)?
    /// Said in the indicator once, after a search found nothing.
    private(set) var note: String?
    private var pending: Pending?
    private var lastFind: (kind: String, char: String)?
    private var lastSearch: (forward: Bool, query: String)?
    /// The column `j` and `k` keep to across short rows.
    private var want: Int?

    private enum Pending: Equatable {
        case g
        case find(String)
    }

    init(rows: [Row], columns: Int, height: Int, cursor: Point, top: Int) {
        self.rows = rows.isEmpty ? [Row(cells: [])] : rows
        self.columns = max(1, columns)
        self.height = max(1, height)
        self.top = top
        self.cursor = cursor
        self.cursor = clamp(cursor)
        self.top = min(max(0, top), max(0, self.rows.count - self.height))
        reveal()
    }

    /// The screen showed something else: the person scrolled it. The cursor stays where it was.
    mutating func scrolled(to top: Int, height: Int) {
        self.height = max(1, height)
        self.top = min(max(0, top), max(0, rows.count - self.height))
    }

    // MARK: - keys

    mutating func press(_ key: Key) -> Effect {
        note = nil
        // The screen follows the cursor after every key, whatever it did.
        defer { reveal() }
        if search != nil { return typeSearch(key) }
        if case .find(let kind)? = pending {
            pending = nil
            if case .text(let char) = key, char.count == 1 {
                lastFind = (kind, char)
                repeatFind(kind: kind, char: char, times: take(), repeating: false)
            }
            count = nil
            return .none
        }
        if pending == .g {
            pending = nil
            if key == .text("g") {
                let line = count.map { $0 - 1 } ?? 0
                count = nil
                go(to: Point(row: line, col: 0), firstBlank: true)
            }
            count = nil
            return .none
        }
        if case .text(let t) = key, t.count == 1, let digit = Int(t), digit > 0 || count != nil {
            count = min((count ?? 0) * 10 + digit, 1_000_000)
            return .none
        }
        switch key {
        case .escape, .control("c"), .text("q"):
            return .exit
        case .text("y"), .enter:
            return .copy(selection == .none ? lineText(cursor.row) : selectedText())
        case .text("h"), .left, .backspace:
            moveColumn(-take())
        case .text("l"), .right, .text(" "):
            moveColumn(take())
        case .text("j"), .down, .control("n"):
            moveRow(take())
        case .text("k"), .up, .control("p"):
            moveRow(-take())
        case .text("0"), .home:
            setColumn(0)
        case .text("^"):
            setColumn(firstBlank(cursor.row))
        case .text("$"), .end:
            let down = take() - 1
            moveRow(down)
            setColumn(max(0, contentLength(cursor.row) - 1))
            want = Int.max
        case .text("w"), .text("W"):
            repeatMotion { $0.wordForward(big: key == .text("W")) }
        case .text("b"), .text("B"):
            repeatMotion { $0.wordBackward(big: key == .text("B")) }
        case .text("e"), .text("E"):
            repeatMotion { $0.wordEnd(big: key == .text("E")) }
        case .text("g"):
            pending = .g
            return .none
        case .text("G"):
            let line = count.map { $0 - 1 } ?? rows.count - 1
            count = nil
            go(to: Point(row: line, col: 0), firstBlank: true)
        case .control("u"):
            page(-max(1, height / 2) * take())
        case .control("d"):
            page(max(1, height / 2) * take())
        case .control("b"), .pageUp:
            page(-height * take())
        case .control("f"), .pageDown:
            page(height * take())
        case .text("H"):
            go(to: Point(row: top + min(take() - 1, height - 1), col: 0), firstBlank: true)
        case .text("M"):
            count = nil
            go(to: Point(row: top + (min(height, rows.count - top) - 1) / 2, col: 0), firstBlank: true)
        case .text("L"):
            go(to: Point(row: top + height - min(take(), height), col: 0), firstBlank: true)
        case .text("v"):
            select(.chars)
        case .text("V"):
            select(.lines)
        case .control("v"):
            select(.block)
        case .text("o"):
            if let anchor {
                self.anchor = cursor
                cursor = anchor
            }
        case .text("f"), .text("F"), .text("t"), .text("T"):
            if case .text(let kind) = key { pending = .find(kind) }
            return .none
        case .text(";"):
            if let lastFind { repeatFind(kind: lastFind.kind, char: lastFind.char, times: take(), repeating: true) }
        case .text(","):
            if let lastFind {
                let reversed = ["f": "F", "F": "f", "t": "T", "T": "t"][lastFind.kind] ?? lastFind.kind
                repeatFind(kind: reversed, char: lastFind.char, times: take(), repeating: true)
            }
        case .text("/"):
            search = (true, "")
        case .text("?"):
            search = (false, "")
        case .text("n"):
            if let lastSearch { find(lastSearch.query, forward: lastSearch.forward, times: take()) }
        case .text("N"):
            if let lastSearch { find(lastSearch.query, forward: !lastSearch.forward, times: take()) }
        default:
            break
        }
        count = nil
        return .none
    }

    private mutating func typeSearch(_ key: Key) -> Effect {
        guard var typing = search else { return .none }
        switch key {
        case .escape, .control("c"):
            search = nil
        case .enter:
            search = nil
            let query = typing.query.isEmpty ? (lastSearch?.query ?? "") : typing.query
            guard !query.isEmpty else { break }
            lastSearch = (typing.forward, query)
            find(query, forward: typing.forward, times: take())
        case .backspace:
            if typing.query.isEmpty {
                search = nil
            } else {
                typing.query.removeLast()
                search = typing
            }
        case .text(let t):
            typing.query += t
            search = typing
        default:
            break
        }
        return .none
    }

    /// The count typed, or one; taken, so the next key starts afresh.
    private mutating func take() -> Int {
        defer { count = nil }
        return max(1, count ?? 1)
    }

    private mutating func repeatMotion(_ motion: (CopyMode) -> Point?) {
        for _ in 0..<take() {
            guard let next = motion(self) else { break }
            cursor = next
        }
        want = nil
    }

    // MARK: - moving

    private func clamp(_ p: Point) -> Point {
        let row = min(max(0, p.row), rows.count - 1)
        var col = min(max(0, p.col), columns - 1)
        // Never on the right half of a wide character.
        while col > 0, cell(row, col).isEmpty { col -= 1 }
        return Point(row: row, col: col)
    }

    private mutating func moveColumn(_ by: Int) {
        var col = cursor.col
        let step = by < 0 ? -1 : 1
        for _ in 0..<abs(by) {
            var next = col + step
            while next > 0, next < columns, cell(cursor.row, next).isEmpty { next += step }
            guard next >= 0, next < columns else { break }
            col = next
        }
        cursor = clamp(Point(row: cursor.row, col: col))
        want = nil
    }

    private mutating func setColumn(_ col: Int) {
        cursor = clamp(Point(row: cursor.row, col: col))
        want = nil
    }

    private mutating func moveRow(_ by: Int) {
        let aim = want ?? cursor.col
        want = aim
        let row = min(max(0, cursor.row + by), rows.count - 1)
        let col = aim == Int.max ? max(0, contentLength(row) - 1) : aim
        cursor = clamp(Point(row: row, col: col))
    }

    private mutating func go(to point: Point, firstBlank: Bool) {
        let row = min(max(0, point.row), rows.count - 1)
        cursor = clamp(Point(row: row, col: firstBlank ? self.firstBlank(row) : point.col))
        want = nil
    }

    /// Half a screen, or a whole one: the screen and the cursor move together, as in vim.
    private mutating func page(_ by: Int) {
        let most = max(0, rows.count - height)
        top = min(max(0, top + by), most)
        let row = min(max(0, cursor.row + by), rows.count - 1)
        cursor = clamp(Point(row: row, col: want ?? cursor.col))
    }

    /// The screen follows the cursor, the least it can.
    private mutating func reveal() {
        if cursor.row < top { top = cursor.row }
        if cursor.row >= top + height { top = cursor.row - height + 1 }
        top = min(max(0, top), max(0, rows.count - height))
    }

    private mutating func select(_ kind: Selection) {
        if selection == kind {
            selection = .none
            anchor = nil
        } else {
            if selection == .none { anchor = cursor }
            selection = kind
        }
    }

    // MARK: - cells and words

    func cell(_ row: Int, _ col: Int) -> String {
        guard rows.indices.contains(row), col >= 0 else { return " " }
        let cells = rows[row].cells
        return col < cells.count ? cells[col] : " "
    }

    private static func isBlank(_ s: String) -> Bool { s == " " || s == "\t" || s == "\u{a0}" }

    /// How many cells hold something, trailing blanks not counted.
    func contentLength(_ row: Int) -> Int {
        guard rows.indices.contains(row) else { return 0 }
        let cells = rows[row].cells
        var end = cells.count
        while end > 0, Self.isBlank(cells[end - 1]) || cells[end - 1].isEmpty { end -= 1 }
        return end
    }

    private func firstBlank(_ row: Int) -> Int {
        let end = contentLength(row)
        var col = 0
        while col < end, Self.isBlank(cell(row, col)) { col += 1 }
        return col < end ? col : 0
    }

    /// 0 blank, 1 a word's character (letters, digits, `_`), 2 anything else; with `big`, 1 for whatever is not
    /// blank (vim's WORD).
    private func kind(_ p: Point, big: Bool) -> Int {
        guard p.col < contentLength(p.row) else { return 0 }
        let s = cell(p.row, p.col)
        if Self.isBlank(s) || s.isEmpty { return 0 }
        if big { return 1 }
        if s == "_" { return 1 }
        if let scalar = s.unicodeScalars.first, CharacterSet.alphanumerics.contains(scalar) { return 1 }
        return 2
    }

    /// The cell after `p` in reading order — skipping the right halves of wide characters — and whether a line
    /// ended in between (a row that did not wrap: as good as a blank between words).
    private func after(_ p: Point) -> (Point, ended: Bool)? {
        let limit = rows[p.row].wrapped ? max(rows[p.row].cells.count, 1) : max(contentLength(p.row), 1)
        var col = p.col + 1
        while col < limit, cell(p.row, col).isEmpty { col += 1 }
        if col < limit { return (Point(row: p.row, col: col), false) }
        guard p.row + 1 < rows.count else { return nil }
        return (Point(row: p.row + 1, col: 0), !rows[p.row].wrapped)
    }

    private func before(_ p: Point) -> (Point, ended: Bool)? {
        var col = min(p.col, max(contentLength(p.row), 1)) - 1
        while col > 0, cell(p.row, col).isEmpty { col -= 1 }
        if col >= 0, p.col > 0 { return (Point(row: p.row, col: col), false) }
        guard p.row > 0 else { return nil }
        let up = p.row - 1
        let limit = rows[up].wrapped ? max(rows[up].cells.count, 1) : max(contentLength(up), 1)
        var last = limit - 1
        while last > 0, cell(up, last).isEmpty { last -= 1 }
        return (Point(row: up, col: last), !rows[up].wrapped)
    }

    /// An empty line, which `w` and `b` stop on as vim does: a row with nothing on it that is a line of its own.
    private func isEmptyLine(_ p: Point) -> Bool {
        p.col == 0 && contentLength(p.row) == 0 && (p.row == 0 || !rows[p.row - 1].wrapped)
    }

    /// `w`: the start of the next word, or the next empty line.
    func wordForward(big: Bool) -> Point? {
        var p = cursor
        let start = kind(p, big: big)
        if start != 0 {
            while let (next, ended) = after(p) {
                p = next
                if ended || kind(p, big: big) != start { break }
            }
            if p == cursor { return nil }
        }
        while kind(p, big: big) == 0 {
            if p != cursor, isEmptyLine(p) { return p }
            guard let (next, _) = after(p) else { return p == cursor ? nil : p }
            p = next
        }
        return p
    }

    /// `e`: the end of this word, or of the next.
    func wordEnd(big: Bool) -> Point? {
        guard var (p, _) = after(cursor) else { return nil }
        while kind(p, big: big) == 0 {
            guard let (next, _) = after(p) else { return nil }
            p = next
        }
        let k = kind(p, big: big)
        while let (next, ended) = after(p), !ended, kind(next, big: big) == k { p = next }
        return p
    }

    /// `b`: the start of this word, or of the one before, or the empty line before.
    func wordBackward(big: Bool) -> Point? {
        guard var (p, _) = before(cursor) else { return nil }
        while kind(p, big: big) == 0 {
            if isEmptyLine(p) { return p }
            guard let (previous, _) = before(p) else { return p }
            p = previous
        }
        let k = kind(p, big: big)
        while let (previous, ended) = before(p), !ended, kind(previous, big: big) == k { p = previous }
        return p
    }

    // MARK: - f, t and searching

    /// `f`, `F`, `t`, `T` on the cursor's row: onto the character, or up to it. A `;` repeating a `t` that already
    /// stands right before its character looks past it, as vim does, instead of standing still.
    private mutating func repeatFind(kind: String, char: String, times: Int, repeating: Bool) {
        let forward = kind == "f" || kind == "t"
        let till = kind == "t" || kind == "T"
        var col = cursor.col
        for i in 0..<times {
            var from = col + (forward ? 1 : -1)
            if till, repeating || i > 0 { from += forward ? 1 : -1 }
            guard let hit = findInRow(cursor.row, char, from: from, forward: forward) else { return }
            col = hit
        }
        if till { col += forward ? -1 : 1 }
        cursor = clamp(Point(row: cursor.row, col: col))
        want = nil
    }

    private func findInRow(_ row: Int, _ char: String, from: Int, forward: Bool) -> Int? {
        var col = from
        while col >= 0, col < max(columns, rows[row].cells.count) {
            if cell(row, col) == char { return col }
            col += forward ? 1 : -1
        }
        return nil
    }

    /// The next place `query` is, from the cursor on (or back), round past either end as vim goes; a query with no
    /// capitals finds either case.
    private mutating func find(_ query: String, forward: Bool, times: Int) {
        let folding = query == query.lowercased()
        let wanted = Array(query).map { folding ? String($0).lowercased() : String($0) }
        guard !wanted.isEmpty else { return }
        var at = cursor
        for _ in 0..<times {
            guard let hit = nextMatch(wanted, folding: folding, after: at, forward: forward) else {
                note = "não achei: \(query)"
                return
            }
            at = hit
        }
        cursor = clamp(at)
        want = nil
    }

    /// The row's characters, each with the cell it starts at.
    private func characters(_ row: Int) -> [(col: Int, text: String)] {
        rows[row].cells.enumerated().compactMap { $0.element.isEmpty ? nil : ($0.offset, $0.element) }
    }

    private func nextMatch(_ wanted: [String], folding: Bool, after start: Point, forward: Bool) -> Point? {
        let n = rows.count
        for step in 0...n {
            let row = ((start.row + (forward ? step : -step)) % n + n) % n
            let chars = characters(row)
            guard chars.count >= wanted.count else { continue }
            let text = chars.map { folding ? $0.text.lowercased() : $0.text }
            var starts: [Int] = []
            for i in 0...(chars.count - wanted.count) where Array(text[i..<(i + wanted.count)]) == wanted {
                starts.append(chars[i].col)
            }
            let candidates: [Int]
            if step == 0 {
                candidates = forward ? starts.filter { $0 > start.col } : starts.filter { $0 < start.col }.reversed()
            } else if step == n {
                // Round to where it started: the matches on its other side.
                candidates = forward ? starts.filter { $0 <= start.col } : starts.filter { $0 >= start.col }.reversed()
            } else {
                candidates = forward ? starts : starts.reversed()
            }
            if let col = candidates.first { return Point(row: row, col: col) }
        }
        return nil
    }

    // MARK: - what is selected

    /// The cells to paint, row by row: from and to, both included.
    func highlighted() -> [(row: Int, from: Int, to: Int)] {
        guard let anchor, selection != .none else { return [] }
        let (start, end) = (min(anchor, cursor), max(anchor, cursor))
        switch selection {
        case .none:
            return []
        case .lines:
            return (start.row...end.row).map { ($0, 0, max(0, contentLength($0) - 1)) }
        case .block:
            let left = min(anchor.col, cursor.col), right = max(anchor.col, cursor.col)
            return (start.row...end.row).map { ($0, left, right + (cell($0, right + 1).isEmpty ? 1 : 0)) }
        case .chars:
            return (start.row...end.row).map { row in
                let from = row == start.row ? start.col : 0
                var to = row == end.row ? end.col : max(from, contentLength(row) - 1)
                if row == end.row, cell(row, to + 1).isEmpty, to + 1 < columns { to += 1 }
                return (row, from, max(from, to))
            }
        }
    }

    /// What `y` copies: the selection's text, rows the terminal wrapped joined back, the blanks a line ends in
    /// left out; a block's rows each on a line of their own.
    func selectedText() -> String {
        let spans = highlighted()
        guard !spans.isEmpty else { return "" }
        var out = ""
        for (i, span) in spans.enumerated() {
            let text = (span.from...span.to).map { cell(span.row, $0) }.joined()
            let last = i == spans.count - 1
            let joins = selection != .block && rows[span.row].wrapped && !last
            if joins {
                out += text
            } else {
                out += Self.trimmedEnd(text)
                if !last { out += "\n" }
            }
        }
        return out
    }

    /// The row the cursor is on as a whole line, for `y` with nothing selected: the rows it was wrapped across
    /// joined back.
    func lineText(_ row: Int) -> String {
        var first = row
        while first > 0, rows[first - 1].wrapped { first -= 1 }
        var last = row
        while last < rows.count - 1, rows[last].wrapped { last += 1 }
        let text = (first...last).map { rows[$0].cells.joined() }.joined()
        return Self.trimmedEnd(text)
    }

    private static func trimmedEnd(_ s: String) -> String {
        var t = Substring(s)
        while let last = t.last, last == " " || last == "\t" || last == "\u{a0}" { t = t.dropLast() }
        return String(t)
    }

    /// What the indicator says: the mode, a count or a key half typed, the search being typed, or what a search
    /// did not find.
    var status: String {
        if let search { return (search.forward ? "/" : "?") + search.query }
        if let note { return note }
        var said: String
        switch selection {
        case .none: said = "cópia"
        case .chars: said = "visual"
        case .lines: said = "visual linha"
        case .block: said = "visual bloco"
        }
        if let count { said += " \(count)" }
        switch pending {
        case .g?: said += " g"
        case .find(let kind)?: said += " \(kind)"
        case nil: break
        }
        return said
    }
}

extension CopyMode {
    /// Rows from the text of a terminal: each line of `text` cut every `columns` cells, a wide character taking
    /// two (`width`), the rows it was cut into wrapped into one another.
    static func rows(of text: String, columns: Int, width: (Character) -> Int = CopyMode.width) -> [Row] {
        let columns = max(1, columns)
        var out: [Row] = []
        for line in text.split(separator: "\n", omittingEmptySubsequences: false) {
            var row: [String] = []
            for char in line {
                let w = width(char)
                if w == 0 {
                    if let last = row.indices.last(where: { !row[$0].isEmpty }) { row[last] += String(char) }
                    continue
                }
                if row.count + w > columns {
                    out.append(Row(cells: row, wrapped: true))
                    row = []
                }
                row.append(String(char))
                if w == 2 { row.append("") }
            }
            out.append(Row(cells: row, wrapped: false))
        }
        return out
    }

    /// The cells a character takes, as a terminal counts them: two for the wide ones of East Asian scripts and for
    /// emoji shown as pictures, none for a mark that joins the one before, one for the rest.
    static func width(_ char: Character) -> Int {
        guard let first = char.unicodeScalars.first else { return 1 }
        let v = first.value
        if char.unicodeScalars.count == 1, first.properties.generalCategory == .nonspacingMark
            || first.properties.generalCategory == .enclosingMark || v == 0x200d
        {
            return 0
        }
        if char.unicodeScalars.contains(where: { $0.value == 0xfe0f }) { return 2 }
        if first.properties.isEmojiPresentation { return 2 }
        switch v {
        case 0x1100...0x115f, 0x2e80...0x303e, 0x3041...0x33ff, 0x3400...0x4dbf, 0x4e00...0x9fff,
             0xa000...0xa4cf, 0xac00...0xd7a3, 0xf900...0xfaff, 0xfe30...0xfe4f, 0xff00...0xff60,
             0xffe0...0xffe6, 0x20000...0x3fffd:
            return 2
        default:
            return 1
        }
    }
}
