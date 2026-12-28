import Foundation

/// Running the `keep` that goes inside the app for what it answers in JSON —
/// `keep ia …` (the AI accounts, how much of each is spent, which AI each tab
/// runs on and putting it on another) and `keep worktrees …` (the worktrees a
/// tab's conversation made) — and hearing what it printed.
///
/// The core knows things this app should not have to: where every login is
/// kept, whose each one is, which process holds each tab and which account
/// it runs on, how to put a conversation on another account. It is the same
/// code in the Windows app, and it answers here in JSON on its standard
/// output. What is common to asking it is here: told which daemon the app is
/// using, since a test app runs against one of its own, and which home it
/// reads, since a test app reads a made-up one; read while it runs, so a long
/// answer cannot fill the pipe and stall the process writing it; and killed
/// when it outlives its time, since an answer held up by a hung process
/// would be a button that does nothing.
///
/// Blocking; call it off the main thread.
enum KeepCLI {
    /// What came back: how it exited, and everything it printed.
    struct Output {
        let status: Int32
        let data: Data
    }

    struct Failure: Error, CustomStringConvertible {
        let description: String
        /// How the process exited, when that is what went wrong.
        var status: Int32?
        init(_ description: String, status: Int32? = nil) {
            self.description = description
            self.status = status
        }
    }

    /// `name` is how the helper is called in what goes wrong: "o keep ia
    /// passou de 40 s". `input` goes to its standard input, which is then
    /// closed: a secret never goes on the command line, where `ps` shows it.
    static func run(
        _ helper: String, _ arguments: [String], within seconds: TimeInterval, name: String, input: Data? = nil
    ) -> Result<Output, Failure> {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: helper)
        process.arguments = arguments
        let environment = environment(ProcessInfo.processInfo.environment)
        prepare(environment)
        process.environment = environment
        let output = Pipe()
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        let entry = input.map { _ in Pipe() }
        if let entry { process.standardInput = entry }

        let finished = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in finished.signal() }
        do {
            try process.run()
        } catch {
            return .failure(Failure("\(name) não abriu: \(error.localizedDescription)"))
        }
        if let entry, let input {
            entry.fileHandleForWriting.write(input)
            try? entry.fileHandleForWriting.close()
        }
        // Read while it runs, so a large answer cannot fill the pipe and
        // stall the process that is writing it.
        var data = Data()
        let reading = DispatchGroup()
        reading.enter()
        DispatchQueue.global(qos: .userInitiated).async {
            data = output.fileHandleForReading.readDataToEndOfFile()
            reading.leave()
        }
        guard finished.wait(timeout: .now() + seconds) == .success else {
            process.terminate()
            _ = finished.wait(timeout: .now() + 1)
            return .failure(Failure("o \(name) passou de \(Int(seconds)) s"))
        }
        _ = reading.wait(timeout: .now() + 2)
        return .success(Output(status: process.terminationStatus, data: data))
    }

    // MARK: - what it runs with

    /// What the core is told, on top of the app's own environment: the daemon
    /// the app uses (`KEEP_SOCKET`), where its pictures of the tabs are kept
    /// (`KEEP_RESTAURO_ESTADO`, see `TabRestore.folder`), and — for an app
    /// that reads a made-up home (`KEEP_AI_USAGE_HOME`, which every test build
    /// sets) — that home and a state folder inside it (`KEEP_IA_HOME`,
    /// `KEEP_IA_ESTADO`), so the core reads and writes there and nowhere else.
    ///
    /// The home alone is not enough. Where the home does not reach — the
    /// login Claude Code keeps in the Keychain, the services a token is shown
    /// to — a test app is kept off the real ones too, unless its test names
    /// stand-ins of its own: the Keychain is answered by a stand-in that has
    /// nothing in it (`KEEP_IA_SECURITY`, written by `prepare`), and the
    /// services' addresses point at a port on this machine where nothing
    /// listens. A test build must never show, measure or send a real login.
    static func environment(_ base: [String: String]) -> [String: String] {
        var environment = base
        // The app asks for itself, never as a tab: what a tab's shell or Claude Code left in the environment the app
        // was started from is not the app's, and the core lets only the app change the e-mail accounts, out of any
        // tab (`keep ia email`, docs/ia.md).
        environment["KEEP_WORKSPACE"] = nil
        environment["CLAUDECODE"] = nil
        environment["CODEX_THREAD_ID"] = nil
        environment["KEEP_SOCKET"] = Daemon.socketPath
        environment["KEEP_RESTAURO_ESTADO"] = TabRestore.folder
        guard let home = madeUpHome(base) else { return environment }
        let state = (home as NSString).appendingPathComponent(".keep-ia-estado")
        environment["KEEP_IA_HOME"] = home
        environment["KEEP_IA_ESTADO"] = state
        if base["KEEP_IA_SECURITY"] == nil {
            environment["KEEP_IA_SECURITY"] = (state as NSString).appendingPathComponent(noKeychainName)
        }
        // The core's own names for the stand-ins, and the older ones it still
        // takes: a test that named either keeps it.
        let services: [(String, [String])] = [
            ("KEEP_IA_PERFIL_URL", ["KEEP_IA_PERFIL_URL", "CLAUDE_KIT_PERFIL_URL"]),
            ("KEEP_IA_CLAUDE_URL", ["KEEP_IA_CLAUDE_URL", "KEEP_AI_USAGE_CLAUDE_URL"]),
            ("KEEP_IA_CODEX_URL", ["KEEP_IA_CODEX_URL", "KEEP_AI_USAGE_CODEX_URL"]),
            ("KEEP_IA_OPENROUTER_URL", ["KEEP_IA_OPENROUTER_URL"]),
            // The Banco Central's PTAX, for the Jev's figures in reais.
            ("KEEP_IA_PTAX_URL", ["KEEP_IA_PTAX_URL"]),
            // The page a connection to OpenRouter opens in the browser.
            ("KEEP_IA_OPENROUTER_AUTH_URL", ["KEEP_IA_OPENROUTER_AUTH_URL"]),
            // The renewal of the logins (`keep ia renovar`): a refresh token
            // of the made-up home is never sent anywhere either.
            ("KEEP_IA_TOKEN_URL", ["KEEP_IA_TOKEN_URL"]),
        ]
        for (name, names) in services where !names.contains(where: { base[$0] != nil }) {
            environment[name] = nowhere
        }
        return environment
    }

    /// The home a test app reads instead of the person's, if it reads one.
    static func madeUpHome(_ environment: [String: String]) -> String? {
        environment["KEEP_AI_USAGE_HOME"].flatMap { $0.isEmpty ? nil : $0 }
    }

    /// A port on this machine where nothing listens: a request made there
    /// fails at once, and no token leaves the machine.
    static let nowhere = "http://127.0.0.1:9"

    /// The Keychain of a test app: `security` as the core calls it, answering
    /// that there is no such item (44, `errSecItemNotFound`) to every question.
    static let noKeychainName = "sem-chaveiro"
    static let noKeychain = "#!/bin/sh\n# Keychain de um app de teste: nenhum item.\nexit 44\n"

    /// The stand-in Keychain in place before the core looks for it. Written
    /// into the made-up home's state folder, never anywhere else; a home that
    /// cannot be written to leaves the core unable to read any login, which
    /// is still not the real one.
    static func prepare(_ environment: [String: String]) {
        guard let state = environment["KEEP_IA_ESTADO"],
              let security = environment["KEEP_IA_SECURITY"],
              security == (state as NSString).appendingPathComponent(noKeychainName),
              !FileManager.default.isExecutableFile(atPath: security)
        else { return }
        try? FileManager.default.createDirectory(atPath: state, withIntermediateDirectories: true)
        guard FileManager.default.createFile(atPath: security, contents: Data(noKeychain.utf8)) else { return }
        chmod(security, 0o755)
    }

    /// An executable file. A directory passes `isExecutableFile` — it can be
    /// searched — and `/var/empty` is what the tests point the helpers at to
    /// say there is none.
    static func isRunnable(_ path: String) -> Bool {
        var directory: ObjCBool = false
        return !path.isEmpty
            && FileManager.default.fileExists(atPath: path, isDirectory: &directory)
            && !directory.boolValue
            && FileManager.default.isExecutableFile(atPath: path)
    }

    /// The `keep` inside the app: `Contents/Resources/keep`, the one every
    /// tab runs.
    static var bundledPath: String {
        Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/keep").path
    }

    /// Where the `keep` to ask is, or nil when there is none: `named`, when
    /// the environment names one — then the only place looked at, so a test
    /// that points it at nothing gets nothing rather than the app's own —
    /// and otherwise the app's. Whatever is named is called exactly as the
    /// app's `keep` would be: the command's group first (`ia …`,
    /// `worktrees …`).
    static func path(named: String?, bundled: String? = nil) -> String? {
        if let named { return isRunnable(named) ? named : nil }
        let bundled = bundled ?? bundledPath
        return isRunnable(bundled) ? bundled : nil
    }
}

