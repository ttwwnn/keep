import AppKit
import UserNotifications

/// The system's notifications for what happens in a tab out of sight: a Claude or Codex turn that ended, one that
/// waits on the person, a long command that finished (`TabEvent`). Said with the tab's name and what happened, never
/// with what the tab says; and only when the Keep is not in front showing that very tab. Clicking one opens the tab.
///
/// One notification per tab at a time: a newer one about the same tab takes the older one's place in the
/// Notification Center rather than piling up beside it, and the same news about the same tab within moments is
/// dropped (`TabEvent.Gate`).
@MainActor
final class Notifier: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Notifier()

    /// Whether the person wants them: on until switched off — the app menu, the menu of a tab's AI, the palette.
    var isOn: Bool {
        get { !UserDefaults.standard.bool(forKey: Self.offKey) }
        set {
            UserDefaults.standard.set(!newValue, forKey: Self.offKey)
            if newValue { askPermission() }
        }
    }

    /// Whether the person is looking at this tab now: the Keep in front, showing it.
    var isLookingAt: ((TabID) -> Bool)?
    /// Open the tab a notification was about.
    var open: ((TabID) -> Void)?

    private static let offKey = "notificationsOff"
    private var gate = TabEvent.Gate()
    /// Without a bundle there is no notification centre to ask (a tool compiled from these files).
    private var center: UNUserNotificationCenter? {
        Bundle.main.bundleIdentifier == nil ? nil : UNUserNotificationCenter.current()
    }

    /// At launch: the centre hands clicks here, and the system is asked once whether the Keep may notify.
    func start() {
        center?.delegate = self
        if isOn { askPermission() }
    }

    private func askPermission() {
        center?.requestAuthorization(options: [.alert, .sound]) { granted, error in
            if !granted { Trace.log("notify", "sem permissão do sistema\(error.map { ": \($0)" } ?? "")") }
        }
    }

    /// Say it, if it is news to somebody not looking at the tab.
    func post(_ event: TabEvent, name: String) {
        guard isOn, let center, isLookingAt?(event.tab) != true, gate.admits(event, at: Date()) else { return }
        let content = UNMutableNotificationContent()
        content.title = name
        content.body = Self.body(of: event.kind)
        content.sound = .default
        content.userInfo = ["workspace": event.tab.workspace, "tab": Int(event.tab.root)]
        content.threadIdentifier = event.tab.workspace
        let request = UNNotificationRequest(
            identifier: "keep.tab.\(event.tab.workspace).\(event.tab.root)", content: content, trigger: nil)
        center.add(request) { error in
            if let error { Trace.log("notify", "não saiu: \(error.localizedDescription)") }
        }
    }

    static func body(of kind: TabEvent.Kind) -> String {
        switch kind {
        case .turnEnded: return "Terminou o turno."
        case .waitingForYou: return "Espera você."
        case .commandEnded: return "O comando terminou."
        case .finished: return "Concluído."
        }
    }

    // MARK: - UNUserNotificationCenterDelegate

    /// In front, a notification about another tab still shows: the person may be looking at a different one.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .sound])
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let info = response.notification.request.content.userInfo
        let workspace = info["workspace"] as? String
        let root = (info["tab"] as? NSNumber)?.uint32Value
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                if let workspace, let root { Notifier.shared.open?(TabID(workspace: workspace, root: root)) }
            }
            completionHandler()
        }
    }
}
