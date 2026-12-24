import Foundation

enum Trace { static func log(_ a: String, _ b: String) {} }

var failures = 0
let log = (NSTemporaryDirectory() as NSString).appendingPathComponent("keep-link-log-\(getpid())")
setenv("KEEP_LINK_LOG", log, 1)
let scratch = (NSTemporaryDirectory() as NSString).appendingPathComponent("keep-scratch-\(getpid())")
setenv("KEEP_SCRATCH_ROOT", scratch, 1)
defer { try? FileManager.default.removeItem(atPath: scratch) }
defer { try? FileManager.default.removeItem(atPath: log) }
func check(_ name: String, _ got: String?, _ want: String?) {
    if got == want { print("ok   \(name)") } else {
        failures += 1
        print("FAIL \(name): got \(got ?? "nil"), wanted \(want ?? "nil")")
    }
}

let root = (NSTemporaryDirectory() as NSString).appendingPathComponent("keep-link-\(getpid())")
try! FileManager.default.createDirectory(atPath: root + "/sub dir", withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(atPath: root) }
FileManager.default.createFile(atPath: root + "/a.txt", contents: Data())
FileManager.default.createFile(atPath: root + "/sub dir/b.md", contents: Data())
FileManager.default.createFile(atPath: root + "/odd:7", contents: Data())
let real = (root as NSString).resolvingSymlinksInPath

func path(_ text: String, _ dir: String?) -> String? {
    LinkOpener.resolve(text, from: dir)?.path
}

check("absolute", path(root + "/a.txt", nil), root + "/a.txt")
check("relative to the shell's directory", path("a.txt", root), root + "/a.txt")
check("relative without a directory", path("a.txt", nil), nil)
check("dot-dot", path("../a.txt", root + "/sub dir"), root + "/a.txt")
check("a space in the name", path("sub dir/b.md", root), root + "/sub dir/b.md")
check("line suffix", path("a.txt:42", root), root + "/a.txt")
check("line and column suffix", path("a.txt:42:7", root), root + "/a.txt")
check("a name that really ends in :7", path("odd:7", root), root + "/odd:7")
check("a folder", path(root, nil), root)
check("missing file", path("nope.txt:3", root), nil)
check("home", path("~", nil), NSHomeDirectory())
// What the runtime found is part of a path; the screen holds the rest.
let deep = root + "/projetos/loja-de-ferramentas/app/Filament/Resources/PacienteResource/Pages"
try! FileManager.default.createDirectory(atPath: deep, withIntermediateDirectories: true)
FileManager.default.createFile(atPath: deep + "/EditPaciente.php", contents: Data())
try! FileManager.default.createDirectory(atPath: root + "/Área de trabalho", withIntermediateDirectories: true)
let shot = root + "/Área de trabalho/Captura de Tela 2026-10-07 às 10.00.png"
FileManager.default.createFile(atPath: shot, contents: Data())

func recovered(_ text: String, _ lines: [String], _ row: Int? = nil, _ dir: String? = nil) -> String? {
    LinkOpener.recover(text, in: lines, near: row, from: dir)?.path
}

// As Claude Code prints a path wider than the screen: the rest on the next
// row, indented under the first.
let full = deep + "/EditPaciente.php"
let cut = full.index(full.endIndex, offsetBy: -9)
let head = String(full[..<cut]), tail = String(full[cut...]) + ":42"
let wrapped = ["⏺ Abri o arquivo:", "", "  " + head, "  " + tail, "", "  Mais texto."]
check("a path broken across two rows, clicked on the first", recovered(head, wrapped, 2), full)
check("the same, clicked on the second", recovered(tail, wrapped, 3), full)
check(
    "a path over three rows",
    recovered(
        String(full.dropFirst(20).prefix(20)),
        ["  " + String(full.prefix(20)), "  " + String(full.dropFirst(20).prefix(20)),
         "  " + String(full.dropFirst(40)) + "."]),
    full)
check(
    "a path that ends its row, the next row another sentence",
    recovered(root + "/a.txt", ["  veja " + root + "/a.txt", "  e depois"]), root + "/a.txt")