/// `keep ia`: the order of priority among the AI accounts, what each has
/// spent, the logins, and which account each tab runs on.
///
/// Every decision about an account or a credential is the core's — it reads
/// the logins, the order and the tabs' processes. The app shows what the core
/// says and asks it for changes, in its words: always `--json`, one object
/// printed, `"versao": 1`; exit 0 for `ok: true`, 1 for `ok: false` (the
/// object printed all the same, with a `motivo` and a `detalhe` in
/// Portuguese to show), 2 for a question asked wrong. A value travels inside
/// its option (`--ws=<name>`), so a workspace whose name starts with a dash
/// is still a workspace and not an option.
///
/// No `keep` to ask, no feature: the footer's arrows and "+" and the tabs'
/// chevrons are only there when there is one.
enum AIHelper {
    /// The key for Claude following the order of priority: whichever account
    /// of it can take work first.
    static let followOrder = "claude:ordem"

    /// The deadlines below are the contract's; a test that waits them out
    /// takes them down to a fraction.
    nonisolated(unsafe) static var timeScale: Double = 1

    /// Where the `keep` to ask is, or nil when there is none to ask.
    ///
    /// `KEEP_IA_BIN`, when it is set, is the only place looked at (a test
    /// that points it at nothing gets no helper, rather than the app's own),
    /// and it is called as the app's `keep` is: `ia` first. Otherwise the
    /// `keep` inside the app.
    static var path: String? { path(environment: ProcessInfo.processInfo.environment) }

    static func path(environment: [String: String], bundled: String? = nil) -> String? {
        KeepCLI.path(named: environment["KEEP_IA_BIN"], bundled: bundled)
    }

