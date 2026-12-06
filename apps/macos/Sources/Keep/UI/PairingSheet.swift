import AppKit
import CoreImage

extension MainWindowController {
    func askPairing() {
        guard let window, window.attachedSheet == nil, !LooseSheet.busy(on: window) else { return }
        let alert = NSAlert()
        alert.messageText = "Parear o celular"
        alert.informativeText = "No Keep do celular, escaneie o QR ou cole o código. Confira a impressão digital antes de parear."
        let form = PairingForm(alert: alert)
        alert.accessoryView = form
        let close = alert.addButton(withTitle: "Fechar")
        close.keyEquivalent = "\u{1b}"
        let renew = alert.addButton(withTitle: "Gerar outro")
        renew.target = form
        renew.action = #selector(PairingForm.generate)
        form.renew = renew
        LooseSheet.begin(alert, on: window, first: close) { [weak self] _ in
            form.close()
            self?.focusActiveTerminal()
        }
        form.generate()
    }
}

@MainActor
private final class PairingForm: NSView {
    private struct Reply: Decodable {
        let codigo: String?
        let impressao: String?
        let vence: TimeInterval?
        let erro: String?
    }

    private weak var alert: NSAlert?
    weak var renew: NSButton?
    private let note = NSTextField(wrappingLabelWithString: "")
    private let qr = NSImageView()
    private let code = NSTextView()
    private let scroll = NSScrollView()
    private var input: FileHandle?
    private var buffer = Data()
    private var answered = false
    private var renewing = false
    private var closed = false

    init(alert: NSAlert) {
        self.alert = alert
        super.init(frame: NSRect(x: 0, y: 0, width: 360, height: 357))
        note.frame = NSRect(x: 0, y: 294, width: 360, height: 63)
        note.setAccessibilityIdentifier("pairing-status")
        addSubview(note)
        qr.frame = NSRect(x: 68, y: 70, width: 224, height: 224)
        qr.imageScaling = .scaleNone
        qr.setAccessibilityLabel("Código QR de pareamento")
        qr.setAccessibilityIdentifier("pairing-qr-image")
        addSubview(qr)
        code.isEditable = false
        code.isRichText = false
        code.font = .monospacedSystemFont(ofSize: 10, weight: .regular)
        code.setAccessibilityLabel("Código de pareamento")
        code.textContainer?.widthTracksTextView = true
        code.autoresizingMask = [.width]
        scroll.frame = NSRect(x: 0, y: 0, width: 360, height: 64)
        code.frame = scroll.contentView.bounds
        scroll.documentView = code
        scroll.hasVerticalScroller = true
        addSubview(scroll)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not supported") }

    @objc func generate() {
        clear()
        note.stringValue = "Gerando um código de uso único…"
        renew?.isEnabled = false
        if let input {
            // Wait for the old key to be retired before minting its replacement.
            renewing = true
            try? input.close()
            return
        }

        answered = false
        let process = Process()
        process.executableURL = URL(fileURLWithPath: KeepCLI.bundledPath)
        process.arguments = ["host", "parear", "--pela-janela"]
        process.environment = KeepCLI.environment(ProcessInfo.processInfo.environment)
        let control = Pipe()
        let output = Pipe()
        process.standardInput = control
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            note.stringValue = "Não consegui iniciar o pareamento."
            renew?.isEnabled = true
            return
        }
        // Only this sheet reads the code. EOF on stdin cancels the helper even if the app exits.
        input = control.fileHandleForWriting
        output.fileHandleForReading.readabilityHandler = { [weak self] file in
            let data = file.availableData
            if data.isEmpty { file.readabilityHandler = nil }
            DispatchQueue.main.async { self?.receive(data) }
        }
    }

    private func receive(_ data: Data) {
        guard !closed else { return }
        if data.isEmpty {
            try? input?.close()
            input = nil
            if renewing {
                renewing = false
                generate()
            } else if qr.image != nil, let alert {
                // The core already retired the key, whether accepted or expired.
                LooseSheet.end(alert, .abort)
            } else {
                if !answered { note.stringValue = "Não consegui gerar o código de pareamento." }
                renew?.isEnabled = true
            }
            return
        }
        guard !answered, !renewing else { return }
        buffer.append(data)
        guard let end = buffer.firstIndex(of: 10) else { return }
        let reply = try? JSONDecoder().decode(Reply.self, from: buffer[..<end])
        buffer.removeAll()
        answered = true
        guard let reply, let text = reply.codigo, let fingerprint = reply.impressao,
              let expiry = reply.vence, expiry > Date().timeIntervalSince1970,
              let image = makeQR(text) else {
            note.stringValue = reply?.erro ?? "Não consegui mostrar o código de pareamento."
            try? input?.close()
            return
        }
        code.string = text
        qr.image = image
        qr.isHidden = false
        scroll.isHidden = false
        let until = Date(timeIntervalSince1970: expiry).formatted(date: .omitted, time: .standard)
        note.stringValue = "Uso único. Válido até \(until).\nEste computador: \(fingerprint)"
        renew?.isEnabled = true
    }

    private func makeQR(_ text: String) -> NSImage? {
        guard let modules = CIFilter(name: "CIQRCodeGenerator", parameters: [
            "inputMessage": Data(text.utf8), "inputCorrectionLevel": "L"
        ])?.outputImage else { return nil }
        let bordered = modules.composited(over: CIImage(color: .white).cropped(to: modules.extent.insetBy(dx: -4, dy: -4)))
        let scale = floor(qr.bounds.width / bordered.extent.width)
        guard scale >= 1 else { return nil }
        let pixels = bordered.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
        guard let image = CIContext().createCGImage(pixels, from: pixels.extent) else { return nil }
        return NSImage(cgImage: image, size: pixels.extent.size)
    }

    private func clear() {
        code.string = ""
        qr.image = nil
        qr.isHidden = true
        scroll.isHidden = true
        buffer.removeAll()
    }

    func close() {
        closed = true
        try? input?.close()
        input = nil
        clear()
    }
}