// As a file dropped into the tab arrives: spaces escaped.
let escaped = shot.replacingOccurrences(of: " ", with: "\\ ")
let cutAtBackslash = String(escaped[..<escaped.firstIndex(of: "\\")!])
check("a dropped file, spaces escaped", recovered(cutAtBackslash, ["❯ " + escaped + " "], 0), shot)
check(
    "a dropped file, clicked past the first escaped space",
    recovered("trabalho/Captura", ["❯ olha " + escaped]), shot)
check("inside backticks, a full stop after", recovered(root + "/a.txt", ["Gravei em `" + root + "/a.txt`."]), root + "/a.txt")
check("relative, with the gutter", recovered("sub\\ dir/b.md:3", ["  ⎿  sub\\ dir/b.md:3"], nil, root), root + "/sub dir/b.md")
// As Claude Code prints a file it sends: plain blanks in the name, the size after it.
let sent = root + "/Área de trabalho/Planilha em 5 minutos.pptx"
FileManager.default.createFile(atPath: sent, contents: Data())
let sentRow = ["  › [file] " + sent + " (1.5MB)", "", "O arquivo está em " + sent + ". Sigo."]
let cutAtBlank = root + "/Área"
check("plain blanks in a sent file's name, clicked on its start", recovered(cutAtBlank, sentRow, 0), sent)
check("the same, clicked on a word inside the name", recovered("minutos.pptx", sentRow, 0), sent)
check("the same in a sentence, a full stop after", recovered("minutos.pptx.", sentRow, 2), sent)
check("prose after a path names nothing longer", recovered(root + "/a.txt", ["  veja " + root + "/a.txt e depois"]), root + "/a.txt")
check("nothing on screen", recovered(head, []), nil)
check("nothing there to piece together", recovered("nope/x.txt", ["  nope/x.txt", "  y"], nil, root), nil)

// Web addresses: a word read off the screen, and one Claude Code broke
// across rows (it fills a row to two columns short of the edge and goes on,
// indented, on the next).
func address(_ word: String) -> String? { LinkOpener.webAddress(in: word)?.absoluteString }
check("an address, the full stop after it left off", address("https://example.com/a."), "https://example.com/a")
check("inside a markdown link", address("[docs](https://example.com/x)"), "https://example.com/x")
check("brackets that belong to it", address("https://en.wikipedia.org/wiki/Foo_(bar)"), "https://en.wikipedia.org/wiki/Foo_(bar)")
check("in quotes, a comma after", address("\"https://example.com/?q=1&b=2\","), "https://example.com/?q=1&b=2")
check("www without a scheme", address("www.example.com.br/x"), "https://www.example.com.br/x")
check("mail", address("mailto:alguem@example.com"), "mailto:alguem@example.com")
check("a word that ends in a colon is no address", address("Nota:"), nil)
check("a scheme with nothing after", address("https://"), nil)
check("a host without a dot", address("http://foo"), nil)

let columns = 60
let link = "https://github.com/ttwwnn/keep/blob/main/apps/macos/Sources/Keep/Model/LinkOpener.swift?plain=1&utm_source=keep&utm_medium=terminal&utm_campaign=links#L120"
let lead = "  o link é "
let first = String(link.prefix(columns - 2 - lead.count))
let second = String(link.dropFirst(first.count).prefix(columns - 4))
let third = String(link.dropFirst(first.count + second.count))
let broken = ["⏺ Pronto.", "", lead + first, "  " + second, "  " + third + " e também", "", "  Fim."]
func around(_ text: String, _ lines: [String], _ row: Int? = nil) -> String? {
    LinkOpener.webAddress(around: text, in: lines, near: row, columns: columns)?.absoluteString
}
check("an address over three rows, clicked on the first", around(first, broken, 2), link)
check("the same, clicked on the middle row", around(second, broken, 3), link)
check("the same, clicked on the last", around(third, broken, 4), link)
check(
    "an address that ends a row not full keeps clear of the next",
    around("https://example.com/a", ["  veja https://example.com/a", "  Isso aqui"]),
    "https://example.com/a")