    /// A key the core takes: `claude:<name>`, `gpt:<name>`, or
    /// `claude:ordem`. Refused here before anything runs, so nothing that
    /// arrives from a file can become an option or a path on the way out.
    static func isValidKey(_ key: String) -> Bool {
        key.range(of: #"^(claude|gpt|gemini):[^\s/:]+$"#, options: .regularExpression) != nil
    }

    /// What a login can be opened for: an account of either AI, or the key
    /// the Jev spends on OpenRouter (`keep ia login openrouter`), which is no
    /// account of the order.
    enum Service: String {
        case claude
        case gpt
        case openrouter
        /// Google's own program (Antigravity CLI), which signs in by itself.
        case gemini
    }

    /// Where a tab's AI was chosen, for the core's record of who put a tab on an account (`--por`): the tab's own
    /// chevron (on its row or in the strip), or the one on the workspace's header, which is the general tab's.
    enum ChoiceOrigin: String {
        case tabMenu = "menu"
        case workspaceHeader = "cabecalho"
    }

    /// Why the core did not do it: its `motivo` (`ocupada`,
    /// `outro-programa`, …) when it gave one, and what to tell the person.
    ///
    /// `precisa-login` is a step rather than a failure: the account has no
    /// login of its own for a tab yet, and the core has opened one in a tab —
    /// `aba_login`, in `ws_login` — that puts the tab on the account itself
    /// once it is through. The conversation has not been touched.
    struct Problem: Error, Equatable {
        let reason: String?
        let detail: String
        var login: (workspace: String?, tab: UInt32)? = nil

        static func == (a: Problem, b: Problem) -> Bool {
            a.reason == b.reason && a.detail == b.detail
                && a.login?.workspace == b.login?.workspace && a.login?.tab == b.login?.tab
        }
    }

    // MARK: - asking

    /// One place up or down the order, from the footer's arrows (the core
    /// writes down every change of the order and where it came from). The
    /// answer is the order as the core now has it.
    static func moveOrder(_ key: String, up: Bool) -> Result<[String], Problem> {
        guard isValidKey(key), key != followOrder else { return .failure(invalid(key)) }
        return ask(["ordem", "mover", key, up ? "cima" : "baixo", "--por=setas", "--json"], within: 10 * timeScale)
            .map { ($0["ordem"] as? [String]) ?? [] }
    }

    /// An account turned off or on by its switch in the footer: kept and measured, but no conversation uses it
    /// while off. The answer is the keys turned off.
    static func setAccountOff(_ key: String, _ off: Bool, fable: Bool = false) -> Result<[String], Problem> {
        guard isValidKey(key), key != followOrder else { return .failure(invalid(key)) }
        return ask(["ordem", off ? "desligar" : "ligar", key] + (fable ? ["--fable"] : []) + ["--json"], within: 10 * timeScale)
            .map { ($0[fable ? "semFable" : "desligadas"] as? [String]) ?? [] }
    }

    static func setMinutesPerPercent(_ value: String, account key: String?) -> Result<Void, Problem> {
        if let key, (!isValidKey(key) || !key.hasPrefix("claude:") || key == followOrder) { return .failure(invalid(key)) }
        return ask(["ordem", "tempo-1pct", value] + (key.map { [$0] } ?? []) + ["--json"], within: 10 * timeScale).map { _ in () }
    }

    /// What deleting an account would do, as the core words the question to ask before it (`keep ia contas excluir
    /// --seco`): the same words on the Mac and on Windows. `last`: it is the last account of its service, and the
    /// question says so.
    struct Removal: Equatable {
        let key: String
        let title: String
        let detail: String
        let action: String
        let last: Bool
    }

    static func removalPlan(_ key: String) -> Result<Removal, Problem> {
        let openRouter = key == "openrouter"
        guard openRouter || (isValidKey(key) && key != followOrder) else { return .failure(invalid(key)) }
        let command = openRouter ? ["jev", "desconectar"] : ["contas", "excluir", key]
        return ask(command + ["--seco", "--json"], within: 20 * timeScale).flatMap { answer in
            guard let question = answer["pergunta"] as? [String: Any],
                  let title = question["titulo"] as? String,
                  let detail = question["detalhe"] as? String,
                  let action = question["acao"] as? String
            else {
                return .failure(Problem(reason: "erro", detail: "O keep ia não disse o que a exclusão faria."))
            }
            return .success(Removal(
                key: openRouter ? key : (answer["conta"] as? String) ?? key, title: title, detail: detail, action: action,
                last: (answer["ultima"] as? Bool) == true))
        }
    }

    /// Delete an account, after the person said yes to `removalPlan`'s question: its tabs go to another account,
    /// its logins leave this Mac and it leaves the order. `last` is that yes to it being the last of its service.
    /// The answer is what was done, in a sentence. Moving tabs can take the seconds a switch takes, each.
    static func removeAccount(_ key: String, last: Bool) -> Result<String, Problem> {
        if key == "openrouter" {
            return ask(["jev", "desconectar", "--confirmar", "--json"], within: 30 * timeScale)
                .map { ($0["feito"] as? String) ?? "" }
        }
        guard isValidKey(key), key != followOrder else { return .failure(invalid(key)) }
        return ask(["contas", "excluir", key] + (last ? ["--ultima"] : []) + ["--json"], within: 300 * timeScale)
            .map { ($0["feito"] as? String) ?? "" }
    }

    /// A password kept for the AI: what it is for, and since when ("04/12 17:30"). Never its value.
    struct KeptPassword: Equatable {
        let name: String
        let since: String
    }

    /// The passwords the person kept with the "Senha" key at the top of the window (pedidos de 04/12/2026), for the
    /// AI to use through `keep ia senha usar --nome` without them going through the chat: their names only.
    static func passwords() -> Result<[KeptPassword], Problem> {
        ask(["senha", "listar", "--json"], within: 10 * timeScale).map { answer in
            ((answer["senhas"] as? [[String: Any]]) ?? []).compactMap { item in
                (item["nome"] as? String).map { KeptPassword(name: $0, since: (item["desde"] as? String) ?? "") }
            }
        }
    }

    /// Keep `password` under `name`, in the Keychain, by the core: sent on standard input, never on the command
    /// line. `editing`: the name of the one being edited, which becomes `name`; an empty password then keeps its
    /// value. The names go as `--nome=…`, one argument, so a name that reads like an option stays a name.
    static func savePassword(_ password: String, name: String, editing: String?) -> Result<Void, Problem> {
        ask(["senha", "guardar", "--nome=\(name)"] + (editing.map { ["--editar=\($0)"] } ?? []) + ["--json"],
            within: 20 * timeScale, input: Data((password + "\n").utf8)).map { _ in () }
    }

    /// Delete the password of this name.
    static func deletePassword(named name: String) -> Result<Void, Problem> {
        ask(["senha", "apagar", "--nome=\(name)", "--json"], within: 20 * timeScale).map { _ in () }
    }

    /// An e-mail account the AI sends by (pedido de 05/12/2026), as the core lists it: never its password.
    struct EmailAccount: Equatable {
        let name: String
        let address: String
        let display: String
        let server: String
        let port: Int
        /// "starttls" (the 587) or "tls" (the 465).
        let security: String
        let user: String
        /// Addresses and "@domains" it may write to, besides its own.
        let allowed: [String]
        /// "Permitir qualquer destinatário".
        let anyone: Bool
        let perHour: Int
        let perDay: Int
        let sizeMB: Int
        let on: Bool
        let isDefault: Bool
        /// What it sent in the last hour and in the last day.
        let usedHour: Int
        let usedDay: Int
    }

    /// A mail service the sheet fills the server in for, by the address's domain or by the person's choice.
    struct EmailProvider: Equatable {
        let id: String
        let name: String
        let server: String
        let port: Int
        let security: String
        let domains: [String]
        let hint: String
    }

    /// One attempt from the core's record, which keeps no body and no attachment: when, by which account, to whom,
    /// the subject, and "enviado", "recusado" (by the Keep) or "falhou" (on the way, or at the server).
    struct EmailSent: Equatable {
        let when: String
        let account: String
        let to: [String]
        let subject: String
        let result: String
        let detail: String
    }

    struct EmailBook: Equatable {
        let accounts: [EmailAccount]
        let providers: [EmailProvider]
        let sent: [EmailSent]
    }

    /// What the sheet's form holds: the account, and its password while it is being kept.
    struct EmailDraft: Equatable {
        var name = ""
        var address = ""
        var display = ""
        var server = ""
        var port = 587
        var security = "starttls"
        var user = ""
        var password = ""
        /// As typed: addresses and domains separated by commas or spaces.
        var allowed = ""
        var anyone = false
        var perHour = 30
        var perDay = 100
        var sizeMB = 10
    }

    /// The accounts, the services the sheet knows and the last attempts (`keep ia email`).
    static func emailBook() -> Result<EmailBook, Problem> {
        ask(["email", "contas", "--json"], within: 10 * timeScale).map { answer in
            let number = { (item: [String: Any], key: String) in (item[key] as? NSNumber)?.intValue ?? 0 }
            let accounts = ((answer["contas"] as? [[String: Any]]) ?? []).compactMap { item -> EmailAccount? in
                guard let name = item["nome"] as? String else { return nil }
                let used = (item["usados"] as? [String: Any]) ?? [:]
                return EmailAccount(
                    name: name, address: (item["endereco"] as? String) ?? "", display: (item["exibicao"] as? String) ?? "",
                    server: (item["servidor"] as? String) ?? "", port: number(item, "porta"),
                    security: (item["seguranca"] as? String) ?? "starttls", user: (item["usuario"] as? String) ?? "",
                    allowed: (item["permitidos"] as? [String]) ?? [], anyone: (item["qualquer"] as? Bool) == true,
                    perHour: number(item, "por_hora"), perDay: number(item, "por_dia"), sizeMB: number(item, "tamanho_mb"),
                    on: (item["ligada"] as? Bool) != false, isDefault: (item["padrao"] as? Bool) == true,
                    usedHour: number(used, "hora"), usedDay: number(used, "dia"))
            }
            let providers = ((answer["provedores"] as? [[String: Any]]) ?? []).compactMap { item -> EmailProvider? in
                guard let id = item["id"] as? String, let name = item["nome"] as? String else { return nil }
                return EmailProvider(
                    id: id, name: name, server: (item["servidor"] as? String) ?? "", port: number(item, "porta"),
                    security: (item["seguranca"] as? String) ?? "starttls", domains: (item["dominios"] as? [String]) ?? [],
                    hint: (item["dica"] as? String) ?? "")
            }
            let sent = ((answer["enviados"] as? [[String: Any]]) ?? []).map { item in
                EmailSent(
                    when: (item["quando"] as? String) ?? "", account: (item["conta"] as? String) ?? "",
                    to: ((item["para"] as? [String]) ?? []) + ((item["cc"] as? [String]) ?? []),
                    subject: (item["assunto"] as? String) ?? "", result: (item["resultado"] as? String) ?? "",
                    detail: (item["detalhe"] as? String) ?? "")
            }
            return EmailBook(accounts: accounts, providers: providers, sent: sent)
        }
    }

    /// Keep the account, by the core: the whole of it in JSON on standard input, the password with it, never on the
    /// command line. `editing`: the name of the one being edited, which becomes `draft.name`; an empty password then
    /// keeps the one kept.
    static func saveEmail(_ draft: EmailDraft, editing: String?) -> Result<Void, Problem> {
        let account: [String: Any] = [
            "nome": draft.name, "endereco": draft.address, "exibicao": draft.display, "servidor": draft.server,
            "porta": draft.port, "seguranca": draft.security, "usuario": draft.user, "senha": draft.password,
            "permitidos": draft.allowed, "qualquer": draft.anyone, "por_hora": draft.perHour, "por_dia": draft.perDay,
            "tamanho_mb": draft.sizeMB,
        ]
        guard let input = try? JSONSerialization.data(withJSONObject: account) else {
            return .failure(Problem(reason: "erro", detail: "A conta não virou JSON."))
        }
        return ask(["email", "guardar"] + (editing.map { ["--editar=\($0)"] } ?? []) + ["--json"],
                   within: 20 * timeScale, input: input).map { _ in () }
    }

    /// Delete the account, and its password from the Keychain.
    static func deleteEmail(named name: String) -> Result<Void, Problem> {
        ask(["email", "apagar", "--conta=\(name)", "--json"], within: 20 * timeScale).map { _ in () }
    }

    /// The one used when the AI names none.
    static func makeDefaultEmail(named name: String) -> Result<Void, Problem> {
        ask(["email", "padrao", "--conta=\(name)", "--json"], within: 10 * timeScale).map { _ in () }
    }

    /// Switched off, the account sends nothing, and the AI is no longer told of it.
    static func turnEmail(named name: String, on: Bool) -> Result<Void, Problem> {
        ask(["email", on ? "ligar" : "desligar", "--conta=\(name)", "--json"], within: 10 * timeScale).map { _ in () }
    }

    /// A message from the account to its own address, through its server: what the server said, in a sentence.
    static func testEmail(named name: String) -> Result<String, Problem> {
        ask(["email", "testar", "--conta=\(name)", "--json"], within: 150 * timeScale).map { answer in
            let to = ((answer["aceitos"] as? [String]) ?? []).joined(separator: ", ")
            return "Mensagem de teste enviada para \(to); o servidor aceitou."
        }
    }

    /// A new tab in `workspace` where a login to another account is made;
    /// the answer is where the core opened it. The Gemini's starts in the
    /// folder of `tab`.
    static func signIn(
        _ service: Service, workspace: String, beside tab: UInt32? = nil
    ) -> Result<(workspace: String, tab: UInt32), Problem> {
        ask(["entrar", service.rawValue, "--ws=\(workspace)"] + (tab.map { ["--aba=\($0)"] } ?? []) + ["--json"],
            within: 20 * timeScale)
            .flatMap { answer in
                guard let opened = answer["ws"] as? String,
                      let tab = (answer["aba"] as? NSNumber)?.uint32Value
                else {
                    return .failure(Problem(reason: "erro", detail: "O keep ia não disse qual aba abriu."))
                }
                return .success((opened, tab))
            }
    }

    /// Put a tab on another AI or account. `interrupt` is the person's yes to
    /// stopping what the tab is doing, asked for after the core said it was
    /// busy.
    static func switchAccount(
        workspace: String, tab: UInt32, to key: String, interrupt: Bool, origin: ChoiceOrigin
    ) -> Result<String, Problem> {
        guard isValidKey(key) else { return .failure(invalid(key)) }
        var arguments = ["trocar", "--ws=\(workspace)", "--aba=\(tab)", "--para=\(key)", "--por=\(origin.rawValue)"]
        if interrupt { arguments.append("--interromper") }
        arguments.append("--json")
        return ask(arguments, within: 40 * timeScale).map { ($0["feito"] as? String) ?? "" }
    }

    /// Which readings a question about usage is after.
    enum Measure: Equatable {
        /// The accounts whose reading is due — five minutes between two,
        /// sooner after a failure — and what the others last said.
        case due
        /// "Medir agora": every account, within the core's own limits (one
        /// such round in 15 s, never through a service's "too many requests").
        case now
        /// What the core last measured, without asking any service: which
        /// accounts there are, a moment after a login changes.
        case cached
        /// This account now — a login just made — and the others as they are.
        case only(String)

        var arguments: [String] {
            switch self {
            case .due: return []
            case .now: return ["--agora"]
            case .cached: return ["--cache"]
            case .only(let key): return ["--conta=\(key)"]
            }
        }

        /// How the trace names it.
        var label: String {
            switch self {
            case .due: return "devidas"
            case .now: return "agora"
            case .cached: return "cache"
            case .only(let key): return "conta \(key)"
            }
        }

        /// A round asks the services, each within 15 s, and a login whose
        /// owner is not known yet asks once more; the cache asks nobody.
        var deadline: TimeInterval {
            switch self {
            case .cached: return 15
            case .due, .now, .only: return 60
            }
        }
    }

    /// Every account, in the order of priority, and what each last said
    /// about its allowance (`keep ia uso`).
    static func usage(_ measure: Measure = .due) -> Result<UsageAnswer, Problem> {
        if case .only(let key) = measure, !isValidKey(key) || key == followOrder {
            return .failure(invalid(key))
        }
        return askRaw(["uso"] + measure.arguments + ["--json"], within: measure.deadline * timeScale)
            .flatMap { data in
                guard let answer = UsageAnswer.decode(data) else {
                    return .failure(Problem(reason: "erro", detail: "O keep ia uso respondeu algo que não dá para ler."))
                }
                return .success(answer)
            }
    }

    /// What the Jev can still spend of OpenRouter's credit (`keep ia jev`).
    /// The core keeps the cadence, as it does for the accounts; `jev` in the
    /// answer is nil when this Mac has no key of the Jev's.
    static func jev(_ measure: Measure = .due) -> Result<JevAnswer, Problem> {
        let arguments: [String]
        switch measure {
        case .now: arguments = ["--agora"]
        case .cached: arguments = ["--cache"]
        case .due, .only: arguments = []
        }
        return askRaw(["jev"] + arguments + ["--json"], within: 30 * timeScale)
            .flatMap { data in
                guard let answer = JevAnswer.decode(data) else {
                    return .failure(Problem(reason: "erro", detail: "O keep ia jev respondeu algo que não dá para ler."))
                }
                return .success(answer)
            }
    }

    /// The footer's switches as the core finds them (`keep ia automacao`), or
    /// one of them turned on or off first, and the state after it.
    static func automation(set change: (Automation.Switch, Bool)? = nil) -> Result<Automation, Problem> {
        var arguments = ["automacao"]
        if let (which, on) = change { arguments += [which.rawValue, on ? "ligar" : "desligar"] }
        return askRaw(arguments + ["--json"], within: 20 * timeScale)
            .flatMap { data in
                guard let answer = Automation.decode(data) else {
                    return .failure(Problem(reason: "erro", detail: "O keep ia automacao respondeu algo que não dá para ler."))
                }
                return .success(answer)
            }
    }

    /// The models the Gemini offers this account, asked of its program (`keep ia modelos --gemini`).
    static func geminiModels() -> [GeminiModel]? {
        (try? askRaw(["modelos", "--gemini", "--json"], within: 20 * timeScale).get()).flatMap(GeminiModel.decode)
    }

    /// Which AI and which account each tab runs on (`keep ia abas`), as
    /// printed: `AITabAccounts` reads it, and checks it is about the daemon
    /// the app is using.
    static func tabs() -> Result<Data, Problem> {
        askRaw(["abas", "--json"], within: 15 * timeScale)
    }

    /// Whether the app may answer Claude Code's "do you trust this folder?" for the person (`keep ia
    /// pode-confiar`): only where the folder brings nothing Claude Code runs as it opens — a hook, the project's MCP
    /// servers. Otherwise, with no folder to ask about or no core to ask, the question is the person's.
    static func mayTrust(folder: String) -> Result<Void, Problem> {
        guard folder.hasPrefix("/") else {
            return .failure(Problem(reason: "sem-pasta", detail: "O Keep não sabe a pasta desta aba."))
        }
        return askRaw(["pode-confiar", "--pasta=\(folder)", "--json"], within: 10 * timeScale).map { _ in () }
    }

    /// One round of the order being followed (`keep ia sincronizar`): the
    /// tabs on an account that cannot take work moved to the first one that
    /// can, when they are free. The core does nothing while another manager
    /// of the accounts is installed, and says so.
    ///
    /// A round can switch three tabs, each the seconds a switch takes; it is
    /// given time for that and more, since a switch cut off half way leaves
    /// a tab at its shell.
    static func sync() -> Result<[String: Any], Problem> {
        ask(["sincronizar", "--json"], within: 300 * timeScale)
    }

    /// One round of the logins kept alive (`keep ia renovar`): every login of
    /// Claude the core looks after, renewed before it runs out, and the one
    /// at rest renewed before its refresh dies unseen — what lets a tab move
    /// to any account without a new sign-in. Each renewal is one request of
    /// at most thirty seconds, under Claude Code's own lock.
    static func renew() -> Result<[String: Any], Problem> {
        ask(["renovar", "--json"], within: 120 * timeScale)
    }

    private static func invalid(_ key: String) -> Problem {
        Problem(reason: "uso", detail: "“\(key)” não é uma conta que o keep ia conheça.")
    }

    /// One question, and its answer when the answer is yes.
    private static func ask(
        _ arguments: [String], within seconds: TimeInterval, input: Data? = nil
    ) -> Result<[String: Any], Problem> {
        askRaw(arguments, within: seconds, input: input).flatMap { data in
            guard let answer = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                return .failure(Problem(reason: "erro", detail: "O keep ia respondeu algo que não dá para ler."))
            }
            return .success(answer)
        }
    }

