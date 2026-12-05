import AppKit
import Foundation

/// The person's `config.lua` in the app (docs/lua.md, fatia 3).
///
/// Read through the core (`keep lua conferir --json`) at launch and again whenever the file, or a module it asked for,
/// is saved, made or removed: their marks are looked at every 2 s. Its theme and font are adopted as the palette's
/// choices are (`GhosttyApp.adopt`), over them until the file changes again. What is wrong in it is said in the
/// sidebar's footer, one line that its × puts away until something else is wrong; never in a window. Its layouts and
/// its functions for events are `keep lua rodar`'s, which this starts once the tabs of a restart are back — the launch
/// brought them before this starts — and starts again, later each time, when it stops on a problem. `--com-o-app` ends
/// it with the app, even with one that fell.
///
/// Only the person's app, or a test build told which file to read (`KEEP_CONFIG`): a test build must not run the
/// person's functions in its daemon, nor take the lock their runner holds.
@MainActor
final class LuaConfigWatcher: ObservableObject {
    static let shared = LuaConfigWatcher()

    /// What the footer says of the file: the first thing wrong in it, or the last thing a function of it got wrong.
    @Published private(set) var problem: String?

    nonisolated static let lookEvery: TimeInterval = 2
    /// A core that did not answer is asked again this much later, not at every look.
    nonisolated static let retryAfter: TimeInterval = 30

    private var timer: Timer?
    private var asking = false
    private var retryAt: Date?
    /// The files that make the config — the file, then its modules — and their marks when it was last read.
    private var paths: [String] = []
    private var marks: [String?] = []
    /// What the file itself has wrong, as the core said it: the runner says it again when it reads the file.
    private var fileProblems: [String] = []
    private var warning = FooterWarning()
    /// What of the terminal's look is the file's (`TerminalLook.merge`), kept for the next reading.
    private var applied = TerminalLook()
    private var wantsRunner = false
    private var runner: Process?
    private var runnerInput: Pipe?
    private var runnerSaid = ""
    private var runnerStarted = Date()
    private var waits = RunnerBackoff()
    private var restart: DispatchWorkItem?

    /// In this build's state folder, beside its `terminal.json`.
    private static var appliedFile: URL { stateDirectory().appendingPathComponent("lua.json") }

    private static var runs: Bool {
        Bundle.main.bundleIdentifier == "dev.luhw.keep" || ProcessInfo.processInfo.environment["KEEP_CONFIG"] != nil
    }

    func start() {
        guard timer == nil, Self.runs, FileManager.default.isExecutableFile(atPath: KeepCLI.bundledPath) else { return }
        if let data = try? Data(contentsOf: Self.appliedFile),
           let saved = try? JSONDecoder().decode(TerminalLook.self, from: data) {
            applied = saved
        }
        read()
        let timer = Timer(timeInterval: Self.lookEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.look() }
        }
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    /// The footer's ×: away until something else is wrong.
    func dismiss() {
        warning.dismiss()
        show()
    }

    // MARK: - the file

    private func look() {
        guard !asking else { return }
        if let retryAt {
            if Date() >= retryAt { read() }
            return
        }
        if !paths.isEmpty, LuaFiles.marks(paths) != marks { read() }
    }

    private func read() {
        asking = true
        retryAt = nil
        let known = paths
        // Before the core reads them: a file saved while it reads is another mark at the next look.
        let before = LuaFiles.marks(known)
        DispatchQueue.global(qos: .utility).async { [weak self] in
            var reading: LuaReading?
            switch KeepCLI.run(KeepCLI.bundledPath, ["lua", "conferir", "--json"], within: 20, name: "keep lua conferir") {
            case .success(let output):
                reading = LuaReading.parse(output.data)
                if reading == nil { Trace.log("lua", "keep lua conferir: uma resposta que não li (\(output.status))") }
            case .failure(let problem):
                Trace.log("lua", problem.description)
            }
            DispatchQueue.main.async {
                guard let self else { return }
                self.asking = false
                guard let reading else {
                    self.retryAt = Date().addingTimeInterval(Self.retryAfter)
                    return
                }
                let now = [reading.file] + reading.modules
                self.marks = now == known ? before : LuaFiles.marks(now)
                self.paths = now
                self.take(reading)
            }
        }
    }

    /// A reading: its look adopted, what is wrong said, the runner started or stopped. A file that did not run changes
    /// nothing but the footer: the app keeps what it had, and so does the runner.
    private func take(_ reading: LuaReading) {
        var problems = reading.problems
        fileProblems = reading.problems
        if reading.ran {
            problems += adoptLook(of: reading)
            ShortcutsFile.shared.adoptLua(reading.shortcuts)
            wantsRunner = reading.automates
            if wantsRunner { startRunner() } else { stopRunner() }
        }
        Trace.log("lua", "\(reading.file): \(problems.isEmpty ? "certo" : problems.joined(separator: " | "))")
        say(LuaReading.line(problems, file: reading.file))
    }