check(
    "a full row before it, the address alone",
    around("https://example.com/a", [String(repeating: "x", count: 58), "https://example.com/a"]),
    "https://example.com/a")
check(
    "an address that ends a column short of full keeps the next row's word out",
    around("https://example.com/a", ["  veja " + String(repeating: "x", count: columns - 32) + " https://example.com/a", "  e também"]),
    "https://example.com/a")
check("a word with no address near", around("Fim.", broken, 6), nil)
check("without the width nothing is joined", LinkOpener.webAddress(around: second, in: broken, near: 3, columns: 0)?.absoluteString, nil)

// What a click opens: the runtime's piece of the address made whole, unless
// the program put the address behind its text and it arrived whole.
func opened(_ body: () -> Bool) -> String? {
    try? "".write(toFile: log, atomically: false, encoding: .utf8)
    guard body() else { return nil }
    return (try? String(contentsOfFile: log, encoding: .utf8))?.trimmingCharacters(in: .newlines)
}
check("the runtime's piece, made whole", opened { LinkOpener.open(first, from: nil, screen: broken, near: 2, columns: columns) }, link)
check("an address that arrived whole, though the screen goes on past it", opened { LinkOpener.open(first, from: nil, screen: broken, near: 2, columns: columns, whole: true) }, first)
check("a word the runtime missed, under a plain click", opened { LinkOpener.openRecoveredAddress(third, screen: broken, near: 4, columns: columns) }, link)
check("a word with no address under a plain click", opened { LinkOpener.openRecoveredAddress("também", screen: broken, near: 4, columns: columns) }, nil)
func plain(_ text: String, _ programHasMouse: Bool = false) -> String {
    String(LinkOpener.plainClickMayOpen(text, programHasMouse: programHasMouse))
}
check("a plain click opens a web address", plain("https://example.com"), "true")
check("a plain click opens a path", plain("/tmp/a.txt:3"), "true")
check("a plain click opens a file address", plain("file:///tmp/a.txt"), "true")
check("a plain click does not start an app by its address", plain("vscode://file/tmp/a"), "false")
check("an address is the program's when it has the mouse", plain("https://example.com", true), "false")
check("a path is still opened when the program has the mouse", plain("/tmp/a.txt:3", true), "true")

// The file behind a link, of any kind: a pasted picture, a text, a PDF.
FileManager.default.createFile(atPath: root + "/1.png", contents: Data())
let png = URL(fileURLWithPath: root + "/1.png").absoluteString
check("a picture behind a link", LinkOpener.file(behind: png)?.path, root + "/1.png")
check("a text behind a link", LinkOpener.file(behind: URL(fileURLWithPath: root + "/a.txt").absoluteString)?.path, root + "/a.txt")
check("a file no longer there", LinkOpener.file(behind: URL(fileURLWithPath: root + "/2.png").absoluteString)?.path, nil)
check("a web address", LinkOpener.file(behind: "https://example.com/1.png")?.path, nil)

// A bare name Claude Code printed for a file in a session's scratchpad.
let pad = scratch + "/proj/sess/scratchpad"
try! FileManager.default.createDirectory(atPath: pad + "/voz", withIntermediateDirectories: true)
FileManager.default.createFile(atPath: pad + "/voz/nova.mp3", contents: Data())
check("a bare name in a scratchpad folder", LinkOpener.resolve("nova.mp3", from: root)?.path, pad + "/voz/nova.mp3")
check("and with a trailing :line", LinkOpener.resolve("nova.mp3:3", from: root)?.path, pad + "/voz/nova.mp3")
check("a name nobody made", LinkOpener.resolve("outra.mp3", from: root)?.path, nil)
check("a word with no extension", LinkOpener.resolve("nova", from: root)?.path, nil)
check("the tab's own folder wins", LinkOpener.resolve("a.txt", from: root)?.path, root + "/a.txt")