    /// One question, and what was printed when the answer is yes — checked
    /// to be an answer of the contract, but not otherwise read.
    private static func askRaw(
        _ arguments: [String], within seconds: TimeInterval, input: Data? = nil
    ) -> Result<Data, Problem> {
        guard let helper = path else {
            return .failure(Problem(reason: "sem-ajudante", detail: "Não há um keep para perguntar."))
        }
        Trace.log("ia", "keep ia \(arguments.joined(separator: " "))")
        switch KeepCLI.run(helper, ["ia"] + arguments, within: seconds, name: "keep ia", input: input) {
        case .failure(let why):
            return .failure(Problem(reason: "erro", detail: why.description))
        case .success(let output):
            guard let answer = try? JSONSerialization.jsonObject(with: output.data) as? [String: Any],
                  (answer["versao"] as? NSNumber)?.intValue == 1
            else {
                return .failure(Problem(
                    reason: "erro",
                    detail: output.status == 2
                        ? "O keep ia não entendeu o pedido."
                        : "O keep ia respondeu algo que não dá para ler (saiu com \(output.status))."))
            }
            if output.status == 0, answer["ok"] as? Bool == true { return .success(output.data) }
            let detail = (answer["detalhe"] as? String).flatMap { $0.isEmpty ? nil : $0 }
                ?? "O keep ia saiu com \(output.status)."
            let login = (answer["aba_login"] as? NSNumber).map {
                (workspace: answer["ws_login"] as? String, tab: $0.uint32Value)
            }
            return .failure(Problem(reason: answer["motivo"] as? String, detail: detail, login: login))
        }
    }
}

