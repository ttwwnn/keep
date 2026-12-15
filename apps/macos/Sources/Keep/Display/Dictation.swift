import AppKit
import AVFoundation
import Speech

/// Voice dictation (pedido de 14/12/2026): what the person says, in Brazilian Portuguese, typed into the tab with the
/// keyboard while it is said. The text only, never the sound, and never Return: the person reads it and sends it.
///
/// Recognized on this Mac (`requiresOnDeviceRecognition`), so the sound does not leave it; when the Mac has no
/// Portuguese model, the person is asked, each time, before Apple's servers hear anything. The sound goes from the
/// microphone to the recognizer and nowhere else: nothing is written to disk.
///
/// On and off by the microphone key at the right end of Claude Code's prompt box, and in any tab by the palette's
/// `dictation` or ⇧⌘Space. Also off when a key is typed in the tab, when the tab loses the keyboard, and after a
/// minute of silence (`DictationText`).
@MainActor
final class Dictation {
    static let shared = Dictation()
    /// Posted when it goes on or off: the microphone keys turn red while it listens.
    static let didChange = Notification.Name("KeepDictationDidChange")

    /// The tab it types into, while it listens.
    private(set) weak var target: TerminalSurfaceView?
    var isOn: Bool { target != nil }

    private let engine = AVAudioEngine()
    private let sink = Sink()
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var onDevice = true
    private var text = DictationText(at: 0)
    private var clock: Timer?
    /// Tasks that failed the moment they began, in a row: one that ends in an error after a while is a silence
    /// the recognizer gave up on, and another simply follows it.
    private var failures = 0
    private var taskBegan: TimeInterval = 0

    private var now: TimeInterval { ProcessInfo.processInfo.systemUptime }

    func toggle(in surface: TerminalSurfaceView) {
        if isOn { stop() } else { start(in: surface) }
    }

    func stop() {
        // On while the clock runs: the tab may be gone, and the microphone must close all the same.
        guard clock != nil else { return }
        clock?.invalidate()
        clock = nil
        sink.request = nil
        request = nil
        task?.cancel()
        task = nil
        engine.stop()
        engine.inputNode.removeTap(onBus: 0)
        target = nil
        Trace.log("dictation", "off")
        NotificationCenter.default.post(name: Self.didChange, object: nil)
    }