    /// The file's theme and font, laid over the palette's; what this Mac does not have is said and left as it was.
    private func adoptLook(of reading: LuaReading) -> [String] {
        var problems: [String] = []
        var file = TerminalLook(theme: reading.theme, fontFamily: reading.fontFamily, fontSize: reading.fontSize)
        var kept = Set<PartialKeyPath<TerminalLook>>()
        if let theme = reading.theme {
            let missing = LuaReading.themeNames(theme).filter { ThemeCatalog.path(of: $0) == nil }
            if !missing.isEmpty {
                problems.append("keep.config.tema: não há \(missing.joined(separator: " nem ")) neste Mac")
                kept.insert(\TerminalLook.theme)
            }
        }
        if let family = reading.fontFamily {
            let installed = NSFontManager.shared.availableFontFamilies
                .first { $0.caseInsensitiveCompare(family) == .orderedSame }
            if let installed {
                file.fontFamily = installed
            } else {
                problems.append("keep.config.fonte.familia: não há \(family) neste Mac")
                kept.insert(\TerminalLook.fontFamily)
            }
        }
        var prefs = GhosttyApp.prefs
        let current = TerminalLook(theme: prefs.theme, fontFamily: prefs.fontFamily, fontSize: prefs.fontSize)
        let (next, now) = TerminalLook.merge(current: current, applied: applied, file: file, kept: kept)
        if now != applied {
            applied = now
            try? FileManager.default.createDirectory(
                at: Self.appliedFile.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? JSONEncoder().encode(now).write(to: Self.appliedFile, options: .atomic)
        }
        prefs.theme = next.theme
        prefs.fontFamily = next.fontFamily
        prefs.fontSize = next.fontSize
        GhosttyApp.shared.adopt(prefs)
        return problems
    }

    /// What the footer says now; nothing wrong also forgets the one put away, so the same problem made again is said.
    private func say(_ line: String?) {
        warning.said(line, until: nil)
        if line == nil { warning.dismissed = nil }
        show()
    }

    private func show() {
        if problem != warning.shown { problem = warning.shown }
    }

    // MARK: - keep lua rodar

    private func startRunner() {
        guard runner == nil, restart == nil else { return }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: KeepCLI.bundledPath)
        process.arguments = ["lua", "rodar", "--com-o-app"]
        let environment = KeepCLI.environment(ProcessInfo.processInfo.environment)
        KeepCLI.prepare(environment)
        process.environment = environment
        // Its standard input is this end, and the system closes it when the app is gone. Only the app holds it: a
        // program started after this one keeps nothing of it open.
        let input = Pipe()
        _ = fcntl(input.fileHandleForWriting.fileDescriptor, F_SETFD, FD_CLOEXEC)
        let errors = Pipe()
        process.standardInput = input
        process.standardOutput = FileHandle.nullDevice
        process.standardError = errors
        errors.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let data = handle.availableData
            if data.isEmpty {
                handle.readabilityHandler = nil
                return
            }
            DispatchQueue.main.async { self?.heard(data) }
        }
        process.terminationHandler = { [weak self] ended in
            let status = ended.terminationStatus
            DispatchQueue.main.async { self?.ended(ended, status: status) }
        }
        do {
            try process.run()
        } catch {
            Trace.log("lua", "keep lua rodar não abriu: \(error.localizedDescription)")
            return
        }
        runner = process
        runnerInput = input
        runnerSaid = ""
        runnerStarted = Date()
        Trace.log("lua", "keep lua rodar \(process.processIdentifier)")
    }

    private func stopRunner() {
        restart?.cancel()
        restart = nil
        guard let process = runner else { return }
        runner = nil
        try? runnerInput?.fileHandleForWriting.close()
        runnerInput = nil
        process.terminate()
        Trace.log("lua", "keep lua rodar \(process.processIdentifier) parado: o arquivo não tem layout nem keep.ao")
    }

    /// The runner's error output: each problem of the file it says, the footer's line, unless it is one the core
    /// already said of the file.
    private func heard(_ data: Data) {
        runnerSaid += String(decoding: data, as: UTF8.self)
        while let newline = runnerSaid.firstIndex(of: "\n") {
            let line = String(runnerSaid[..<newline])
            runnerSaid.removeSubrange(...newline)
            guard let said = LuaReading.runnerProblem(line) else { continue }
            Trace.log("lua", line)
            if !fileProblems.contains(said) { say(LuaReading.named(said, file: paths.first ?? "config.lua")) }
        }
        // A print that never ends its line is never kept whole.
        if runnerSaid.utf8.count > 64 * 1024 { runnerSaid = "" }
    }

    /// The runner gone: 0 is the file gone, and a reading that finds it again starts another; anything else is a stop
    /// on a problem, started again later each time.
    private func ended(_ process: Process, status: Int32) {
        guard process === runner else { return }
        runner = nil
        runnerInput = nil
        let ran = Date().timeIntervalSince(runnerStarted)
        guard wantsRunner, status != 0 else {
            Trace.log("lua", "keep lua rodar saiu com \(status) depois de \(Int(ran)) s")
            return
        }
        let delay = waits.stopped(after: ran)
        Trace.log("lua", "keep lua rodar saiu com \(status) depois de \(Int(ran)) s; de novo em \(Int(delay)) s")
        let work = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.restart = nil
                if self.wantsRunner { self.startRunner() }
            }
        }
        restart = work
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }
}