/// The tabs back after the computer restarts, from the core (`keep restauro`):
/// it keeps a picture of every tab while the daemon lives and, in the next
/// daemon, brings back the workspaces, each tab in its folder, panes beside
/// the tab they were split from, the names given here and, in a tab that had
/// Claude or Codex, the same conversation, resumed straight away.
enum TabRestore {
    private static var helper: String? {
        let path = KeepCLI.bundledPath
        return FileManager.default.isExecutableFile(atPath: path) ? path : nil
    }

    /// The pictures live in this build's own state folder (`restauro` inside
    /// it): a test build, with a daemon of its own, must never bring the
    /// person's tabs — or start their conversations — into its daemon.
    ///
    /// Every call to the core is told so (`KeepCLI.environment`), and never by
    /// writing it into the app's own environment: libghostty holds on to the
    /// environment it found at `ghostty_init`, and a variable added after that
    /// can move it and free the old one under libghostty. Opened from the Dock,
    /// which starts an app with a dozen variables and no LANG, this app read
    /// freed memory the next time it loaded its config and closed itself as it
    /// came up, every time.
    static var folder: String {
        stateDirectory().appendingPathComponent("restauro", isDirectory: true).path
    }

    /// The tabs of the last daemon, without the conversations: quick, so the
    /// app waits for it before putting anything on screen of a fresh daemon.
    /// Blocking.
    static func tabs() {
        guard let helper else { return }
        let answer = KeepCLI.run(helper, ["restauro", "restaurar", "--fase=abas"], within: 30, name: "keep restauro")
        log(answer)
    }

