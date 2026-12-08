import Foundation

var failures = 0, cases = 0
func check(_ ok: Bool, _ label: String) {
    cases += 1
    print("\(ok ? "ok" : "FAIL")  \(label)")
    if !ok { failures += 1 }
}
let fm = FileManager.default
let root = URL(fileURLWithPath: CommandLine.arguments[1])
try fm.createDirectory(at: root, withIntermediateDirectories: true)
let file = root.appendingPathComponent("names.json")
let first = ["name": "Meu nome"]
check(KeepStateFile.write(first, to: file), "initial state written")
check(KeepStateFile.write(["name": "Outro nome"], to: file), "replacement written")
let folder = root.appendingPathComponent("recovery/names.json")
let copies = try fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
check(copies.count == 1, "previous state archived")
check(try JSONSerialization.jsonObject(with: Data(contentsOf: copies[0])) as? [String: String] == first,
      "archive preserves the user's exact name")
try Data("broken JSON".utf8).write(to: file)
check(KeepStateFile.read(file).flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: String] } == first,
      "damaged file recovered from valid saved state")
let damaged = root.appendingPathComponent("damaged.json")
try Data("invalid".utf8).write(to: damaged)
check(!KeepStateFile.write(first, to: damaged), "unrecoverable invalid state is not replaced")
check(try String(contentsOf: damaged) == "invalid", "invalid original retained")
let blocked = root.appendingPathComponent("blocked.json")
check(KeepStateFile.write(first, to: blocked), "seed blocked-backup scenario")
try Data("not a folder".utf8).write(to: root.appendingPathComponent("recovery/blocked.json"))
check(!KeepStateFile.write(["name": "Lost"], to: blocked), "backup failure cancels replacement")
check(try JSONSerialization.jsonObject(with: Data(contentsOf: blocked)) as? [String: String] == first,
      "original survived backup failure")
do {
    try KeepStateFile.validateConnection(socket: "/tmp/foreign.sock", directory: KeepStateFile.productionDirectory)
    check(false, "foreign socket with production state refused")
} catch { check(true, "foreign socket with production state refused") }
do {
    try KeepStateFile.validateConnection(socket: "/tmp/foreign.sock", directory: root)
    check(true, "foreign socket accepts isolated state")
} catch { check(false, "foreign socket accepts isolated state") }

try MainActor.assumeIsolated {
let namesDir = root.appendingPathComponent("names")
let names = NameStore(directory: namesDir)
names.validate(daemonStart: Date(timeIntervalSince1970: 100))
let tab = TabID(workspace: "Work", root: 1)
names.setTab(tab, to: "Nome escolhido")
let namesFile = namesDir.appendingPathComponent("names.json")
let before = try Data(contentsOf: namesFile)
names.validate(daemonStart: Date(timeIntervalSince1970: 200))
check(names.tab(tab) == nil, "new daemon never inherits an unrelated tab's name")
let namesCopies = try fm.contentsOfDirectory(at: namesDir.appendingPathComponent("recovery/names.json"), includingPropertiesForKeys: nil)
check(namesCopies.contains { (try? Data(contentsOf: $0)) == before }, "daemon change retains previous names")

// External restoration between a poll and a user's rename must survive both writes.
var live = try JSONSerialization.jsonObject(with: Data(contentsOf: namesFile)) as! [String: Any]
live["tabs"] = ["Work\u{1f}2": "Restaurada"]
try JSONSerialization.data(withJSONObject: live).write(to: namesFile, options: .atomic)
names.setTab(tab, to: "Renomeada")
check(names.tab(TabID(workspace: "Work", root: 2)) == "Restaurada", "external restoration survives another rename")
check(names.tab(tab) == "Renomeada", "explicit rename wins")

let automatic = TabID(workspace: "Work", root: 3)
names.preserveTab(automatic, title: "Troca de conta")
check(NameStore(directory: namesDir).tab(automatic) == "Troca de conta", "AI switch persists the previous automatic title")
names.preserveTab(automatic, title: "Nova conversa Codex")
check(names.tab(automatic) == "Troca de conta", "switching back does not rename the tab again")
names.setTab(automatic, to: "Nome escolhido durante a troca")
names.preserveTab(automatic, title: "Título anterior")
check(names.tab(automatic) == "Nome escolhido durante a troca", "a name chosen while switching wins")
names.setTab(automatic, to: nil)
check(names.tab(automatic) == nil, "clearing the preserved name restores automatic titles")
}

// The windows' file: the order of a window's workspaces written from outside (`keep workspace mover`, which the
// phone asks for) is read back on the next look, and the app's own write does not go over it before that.
try MainActor.assumeIsolated {
let windowsDir = root.appendingPathComponent("windows")
let windowsFile = windowsDir.appendingPathComponent("windows.json")
func record(_ names: [String]) -> WindowRecord {
    WindowRecord(x: 1, y: 2, width: 300, height: 200, workspaces: names, showing: names, tab: nil)
}
func onDisk() -> [String]? {
    (try? JSONDecoder().decode([Int: WindowRecord].self, from: Data(contentsOf: windowsFile)))?[0]?.workspaces
}
let windows = WindowStateStore(directory: windowsDir)
windows.save([0: record(["a", "b", "c"])])
check(onDisk() == ["a", "b", "c"] && windows.readIfChanged() == nil, "the app's own write is not somebody else's")
var outside = try JSONSerialization.jsonObject(with: Data(contentsOf: windowsFile)) as! [String: Any]
var first = outside["0"] as! [String: Any]
first["workspaces"] = ["c", "a", "b"]
outside["0"] = first
try JSONSerialization.data(withJSONObject: outside, options: [.sortedKeys]).write(to: windowsFile, options: .atomic)
// What the app changed before it looked: a workspace made in the window.
windows.save([0: record(["a", "b", "c", "d"])])
check(onDisk() == ["c", "a", "b"], "an order written from outside is not written over before the app reads it")
check(windows.readIfChanged()?[0]?.workspaces == ["c", "a", "b"], "and the app reads it on its next look")
check(windows.readIfChanged() == nil, "once")
let arranged = WindowStateStore.arranged(["a", "b", "d", "c"], by: ["c", "a", "b"])
check(arranged == ["c", "a", "d", "b"], "the window's list takes that order, what the file does not name kept in place")
windows.save([0: record(arranged)])
check(onDisk() == ["c", "a", "d", "b"] && windows.readIfChanged() == nil, "then the app writes its list again")
}

print("\(cases - failures)/\(cases) ok")
exit(failures == 0 ? 0 : 1)
