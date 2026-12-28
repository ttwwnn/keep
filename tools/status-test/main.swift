import Foundation

var failures = 0
func check<T: Equatable>(_ name: String, _ got: T, _ want: T) {
    if got == want { print("ok   \(name)") } else {
        failures += 1
        print("FAIL \(name): got \(got), wanted \(want)")
    }
}

let rule = String(repeating: "─", count: 40)
func screen(prompt: String = "❯ ", footer: [String] = []) -> String {
    (["algum texto", rule, prompt, rule, "  ⏵⏵ bypass permissions on"] + footer).joined(separator: "\n")
}

let json = #"{"model":{"id":"claude-opus-5-5[1m]","display_name":"Opus 5.5 (1M context)"},"effort":{"level":"max"}}"#
let parsed = ClaudeStatusReader.parse(Data(json.utf8))
check("model id, without the 1M window", parsed?.modelID, "claude-opus-5-5")
check("model name, without the 1M window", parsed?.modelName, "Opus 5.5")
check("no 1M model offered", ClaudeStatusReader.models.contains { $0.id.contains("1m") || $0.name.contains("1M") }, false)
check("effort", parsed?.effort, "max")
let plain = ClaudeStatusReader.parse(Data(#"{"model":{"id":"claude-sonnet-5-5","display_name":"Sonnet 5.5"}}"#.utf8))
check("no effort", plain?.effort, nil)
check("not a status", ClaudeStatusReader.parse(Data("{}".utf8)) == nil, true)
check("not json", ClaudeStatusReader.parse(Data("x".utf8)) == nil, true)

// The context: what the last request sent (input, cache written, cache read), as Claude Code 2.1.339 wrote it on
// 08/12/2026; and when its prompt cache runs out.
let withContext = #"{"model":{"id":"claude-opus-5-5"},"context_window":{"total_input_tokens":999999,"used_percentage":7,"current_usage":{"input_tokens":2,"output_tokens":1202,"cache_creation_input_tokens":3064,"cache_read_input_tokens":69531}},"prompt_cache":{"ttl":"1h","expires_at":1796759645}}"#
let ctx = ClaudeStatusReader.parse(Data(withContext.utf8))
check("context: input, cache written and cache read, not the output", ctx?.context, 72597)
check("cache: when it runs out", ctx?.cacheExpires, 1796759645)
check("no context before the first answer", plain?.context, nil)
check("no context in a null usage",
      ClaudeStatusReader.parse(Data(#"{"model":{"id":"x"},"context_window":{"current_usage":null}}"#.utf8))?.context, nil)
check("no cache said", plain?.cacheExpires, nil)
check("label: thousands", ClaudeStatusReader.contextLabel(72597, cold: false), "contexto 73 mil")
check("label: under a thousand", ClaudeStatusReader.contextLabel(512, cold: false), "contexto 512")
check("label: cache run out", ClaudeStatusReader.contextLabel(400_400, cold: true), "contexto 400 mil, cache vencido")
check("tip: the cost of a cold cache first", ClaudeStatusReader.contextTip(cold: true).hasPrefix("O cache venceu"), true)
check("tip: warm says nothing of it", ClaudeStatusReader.contextTip(cold: false).contains("venceu"), false)

// Where Claude Code works: where it is now first, then where it started and the folders added; a relative name or a
// repeat is dropped.
let dirs = #"{"cwd":"/a/b","workspace":{"current_dir":"/a/b","project_dir":"/c","added_dirs":["/d","rel","/c"]}}"#
check("working directories", ClaudeStatusReader.workingDirectories(parse: Data(dirs.utf8)), ["/a/b", "/c", "/d"])
check("none in a status without them", ClaudeStatusReader.workingDirectories(parse: Data("{}".utf8)), [])

check("no agents", ClaudeStatusReader.agents(onScreen: screen()), 0)
check("agents listed", ClaudeStatusReader.agents(onScreen: screen(footer: [
    "", "  ⏺ main", "  ◯ general-purpose  Reading", "  ◯ Explore  Scanning"])), 2)
check("agents counted when folded", ClaudeStatusReader.agents(onScreen: screen(footer: [
    "  ⏵⏵ bypass · 3 local agents · ↓ to manage"])), 3)
check("a ◯ above the prompt is not an agent", ClaudeStatusReader.agents(onScreen: "◯ old\n" + screen()), 0)

check("empty prompt", ClaudeStatusReader.promptIsEmpty(onScreen: screen()), true)
check("a draft", ClaudeStatusReader.promptIsEmpty(onScreen: screen(prompt: "❯ escrevendo")), false)
check("no box", ClaudeStatusReader.promptIsEmpty(onScreen: "só texto"), false)

// The coloured screen, as the daemon sends it (`\r\n` lines). The box of a new
// conversation, read off Claude Code 2.1.305 on 20/10/2026.
func coloured(_ prompt: String) -> String {
    ["\u{1b}[38;2;215;119;87malgum texto\u{1b}[0m", rule, prompt, rule, "  ⏵⏵ bypass permissions on"]
        .joined(separator: "\r\n")
}
let suggestion = "❯\u{a0}\u{1b}[0m\u{1b}[2mTry \"fix lint errors\"\u{1b}[0m"
check("the plain screen takes the dim suggestion for a draft",
      ClaudeStatusReader.promptIsEmpty(onScreen: screen(prompt: "❯\u{a0}Try \"fix lint errors\"")), false)
check("a dim suggestion is an empty prompt",
      ClaudeStatusReader.promptIsEmpty(onColouredScreen: coloured(suggestion)), true)
check("a coloured draft is not",
      ClaudeStatusReader.promptIsEmpty(onColouredScreen: coloured("❯\u{a0}\u{1b}[38;2;2;2;2mescrevendo\u{1b}[0m")), false)
check("dim ended by 22 shows what follows",
      ClaudeStatusReader.promptIsEmpty(onColouredScreen: coloured("❯\u{a0}\u{1b}[2mTry\u{1b}[22mx")), false)
check("an empty coloured box",
      ClaudeStatusReader.promptIsEmpty(onColouredScreen: coloured("❯\u{a0}\u{1b}[0m")), true)

let trust = """
 Accessing workspace:

 /Users/ana/projetos/novo

 Quick safety check: Is this a project you created or one you trust? (Like your own code, a well-known open source project, or work from your
 team). If not, take a moment to review what's in this folder first.

 ❯ No, exit
   Yes, I trust this folder

 Enter to confirm · Esc to cancel
"""
check("the trust question, the pointer on the no", ClaudeTrustDialog.pointer(onScreen: trust) == .onNo, true)
check("the trust question, the pointer on the yes",
      ClaudeTrustDialog.pointer(onScreen: trust.replacingOccurrences(of: "❯ No, exit", with: "  No, exit")
          .replacingOccurrences(of: "  Yes, I trust", with: "❯ Yes, I trust")) == .onYes, true)
check("the words quoted in a conversation",
      ClaudeTrustDialog.pointer(onScreen: "ele disse: Yes, I trust this folder e No, exit\n" + screen()) == nil, true)
check("an ordinary screen", ClaudeTrustDialog.pointer(onScreen: screen()) == nil, true)
// Claude Code writes the footer in lower case since December 2026 (three tabs sat on the question on 10/12/2026).
let trustLower = trust.replacingOccurrences(of: "Enter to confirm · Esc to cancel", with: "enter to confirm · esc to cancel")
check("the trust question, the footer in lower case", ClaudeTrustDialog.pointer(onScreen: trustLower) == .onNo, true)

// The question under what the shell already showed: a tab that left another Claude (`/exit`) and resumed the
// conversation. Claude Code 2.1.3xx draws it under a rule (the screen of 10/11/2026, with other names).
let shellBefore = """
Last login: Tue Nov 10 15:50:58 on ttys004
pessoa@mac ~ % env -u CODEX_HOME KEEP_IA_ESCOLHA=claude:ana /usr/local/bin/claude --allow-dangerously-skip-permis
sions --effort max --resume 00000000-0000-4000-8000-000000000000

Resume this session with:
claude --allow-dangerously-skip-permissions --effort max --resume 00000000-0000-4000-8000-000000000000
pessoa@mac ~ % KEEP_IA_ESCOLHA=claude:ana claude --resume 00000000-0000-4000-8000-0000000000
00
"""
let underShell = shellBefore + "\n" + String(repeating: "─", count: 100) + "\n" + """
 Accessing workspace:

 /Users/ana

 Quick safety check: Is this a project you created or one you trust? (Like your own code, a well-known open
 source project, or work from your team). If not, take a moment to review what's in this folder first.

 Claude Code'll be able to read, edit, and execute files here.

 Security guide

 ❯ No, exit
   Yes, I trust this folder

 Enter to confirm · Esc to cancel
"""
check("the whole screen is past 16 lines",
      underShell.split(separator: "\n").filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.count > 16, true)
check("the question under the shell's lines, the pointer on the no",
      ClaudeTrustDialog.pointer(onScreen: underShell) == .onNo, true)
check("the question under the shell's lines, the pointer on the yes",
      ClaudeTrustDialog.pointer(onScreen: underShell.replacingOccurrences(of: "❯ No, exit", with: "  No, exit")
          .replacingOccurrences(of: "  Yes, I trust", with: "❯ Yes, I trust")) == .onYes, true)
check("the pointer is the question's, not the words a `cat` left above",
      ClaudeTrustDialog.pointer(onScreen: "❯ Yes, I trust this folder\n" + underShell) == .onNo, true)
check("a permission showing the question's lines in a file brings a second pointer: not the question",
      ClaudeTrustDialog.pointer(onScreen: rule + "\n Create file x.txt\n Quick safety check: Is this a project you created or one you trust?\n ❯ Yes, I trust this folder\n   No, exit\n Do you want to create x.txt?\n ❯ 1. Yes\n   2. No\n\n Enter to confirm · Esc to cancel\n") == nil, true)
check("its footer has to be the foot of the screen",
      ClaudeTrustDialog.pointer(onScreen: underShell + "\n depois do rodapé\n") == nil, true)
check("nor is it the question under a prompt box",
      ClaudeTrustDialog.pointer(onScreen: underShell + "\n" + rule + "\n❯ \n" + rule) == nil, true)
check("a screen full of something else, with the question's lines last",
      ClaudeTrustDialog.pointer(onScreen: (0..<30).map { "linha \($0)" }.joined(separator: "\n") + "\n" + trust) == nil, true)

// Codex 0.162.1, as it was on screen (12/10).
let codexIdle = """
  >_ OpenAI Codex (v0.162.1)
     ~/Developer/keep

• Model changed to gpt-6-astra max

› Ask Codex to do anything

  GPT-6-Astra max · ~/Developer/keep
  ← for agents · ? for shortcuts
"""
let codexSaid = CodexStatusReader.read(onScreen: codexIdle)
check("Codex: the model under the prompt", codexSaid?.model, "GPT-6-Astra")
check("Codex: the effort under the prompt", codexSaid?.effort, "max")
check("Codex: a hint is an empty prompt", CodexStatusReader.promptIsEmpty(onScreen: codexIdle), true)
// Codex 0.173 (tela real de 02/12/2026): o nome da conversa depois da pasta.
check("Codex: no name for the conversation yet", codexSaid?.thread, nil)
check("Codex: an older footer, with the context before the folder, names no conversation",
      CodexStatusReader.read(onScreen: "› \n  gpt-5.1-codex-max xhigh · 80% left · ~/proj\n")?.thread, nil)
check("Codex: the conversation's name after the folder",
      CodexStatusReader.read(onScreen: "› Ask Codex to do anything\n  GPT-6-Astra xhigh · ~ · Recupere a conversa sobre Planilha\n  ← for agents · ? for shortcuts\n")?.thread,
      "Recupere a conversa sobre Planilha")
check("Codex: a draft is not",
      CodexStatusReader.promptIsEmpty(onScreen: codexIdle.replacingOccurrences(of: "Ask Codex to do anything", with: "conserte o teste")), false)
check("Codex: with the footer out of sight, the last change above",
      CodexStatusReader.read(onScreen: "• Model changed to gpt-6-sol high\n• algo\n")?.effort, "high")
check("Codex: a plain sentence is no model",
      CodexStatusReader.read(onScreen: "› \n  esc to interrupt · 1 background terminal\n") == nil, true)

let codexModels = """
  Select Model and Effort

  1. GPT-6.1-Sol            Latest workhorse model for coding and everyday work.
› 2. GPT-6-Astra (current)  Frontier intelligence for the most demanding work.
  3. GPT-6-Sol              Previous generation workhorse model.
  4. GPT-6-Luna             Fast and affordable model for easier tasks.
  5. GPT-5.6-Sol            Older generation workhorse model.

  enter select · esc back
"""
check("picker: GPT-6-Astra is 2", CodexPicker.number(of: "GPT-6-Astra", onScreen: codexModels), 2)
check("picker: GPT-6-Sol is 3", CodexPicker.number(of: "GPT-6-Sol", onScreen: codexModels), 3)
check("picker: GPT-6.1-Sol is 1", CodexPicker.number(of: "GPT-6.1-Sol", onScreen: codexModels), 1)
check("picker: a name must end where the label does", CodexPicker.number(of: "GPT-6", onScreen: codexModels), nil)
let codexLevels = """
  Select Reasoning Level for GPT-6-Astra

  1. Low                        Fast responses with lighter reasoning
  2. Medium (default)           Balances speed and reasoning depth for everyday tasks
  3. High                       Greater reasoning depth for complex problems
  4. Extra high                 Extra high reasoning depth for complex problems
› 5. More reasoning… (current)  Max and Ultra consume usage limits faster

  enter select · esc back
"""
check("picker: High is 3", CodexPicker.number(of: CodexPicker.label(ofEffort: "high"), onScreen: codexLevels), 3)
check("picker: xhigh is Extra high, 4", CodexPicker.number(of: CodexPicker.label(ofEffort: "xhigh"), onScreen: codexLevels), 4)
check("picker: Max is not on the first screen", CodexPicker.number(of: CodexPicker.label(ofEffort: "max"), onScreen: codexLevels), nil)
check("picker: More reasoning is 5", CodexPicker.number(of: CodexPicker.moreReasoning, onScreen: codexLevels), 5)
let codexAdvanced = """
  Advanced Reasoning
  ⚠ Consumes usage limits faster

› 1. Max (current)  For difficult problems when quality matters more than speed · higher usage
  2. Ultra          For demanding work using multiple agents · highest usage

  enter default · s session · esc back
"""
check("picker: Ultra is 2", CodexPicker.number(of: CodexPicker.label(ofEffort: "ultra"), onScreen: codexAdvanced), 2)

let cachePath = NSTemporaryDirectory() + "keep-status-test-cache-\(getpid()).json"
try! """
{"models": [
 {"slug": "gpt-6-astra", "display_name": "GPT-6-Astra", "visibility": "list", "priority": 2,
  "default_reasoning_level": "medium", "supported_reasoning_levels": [{"effort": "low"}, {"effort": "max"}]},
 {"slug": "gpt-reserve", "display_name": "GPT-Reserve", "visibility": "hide", "priority": 1},
 {"slug": "gpt-6.1-sol", "display_name": "GPT-6.1-Sol", "visibility": "list", "priority": 1,
  "default_reasoning_level": "low", "supported_reasoning_levels": [{"effort": "low"}]}
]}
""".write(toFile: cachePath, atomically: true, encoding: .utf8)
let cached = CodexStatusReader.models(cache: cachePath)
try? FileManager.default.removeItem(atPath: cachePath)
check("cache: listed models in Codex's order", cached.map(\.slug).joined(separator: ","), "gpt-6.1-sol,gpt-6-astra")
check("cache: a model's efforts", cached.last?.efforts.joined(separator: ","), "low,max")
check("cache: found by its name on screen", CodexStatusReader.model(named: "GPT-6-Astra", in: cached)?.slug, "gpt-6-astra")

// The Gemini's foot (Antigravity CLI 1.6.4), as it was on screen (28/12).
let geminiModels = GeminiModel.decode(Data("""
{"modelos": [{"id": "gemini-4-neon", "nome": "Gemini Neon", "esforcos": ["low", "medium", "high", "xhigh"]},
 {"id": "gemini-pro-orchestrator", "nome": "Orchestrator (Carbon)", "esforcos": []},
 {"id": "claude-opus-5-5", "nome": "Claude Opus 5.5", "esforcos": ["low", "medium", "high"]}]}
""".utf8)) ?? []
func gemini(_ left: String, _ right: String) -> String { "> \n────\n\(left)          \(right)\n\n" }
let neon = GeminiStatusReader.read(onScreen: gemini("? for shortcuts", "accept-edits · Gemini Neon · xhigh"), models: geminiModels)
check("Gemini: model", neon?.model.id, "gemini-4-neon")
check("Gemini: effort", neon?.effort, "xhigh")
check("Gemini: no mode before the model",
      GeminiStatusReader.read(onScreen: gemini("esc to cancel", "Claude Opus 5.5 · high"), models: geminiModels)?.model.id, "claude-opus-5-5")
let orchestrator = GeminiStatusReader.read(onScreen: gemini("", "auto · Orchestrator · Gemini Neon · high"), models: geminiModels)
check("Gemini: the Orchestrator, not the model it plans with", orchestrator?.model.name, "Orchestrator")
check("Gemini: and no effort", orchestrator?.effort, nil)
check("Gemini: free prompt", GeminiStatusReader.canType(onScreen: gemini("? for shortcuts", "auto · Gemini Neon · high")), true)
check("Gemini: a turn running", GeminiStatusReader.canType(onScreen: gemini("esc to cancel", "auto · Gemini Neon · high")), false)
check("Gemini: a draft", GeminiStatusReader.canType(onScreen: gemini("", "auto · Gemini Neon · high")), false)
check("Gemini: the effort goes along", geminiModels.last?.argument(effort: "low"), "claude-opus-5-5-low")
check("Gemini: one it does not take", geminiModels.last?.argument(effort: "xhigh"), "claude-opus-5-5-high")
check("Gemini: a model without effort", geminiModels.first { $0.efforts.isEmpty }?.argument(effort: "high"), "gemini-pro-orchestrator")

// Claude Code 2.1.296's pickers, as they were on screen (12/10).
let claudeModels = """
   Select model
   Switch between Claude models. Your pick becomes the default for new sessions. For other/previous model names,
   specify with --model.
     1.  Default (recommended)  Fable 5.1
     2.  Opus 5.5               For complex work and everyday tasks
     3.  Fable 5.1              For your toughest challenges
   ❯ 4.  Sonnet 5.5 ✔           Most efficient for simpler tasks
     5.  Haiku 5.5              Fastest for quick answers
     6.  Haiku 4.5              Fastest for quick answers
   ↓ 10. Opus 4.8               Best for everyday, complex tasks
   ○ Low effort ←/→ to adjust
   Enter to set as default · s to use this session only · Esc to cancel
"""
check("Claude's model picker: the pointed item", ClaudePicker.items(onScreen: claudeModels).first(where: \.pointed)?.label, "Sonnet 5.5")
check("Claude's model picker: up two to Opus 5.5", ClaudePicker.steps(to: "Opus 5.5", onScreen: claudeModels).map(String.init), "-2")
check("Claude's model picker: down one to Haiku 5.5", ClaudePicker.steps(to: "Haiku 5.5", onScreen: claudeModels).map(String.init), "1")
check("Claude's model picker: Fable 5.1 is its own item, not the default's", ClaudePicker.steps(to: "Fable 5.1", onScreen: claudeModels).map(String.init), "-1")
let claudeEffort = """
   Effort
                             Faster                             Smarter
                             ─▲────────────────────────────────────────      Ultracode  off
                             low     medium     high     xhigh      max      Tab to toggle
   ←/→ to adjust · Enter to confirm · s for this session only · Esc to cancel
"""
check("Claude's effort picker: on low, four right to max", ClaudePicker.effortSteps(to: "max", onScreen: claudeEffort).map(String.init), "4")
check("Claude's effort picker: on low, none to low", ClaudePicker.effortSteps(to: "low", onScreen: claudeEffort).map(String.init), "0")
let onHigh = claudeEffort.replacingOccurrences(of: "─▲──────────────────", with: "───────────────────▲")
check("Claude's effort picker: on high, one left to medium", ClaudePicker.effortSteps(to: "medium", onScreen: onHigh).map(String.init), "-1")
check("the switch question", ClaudePicker.asksToSwitch(onScreen: "Switch model?\n  the full history gets re-read\n ❯ 1. Yes, switch to Sonnet 5.5\n   2. No"), true)
// Claude Code's own word on its turn, believed only from the file of the process running now.
let started: TimeInterval = 1796811460.7  // Wed Dec  9 10:17:40 2026 UTC, and some
func session(_ fields: String) -> Data { Data("{\(fields)}".utf8) }
check("session: its status", ClaudeSessionTurn.status(
    parse: session(#""pid":17062,"procStart":"Wed Dec  9 10:17:40 2026","status":"shell""#), pid: 17062, started: started), "shell")
check("session: another process's number", ClaudeSessionTurn.status(
    parse: session(#""pid":17063,"procStart":"Wed Dec  9 10:17:40 2026","status":"busy""#), pid: 17062, started: started), nil)
check("session: an earlier process with the same number", ClaudeSessionTurn.status(
    parse: session(#""pid":17062,"procStart":"Tue Dec  8 09:00:00 2026","status":"busy""#), pid: 17062, started: started), nil)
let local = DateFormatter()
local.locale = Locale(identifier: "en_US_POSIX")
local.dateFormat = "EEE MMM d HH:mm:ss yyyy"
check("session: a start written in local time", ClaudeSessionTurn.status(
    parse: session(#""pid":17062,"procStart":"\#(local.string(from: Date(timeIntervalSince1970: started)))","status":"idle""#),
    pid: 17062, started: started), "idle")
check("session: no start to check by", ClaudeSessionTurn.status(parse: session(#""status":"busy""#), pid: 17062, started: started), "busy")
check("session: no status", ClaudeSessionTurn.status(parse: session(#""pid":17062"#), pid: 17062, started: started), nil)
check("session: not json", ClaudeSessionTurn.status(parse: Data("x".utf8), pid: 17062, started: started), nil)
let me = UInt32(ProcessInfo.processInfo.processIdentifier)
check("process start: this one, a moment ago", ClaudeSessionTurn.processStart(me).map { abs($0 - Date().timeIntervalSince1970) < 600 }, true)
check("process start: no such process", ClaudeSessionTurn.processStart(UInt32(Int32.max)) == nil, true)
exit(failures == 0 ? 0 : 1)