    /// The conversations still to come back, and a new picture of the tabs.
    /// Blocking, and slow when conversations come back (one at a time).
    static func keep() {
        guard let helper else { return }
        log(KeepCLI.run(helper, ["restauro", "manter"], within: 900, name: "keep restauro"))
    }

    /// What the memory queue reads (`keep restauro memoria`): the memory free, the kernel's pressure, the swap, how
    /// many requests wait and what holds the next back. Blocking; nil when the core did not answer.
    /// What the tab waits for, if it declared so, and the message with its questions (`keep geral espera`). Blocking.
    static func waiting(workspace: String, tab: UInt32) -> [String: Any]? {
        guard let helper,
              case .success(let output) = KeepCLI.run(
                helper, ["geral", "espera", "--workspace", workspace, "--aba", "\(tab)"], within: 10, name: "keep geral"),
              let start = output.data.firstIndex(of: UInt8(ascii: "{"))
        else { return nil }
        return (try? JSONSerialization.jsonObject(with: output.data[start...])) as? [String: Any]
    }

    /// The answer typed into the tab that waits since `since`, as the phone answers it (`keep geral responder`); false
    /// when it was answered meanwhile or waits for something else. Blocking.
    static func answer(workspace: String, tab: UInt32, since: UInt64, text: String) -> Bool {
        guard let helper,
              case .success(let output) = KeepCLI.run(
                helper, ["geral", "responder", "--workspace", workspace, "--aba", "\(tab)", "--espera", "\(since)", "--texto", text],
                within: 15, name: "keep geral"),
              let start = output.data.firstIndex(of: UInt8(ascii: "{")),
              let answer = (try? JSONSerialization.jsonObject(with: output.data[start...])) as? [String: Any]
        else { return false }
        return answer["ok"] as? Bool == true
    }