    /// The permissions first, each asked for by the macOS the first time; then the model on this Mac, or the
    /// person's word for the servers.
    private func start(in surface: TerminalSurfaceView) {
        guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: "pt-BR")) else {
            return tell(surface, "O macOS deste Mac não reconhece fala em português do Brasil.")
        }
        // Asked, the answer comes later: dictation starts with the next press, the tab in front again.
        switch SFSpeechRecognizer.authorizationStatus() {
        case .authorized: break
        case .notDetermined:
            return SFSpeechRecognizer.requestAuthorization { _ in
                DispatchQueue.main.async { MainActor.assumeIsolated { self.asked(surface) } }
            }
        default:
            return refused(surface, "Reconhecimento de Fala", pane: "Privacy_SpeechRecognition")
        }
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: break
        case .notDetermined:
            return AVCaptureDevice.requestAccess(for: .audio) { _ in
                DispatchQueue.main.async { MainActor.assumeIsolated { self.asked(surface) } }
            }
        default:
            return refused(surface, "Microfone", pane: "Privacy_Microphone")
        }
        guard recognizer.isAvailable else {
            return tell(surface, "O reconhecimento de fala não está disponível agora. Tente de novo em instantes.")
        }
        guard recognizer.supportsOnDeviceRecognition else { return askServers(surface, recognizer) }
        begin(in: surface, recognizer, onDevice: true)
    }

    /// A permission was answered: the next one is asked, or the person is told to press again.
    private func asked(_ surface: TerminalSurfaceView) {
        let speech = SFSpeechRecognizer.authorizationStatus(), microphone = AVCaptureDevice.authorizationStatus(for: .audio)
        if speech == .authorized, microphone == .notDetermined { return start(in: surface) }
        if speech == .authorized, microphone == .authorized {
            return tell(surface, "Permissões concedidas. Aperte o microfone (ou ⇧⌘Espaço) de novo para ditar.")
        }
        start(in: surface)
    }

    private func begin(in surface: TerminalSurfaceView, _ recognizer: SFSpeechRecognizer, onDevice: Bool) {
        // A question answered late, with dictation already on: once is enough.
        guard !isOn else { return }
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            return tell(surface, "Nenhum microfone encontrado.")
        }
        let sink = self.sink
        input.removeTap(onBus: 0)
        // On the audio thread: to the recognizer, and nowhere else.
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in sink.append(buffer) }
        engine.prepare()
        do {
            try engine.start()
        } catch {
            input.removeTap(onBus: 0)
            return tell(surface, "O microfone não abriu: \(error.localizedDescription)")
        }
        self.recognizer = recognizer
        self.onDevice = onDevice
        target = surface
        text = DictationText(at: now)
        failures = 0
        newTask()
        clock = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
        Trace.log("dictation", "on in \(surface.workspace)/\(surface.tab) \(onDevice ? "on this Mac" : "by Apple's servers")")
        NotificationCenter.default.post(name: Self.didChange, object: nil)
    }

    /// A recognition task, for as long as it lasts; another follows it while dictation is on.
    private func newTask() {
        guard let recognizer else { return }
        task?.cancel()
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.requiresOnDeviceRecognition = onDevice
        request.taskHint = .dictation
        request.addsPunctuation = true
        self.request = request
        sink.request = request
        text.newTask()
        taskBegan = now
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async {
                MainActor.assumeIsolated { self?.heard(result, error, by: request) }
            }
        }
    }

    private func heard(_ result: SFSpeechRecognitionResult?, _ error: Error?, by request: SFSpeechAudioBufferRecognitionRequest) {
        // A task cancelled on the way out says so last: not this one's.
        guard let target, request === self.request else { return }
        guard Self.hasKeyboard(target) else { return stop() }
        if let result {
            failures = 0
            // The end of an utterance, or of the task: that much stays as typed.
            let final = result.isFinal || result.speechRecognitionMetadata != nil
            target.typeDictation(text.hear(result.bestTranscription.formattedString, final: final, at: now))
        }
        guard result?.isFinal == true || error != nil else { return }
        if let error, result == nil {
            failures = now - taskBegan < 2 ? failures + 1 : 0
            Trace.log("dictation", "task ended: \(error.localizedDescription)")
            if failures >= 3 {
                stop()
                return tell(target, "O reconhecimento de fala parou: \(error.localizedDescription)")
            }
        }
        // The server's minute, a silence the recognizer gave up on, an utterance it closed: listening goes on.
        newTask()
    }

    private func tick() {
        guard let target, Self.hasKeyboard(target), !text.silent(at: now) else { return stop() }
    }

    private static func hasKeyboard(_ surface: TerminalSurfaceView) -> Bool {
        guard let window = surface.window else { return false }
        return window.isKeyWindow && window.firstResponder === surface
    }

    // MARK: - what the person is told

    private func tell(_ surface: TerminalSurfaceView, _ message: String) {
        guard let window = surface.window else { return }
        let alert = NSAlert()
        alert.messageText = "Ditado"
        alert.informativeText = message
        alert.addButton(withTitle: "OK")
        LooseSheet.begin(alert, on: window) { [weak surface] _ in
            if let surface { window.makeFirstResponder(surface) }
        }
    }

    private func refused(_ surface: TerminalSurfaceView, _ what: String, pane: String) {
        guard let window = surface.window else { return }
        let alert = NSAlert()
        alert.messageText = "O Keep não tem permissão de \(what)"
        alert.informativeText = "Para ditar, libere o Keep em Ajustes do Sistema › Privacidade e Segurança › \(what) "
            + "e aperte o microfone de novo."
        alert.addButton(withTitle: "Abrir os Ajustes")
        alert.addButton(withTitle: "Agora não")
        LooseSheet.begin(alert, on: window) { [weak surface] response in
            if let surface { window.makeFirstResponder(surface) }
            guard response == .alertFirstButtonReturn,
                  let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)") else { return }
            NSWorkspace.shared.open(url)
        }
    }

    /// No Portuguese model on this Mac: never Apple's servers without the person saying so, this once.
    private func askServers(_ surface: TerminalSurfaceView, _ recognizer: SFSpeechRecognizer) {
        guard let window = surface.window else { return }
        let alert = NSAlert()
        alert.messageText = "O português do Brasil não está instalado para ditado neste Mac"
        alert.informativeText = "Para ditar sem o áudio sair do Mac, instale o idioma em Ajustes do Sistema › Teclado "
            + "› Ditado. Ou use desta vez o reconhecimento da Apple pela internet: o áudio vai aos servidores da Apple."
        alert.addButton(withTitle: "Cancelar")
        alert.addButton(withTitle: "Usar pela internet desta vez")
        LooseSheet.begin(alert, on: window) { [weak self, weak surface] response in
            guard let self, let surface else { return }
            window.makeFirstResponder(surface)
            if response == .alertSecondButtonReturn { self.begin(in: surface, recognizer, onDevice: false) }
        }
    }
}

/// The request the microphone's sound goes to, read on the audio thread.
private final class Sink: @unchecked Sendable {
    private let lock = NSLock()
    private var current: SFSpeechAudioBufferRecognitionRequest?

    var request: SFSpeechAudioBufferRecognitionRequest? {
        get { lock.withLock { current } }
        set { lock.withLock { current = newValue } }
    }

    func append(_ buffer: AVAudioPCMBuffer) {
        request?.append(buffer)
    }
}