// Claude Code changes folder inside its own Bash tool: a relative name it printed is from where it works, not from
// where the shell last printed a prompt.
check("a name from the folder Claude works in", LinkOpener.resolve("a.txt", from: "/nowhere", others: ["/also/nowhere", root])?.path, root + "/a.txt")
let other = root + "/sub dir"
FileManager.default.createFile(atPath: other + "/a.txt", contents: Data())
check("Claude's folder is tried before the shell's", LinkOpener.resolve("a.txt", from: root, others: [other])?.path, other + "/a.txt")
check("the shell's folder when Claude's has no such name", LinkOpener.resolve("a.txt", from: root, others: ["/nowhere"])?.path, root + "/a.txt")
check("a name in none of them", LinkOpener.resolve("zz.txt", from: root, others: ["/nowhere"])?.path, nil)
check("the same through the screen", LinkOpener.recover("a.txt", in: ["a.txt"], near: 0, from: "/nowhere", others: [root])?.path, root + "/a.txt")

// Audio goes to QuickTime Player when the Mac would send it to Music; other files are left alone.
check("a text has no special player", LinkOpener.audioPlayer(for: URL(fileURLWithPath: root + "/a.txt"))?.path, nil)
FileManager.default.createFile(atPath: root + "/a.mp3", contents: Data())
let mp3Player = LinkOpener.audioPlayer(for: URL(fileURLWithPath: root + "/a.mp3"))?.lastPathComponent
check("audio plays in QuickTime Player, or in the app the person chose", mp3Player == nil || mp3Player == "QuickTime Player.app" ? "ok" : "no", "ok")

// The `[Image #N]` still in the box being typed: no link, only its number.
let chip = "❯ olha [Image #2] e [Image #10]"
check("the chips on the screen", LinkOpener.imageNumbers(in: ["x", chip]).sorted().map(String.init).joined(separator: ","), "2,10")
check("a click on the first chip", LinkOpener.imageNumber(in: chip, at: 7).map(String.init), "2")
check("a click on its last bracket", LinkOpener.imageNumber(in: chip, at: 16).map(String.init), "2")
check("a click beside it", LinkOpener.imageNumber(in: chip, at: 17).map(String.init), nil)
check("a click on the second chip", LinkOpener.imageNumber(in: chip, at: 22).map(String.init), "10")
// Claude Code shows the picture itself with no number, under the text it came with.
let sentRows = ["❯ olha isto [Image #5]", "", "  ⎿  [Image sent to Claude]"]
check("a click on the picture shown without a number", LinkOpener.unnumberedImage(in: sentRows, row: 2, at: 8).map(String.init), "5")
check("a click on a written [Image #N]", LinkOpener.unnumberedImage(in: ["[Image #5]", "clique num [Image #N] aqui"], row: 1, at: 13).map(String.init), nil)
// What would run when opened is shown in the Finder, not opened; the rest opens as before.
FileManager.default.createFile(atPath: root + "/setup.command", contents: Data("#!/bin/sh\n".utf8))
FileManager.default.createFile(atPath: root + "/Instalar", contents: Data("#!/bin/sh\n".utf8))
chmod(root + "/Instalar", 0o755)
try! FileManager.default.createDirectory(atPath: root + "/Ferramenta.app/Contents/MacOS", withIntermediateDirectories: true)
FileManager.default.createFile(atPath: root + "/imagem.dmg", contents: Data())
check("a .command", LinkOpener.runsWhenOpened(URL(fileURLWithPath: root + "/setup.command")) ? "runs" : "inert", "runs")
check("an executable without an extension", LinkOpener.runsWhenOpened(URL(fileURLWithPath: root + "/Instalar")) ? "runs" : "inert", "runs")
check("an application bundle", LinkOpener.runsWhenOpened(URL(fileURLWithPath: root + "/Ferramenta.app")) ? "runs" : "inert", "runs")
check("a disk image", LinkOpener.runsWhenOpened(URL(fileURLWithPath: root + "/imagem.dmg")) ? "runs" : "inert", "runs")
check("a text", LinkOpener.runsWhenOpened(URL(fileURLWithPath: root + "/a.txt")) ? "runs" : "inert", "inert")
check("a folder", LinkOpener.runsWhenOpened(URL(fileURLWithPath: root + "/sub dir")) ? "runs" : "inert", "inert")
check("a web address", LinkOpener.runsWhenOpened(URL(string: "https://example.com/setup.command")!) ? "runs" : "inert", "inert")
check("a .command is revealed", opened { LinkOpener.open(root + "/setup.command", from: nil) }, "reveal " + real + "/setup.command")
check("a text is opened", opened { LinkOpener.open(root + "/a.txt", from: nil) }, real + "/a.txt")
// Only the schemes a person means by a link in a terminal.
check("smb is not opened", opened { LinkOpener.open("smb://atacante/share", from: nil, whole: true) }, nil)
check("ssh is not opened", opened { LinkOpener.open("ssh://root@host", from: nil, whole: true) }, nil)
check("a link to a file with a script behind it goes the same way", opened { LinkOpener.open("file:" + root + "/setup.command", from: nil, whole: true) }, "reveal " + real + "/setup.command")
check("https opens", opened { LinkOpener.open("https://example.com/a", from: nil, whole: true) }, "https://example.com/a")
check("mailto opens", opened { LinkOpener.open("mailto:a@b.c", from: nil, whole: true) }, "mailto:a@b.c")
// A list of bare names under a heading that says the folder they are in.
try! FileManager.default.createDirectory(atPath: root + "/baixados", withIntermediateDirectories: true)
FileManager.default.createFile(atPath: root + "/baixados/Contrato-2026-11-17.pdf", contents: Data())
let listed = [
    "⏺ PDFs (dois arquivos separados, em " + root + "/baixados)",
    "  - Contrato-2026-11-17.pdf: o contrato em tópicos.",
    "  - Outro-2026-11-17.pdf: não existe.",
]
check("a bare name in the folder the heading names", recovered("Contrato-2026-11-17.pdf", listed, 1, "/nowhere"), root + "/baixados/Contrato-2026-11-17.pdf")
check("opened by a click", opened { LinkOpener.open("Contrato-2026-11-17.pdf", from: "/nowhere", screen: listed, near: 1) }, real + "/baixados/Contrato-2026-11-17.pdf")
check("a name not in that folder", recovered("Outro-2026-11-17.pdf", listed, 2, "/nowhere"), nil)
check("a bare name with no folder on the screen", recovered("Contrato-2026-11-17.pdf", Array(listed.dropFirst()), 0, "/nowhere"), nil)
check(
    "a folder named far from the click does not count",
    recovered("Contrato-2026-11-17.pdf", [listed[0]] + Array(repeating: "", count: 25) + [listed[1]], 26, "/nowhere"), nil)