    static func memory() -> [String: Any]? {
        guard let helper,
              case .success(let output) = KeepCLI.run(helper, ["restauro", "memoria"], within: 10, name: "keep restauro"),
              let start = output.data.firstIndex(of: UInt8(ascii: "{"))
        else { return nil }
        return (try? JSONSerialization.jsonObject(with: output.data[start...])) as? [String: Any]
    }

    /// The conversations left alone for twelve hours out of sight leave
    /// memory, each tab kept with its shell (`keep restauro adormecer`): never
    /// one of `visible`, the tabs on screen, each as workspace and number.
    /// Blocking.
    static func sleep(sparing visible: [(workspace: String, tab: UInt32)]) {
        guard let helper else { return }
        let args = ["restauro", "adormecer"] + visible.flatMap { ["--vista", "\($0.workspace)/\($0.tab)"] }
        let answer = KeepCLI.run(helper, args, within: 300, name: "keep restauro")
        if case .success(let output) = answer,
           String(decoding: output.data, as: UTF8.self).contains("\"adormecidas\":0") { return }
        log(answer)
    }

    /// The conversation of one tab leaves memory now, without the twelve
    /// hours (`keep restauro adormecer --agora`), on the person's word: on
    /// screen or not, but not while it is at work. Blocking. Nil when it
    /// left; otherwise why not, in the core's words, for the person to read.
    static func sleepNow(workspace: String, tab: UInt32?) -> String? {
        guard let helper else { return "o Keep não achou o ajudante do app" }
        // No tab: every tab of the workspace, the general one and those under it.
        let args = ["restauro", "adormecer", "--agora", workspace] + (tab.map { ["--aba", String($0)] } ?? [])
        let answer = KeepCLI.run(helper, args, within: 300, name: "keep restauro")
        log(answer)
        let output: KeepCLI.Output
        switch answer {
        case .success(let done): output = done
        case .failure(let problem): return "o ajudante falhou (\(problem.description))"
        }
        guard let start = output.data.firstIndex(of: UInt8(ascii: "{")),
              let body = (try? JSONSerialization.jsonObject(with: output.data[start...])) as? [String: Any]
        else { return "o ajudante respondeu algo ilegível" }
        // The core could not even list the tabs (the daemon did not answer): its own word, not "nothing to do".
        if let error = body["erro"] as? String { return error }
        if (body["adormecidas"] as? Int ?? 0) > 0 { return nil }
        let tabs = body["abas"] as? [[String: Any]] ?? []
        return tabs.compactMap { $0["situacao"] as? String }.first
            ?? body["motivo"] as? String ?? "nada a hibernar nesta aba"
    }

    /// Pause a tab (`keep pausar`), or the whole workspace without one, or take it back (`keep retomar`). Nil when
    /// done, else the core's refusal in words.
    static func pause(workspace: String, tab: UInt32?, resume: Bool) -> String? {
        guard let helper else { return "o Keep não achou o ajudante do app" }
        let args = [resume ? "retomar" : "pausar", workspace] + (tab.map { [String($0)] } ?? [])
        let answer = KeepCLI.run(helper, args, within: 120, name: "keep \(args[0])")
        log(answer)
        let output: KeepCLI.Output
        switch answer {
        case .success(let done): output = done
        case .failure(let problem): return "o ajudante falhou (\(problem.description))"
        }
        guard let start = output.data.firstIndex(of: UInt8(ascii: "{")),
              let body = (try? JSONSerialization.jsonObject(with: output.data[start...])) as? [String: Any]
        else { return "o ajudante respondeu algo ilegível" }
        if let error = body["erro"] as? String { return error }
        let failures = (body["falhas"] as? [[String: Any]] ?? []).compactMap { $0["erro"] as? String }
        return failures.isEmpty ? nil : failures.joined(separator: "; ")
    }

    /// One at a time, in the order the tabs were shown.
    private static let waking = DispatchQueue(label: "keep.restore.wake", qos: .userInitiated)

    /// The first tab of a workspace just made becomes its general tab, with
    /// Claude started in it (`keep geral iniciar`). Blocking.
    static func startGeneral(workspace: String, tab: UInt32) {
        guard let helper else { return }
        log(KeepCLI.run(helper, ["geral", "iniciar", "--workspace", workspace, "--aba", String(tab)],
                        within: 60, name: "keep geral"))
    }

    /// The conversation of a tab put to sleep comes back in it as the tab is
    /// shown (`keep restauro acordar`); nothing for any other tab.
    static func wake(workspace: String, tab: UInt32) {
        waking.async {
            guard let helper else { return }
            let answer = KeepCLI.run(
                helper, ["restauro", "acordar", "--workspace", workspace, "--aba", String(tab)],
                within: 120, name: "keep restauro")
            if case .success(let output) = answer {
                let text = String(decoding: output.data, as: UTF8.self)
                if text.contains("\"acordadas\":0") && !text.contains("\"falhas\":[\"") { return }
            }
            log(answer)
        }
    }

