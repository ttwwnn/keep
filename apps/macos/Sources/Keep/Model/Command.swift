/// A list a command opened, rather than one the palette starts on (`PickerModel.Catalog`).
enum PaletteCatalog: Hashable {
    case root
    case themes
    case fonts
    /// The cursor's effects (`CursorEffect`), and none.
    case cursorEffects
}

/// Everything the palette can run.
///
/// A closed list rather than a scrape of the menu bar. The menu is built for
/// the mouse — it nests, it repeats itself, and half of it is AppKit's — and
/// a palette that mirrored it would inherit that shape. This is the set of
/// things worth typing three letters to reach.
///
/// The key each answers to is `Shortcuts`' (the person may change it, from the palette or `atalhos.json`); a case's
/// name is its name in that file, the same on Windows (`Command.id`).
enum Command: Hashable, CaseIterable {
    // Where things are.
    case toggleSidebar
    case toggleVerticalTabs
    case splitRight
    case splitDown
    case toggleFloat
    case minimizeFloat
    case copyMode
    case closePane
    case newWindow
    /// Where the keyboard was before, and after: the window's focus history (`FocusHistory`).
    case focusBack
    case focusForward

    // What is running.
    case newTab
    case newWorkspace
    case closeTab
    case reopenClosedTab
    /// Pick files (or folders) and type their paths where the cursor is, escaped for the shell.
    case insertPath
    /// Voice dictation: what the person says, typed where the cursor is (`Dictation`).
    case dictation
    case removeWorkspace
    case killWorkspace
    case toggleNotifications

    // How it looks.
    case chooseTheme
    case chooseFont
    case cursorEffect
    case fontBigger
    case fontSmaller
    case fontReset
    case clearTheme

    /// The group it is listed under. Also what it is matched on, so `look`
    /// finds the theme commands without their titles having to say it.
    var group: String {
        switch self {
        case .toggleSidebar, .toggleVerticalTabs, .splitRight, .splitDown, .toggleFloat, .minimizeFloat, .copyMode,
             .closePane, .newWindow, .focusBack, .focusForward, .toggleNotifications:
            return "window"
        case .newTab, .newWorkspace, .closeTab, .reopenClosedTab, .insertPath, .dictation, .removeWorkspace,
             .killWorkspace:
            return "workspace"
        case .chooseTheme, .chooseFont, .cursorEffect, .fontBigger, .fontSmaller, .fontReset,
             .clearTheme:
            return "appearance"
        }
    }

    var title: String {
        switch self {
        case .toggleSidebar: return "Toggle the sidebar"
        case .toggleVerticalTabs: return "Toggle vertical tabs"
        case .splitRight: return "Split right"
        case .splitDown: return "Split down"
        case .toggleFloat: return "Float this pane, or put it back in the split"
        case .minimizeFloat: return "Put the floating pane away, or show it again"
        case .copyMode: return "Copy mode: select with the keyboard"
        case .closePane: return "Close this pane"
        case .newWindow: return "New window"
        case .focusBack: return "Back to the pane, tab or workspace before"
        case .focusForward: return "Forward to the pane, tab or workspace after"
        case .newTab: return "New tab"
        case .newWorkspace: return "New workspace…"
        case .closeTab: return "Close this tab"
        case .reopenClosedTab: return "Reopen the closed tab"
        case .insertPath: return "Insert a path…"
        case .dictation: return "Dictation: type what you say (ditado por voz)"
        case .toggleNotifications: return "Turn notifications on or off"
        case .removeWorkspace: return "Remove this workspace from the window"
        case .killWorkspace: return "Kill this workspace"
        case .chooseTheme: return "Change the theme…"
        case .chooseFont: return "Change the font…"
        case .cursorEffect: return "Cursor effect…"
        case .fontBigger: return "Bigger text"
        case .fontSmaller: return "Smaller text"
        case .fontReset: return "Reset the text size"
        case .clearTheme: return "Use the Ghostty config's own theme"
        }
    }

    var symbol: String {
        switch self {
        case .toggleSidebar: return "sidebar.left"
        case .toggleVerticalTabs: return "list.bullet.rectangle"
        case .splitRight: return "rectangle.split.2x1"
        case .splitDown: return "rectangle.split.1x2"
        case .toggleFloat: return "rectangle.on.rectangle"
        case .minimizeFloat: return "rectangle.bottomhalf.inset.filled"
        case .copyMode: return "text.cursor"
        case .closePane: return "xmark.rectangle"
        case .newWindow: return "macwindow.badge.plus"
        case .focusBack: return "chevron.backward"
        case .focusForward: return "chevron.forward"
        case .newTab: return "plus.rectangle"
        case .newWorkspace: return "folder.badge.plus"
        case .closeTab: return "xmark"
        case .reopenClosedTab: return "arrow.uturn.left.square"
        case .insertPath: return "doc.badge.plus"
        case .dictation: return "mic"
        case .toggleNotifications: return "bell"
        case .removeWorkspace: return "eye.slash"
        case .killWorkspace: return "bolt.slash"
        case .chooseTheme: return "paintpalette"
        case .chooseFont: return "textformat"
        case .cursorEffect: return "cursorarrow.motionlines"
        case .fontBigger: return "textformat.size.larger"
        case .fontSmaller: return "textformat.size.smaller"
        case .fontReset: return "arrow.counterclockwise"
        case .clearTheme: return "arrow.uturn.backward"
        }
    }

    /// Whether choosing it opens another list rather than doing something.
    var opens: PaletteCatalog? {
        switch self {
        case .chooseTheme: return .themes
        case .chooseFont: return .fonts
        case .cursorEffect: return .cursorEffects
        default: return nil
        }
    }

    /// Said out loud in the row, because these do not undo.
    var isDestructive: Bool {
        switch self {
        case .killWorkspace, .closeTab, .closePane, .removeWorkspace: return true
        default: return false
        }
    }
}