check("the nearest folder first", LinkOpener.foldersNamed(in: ["em /a", "x", "em ~/b e /a"], near: 1).joined(separator: ","), "/a," + NSHomeDirectory() + "/b")
check("the tab's folder still wins", recovered("a.txt", ["em " + root + "/baixados", "a.txt"], 1, root), root + "/a.txt")
check("an empty screen names no folder", LinkOpener.foldersNamed(in: [], near: 0).joined(), "")
check("a row off the screen names none", LinkOpener.foldersNamed(in: ["em /a"], near: 5).joined(), "")
// 13/12/2026: the click on Claude Code's "Jev: …" line opened the Finder on ~/.local/bin (a folder of the session) at
// its `jev`: the Mac's disk takes one for the other.
try! FileManager.default.createDirectory(atPath: root + "/bin", withIntermediateDirectories: true)
FileManager.default.createFile(atPath: root + "/bin/jev", contents: Data("#!/bin/sh\n".utf8), attributes: [.posixPermissions: 0o755])
let jevLine = ["Jev: manteve Opus, esforço high (dificuldade 1.2 de 4, certeza 0.90)."]
check("a word of a sentence is not a program spelled otherwise", opened { LinkOpener.openRecovered("Jev:", from: root + "/bin", screen: jevLine, near: 0) }, nil)
check("the program spelled as it is", path("jev", root + "/bin"), root + "/bin/jev")
_ = real
exit(failures == 0 ? 0 : 1)