    /// The conversations that stopped on a dropped login, network or usage
    /// limit, told to continue once it is back. Blocking: a round that types
    /// waits up to 30 s for the message to reach the transcript. Its log and
    /// state live beside the pictures (`continuar.log`).
    static func resume() {
        guard let helper else { return }
        let answer = KeepCLI.run(helper, ["continuar"], within: 120, name: "keep continuar")
        switch answer {
        case .success(let output):
            let text = String(decoding: output.data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            if text.contains("\"enviadas\":0") || text.contains("outra rodada") { return }
            Trace.log("continuar", text)
        case .failure(let problem):
            Trace.log("continuar", problem.description)
        }
    }

    /// `~/Applications/Ghostty.app`, the stand-in through which Claude Code
    /// opens its `claude-cli://` links in a Keep tab (`keep links`): made, or
    /// brought up to this app's `keep`, once per launch. Blocking.
    static func links() {
        // Only the person's app: a test build (KeepDev) must not put its own
        // `keep` behind their links.
        guard Bundle.main.bundleIdentifier == "dev.luhw.keep", let helper else { return }
        let answer = KeepCLI.run(helper, ["links", "instalar"], within: 60, name: "keep links")
        if case .success(let output) = answer {
            let text = String(decoding: output.data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            if text != "em dia" { Trace.log("links", text) }
        }
    }

    /// The status line and the account hook in Claude Code's settings
    /// (`keep ia ajustar-claude`), put in where they are missing, as the
    /// Windows app does on opening: the bar learns a conversation's model and
    /// effort only from the status line, and a tab switched hot names its
    /// account only through the hook. Once per launch. Blocking.
    static func claudeSettings() {
        // Only the person's app: a test build (KeepDev) must not put its own
        // `keep` in their Claude Code.
        guard Bundle.main.bundleIdentifier == "dev.luhw.keep", let helper else { return }
        switch KeepCLI.run(helper, ["ia", "ajustar-claude"], within: 30, name: "keep ia ajustar-claude") {
        case .success(let output):
            let text = String(decoding: output.data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            // Quiet on the launches that find both in place.
            if text.components(separatedBy: "\"ja-e-do-keep\"").count != 3 { Trace.log("claude-settings", text) }
        case .failure(let problem):
            Trace.log("claude-settings", problem.description)
        }
    }

    private static func log(_ answer: Result<KeepCLI.Output, KeepCLI.Failure>) {
        switch answer {
        case .success(let output):
            let text = String(decoding: output.data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            if text.contains("\"abas\":0,\"conversas\":0") || text.contains("já restaurado") || text.contains("nada a restaurar") {
                return
            }
            Trace.log("restore", text)
        case .failure(let problem):
            Trace.log("restore", problem.description)
        }
    }
}

/// `keep ia senha aprovar`, for as long as the app runs (pedido de 13/12/2026): every `keep ia senha usar` in a tab
/// waits for the person to allow it on a window here (`Session.askPasswordUse`) before the core hands the password to
/// the command, and runs nothing on a no, on no answer in 2 minutes or with the app closed. The core keeps the
/// 15-minute leave, in its memory only: it ends with the app, its input closing. The paired phone may answer the same
/// ask (fase 2): the first answer stands, and one from the phone takes the window here away (`fechar`).
@MainActor
final class PasswordApproval {
    static let shared = PasswordApproval()
    private weak var session: Session?
    private var input: FileHandle?
    /// The questions up, by the core's id: each ends the question unanswered.
    private var open: [String: () -> Void] = [:]

    func start(session: Session) {
        self.session = session
        launch()
    }

    private func launch() {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: KeepCLI.bundledPath)
        process.arguments = ["ia", "senha", "aprovar"]
        let environment = KeepCLI.environment(ProcessInfo.processInfo.environment)
        KeepCLI.prepare(environment)
        process.environment = environment
        let toCore = Pipe()
        let fromCore = Pipe()
        process.standardInput = toCore
        process.standardOutput = fromCore
        process.standardError = FileHandle.nullDevice
        // One that fell is started again: meanwhile a tab's ask finds no one, and runs nothing.
        process.terminationHandler = { _ in
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(5))
                PasswordApproval.shared.launch()
            }
        }
        do {
            try process.run()
        } catch {
            Trace.log("ia", "senha aprovar não abriu: \(error.localizedDescription)")
            return
        }
        input = toCore.fileHandleForWriting
        let reading = fromCore.fileHandleForReading
        Thread.detachNewThread {
            var buffer = Data()
            while true {
                let chunk = reading.availableData
                if chunk.isEmpty { break }
                buffer.append(chunk)
                while let end = buffer.firstIndex(of: 0x0A) {
                    let line = buffer[buffer.startIndex..<end]
                    buffer.removeSubrange(buffer.startIndex...end)
                    guard let ask = (try? JSONSerialization.jsonObject(with: Data(line))) as? [String: Any] else { continue }
                    DispatchQueue.main.async { PasswordApproval.shared.handle(ask) }
                }
            }
        }
    }

    private func handle(_ ask: [String: Any]) {
        // Out of time, or answered on the phone: the window goes; the no it answers then finds the ask gone in the core,
        // and counts for nothing.
        if let id = ask["fechar"] as? String {
            open.removeValue(forKey: id)?()
            return
        }
        guard let id = ask["id"] as? String, let name = ask["senha"] as? String, let command = ask["comando"] as? String
        else { return }
        let tab = (ask["workspace"] as? String).flatMap { workspace in
            (ask["aba"] as? NSNumber).map { (workspace: workspace, pane: $0.uint32Value) }
        }
        Trace.log("ia", "senha: uso de “\(name)” pedido")
        let end = session?.askPasswordUse(name: name, command: command, tab: tab) { [weak self] decision in
            self?.open[id] = nil
            self?.answer(id, decision)
        }
        if let end { open[id] = end } else { answer(id, "negar") }
    }

    private func answer(_ id: String, _ decision: String) {
        Trace.log("ia", "senha: \(decision)")
        guard let line = try? JSONSerialization.data(withJSONObject: ["id": id, "decisao": decision]) else { return }
        try? input?.write(contentsOf: line + Data("\n".utf8))
    }
}
