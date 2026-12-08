//! What a terminal's text links to: which of the paths it prints are there,
//! and opening a path or an address.
//!
//! The page spells each path every way it may have been meant (`src/paths.ts`)
//! and asks here which spelling exists. It opens only what it found, and
//! only the kinds of address a person means to open by clicking.

// Which of the paths the terminal prints are there, and which are on another machine: the core's (crates/keep-conversa),
// shared with the conversation's files and with the `keep` that answers the Android app, where the tests of both live.
pub(crate) use keep_conversa::is_network_path;
pub use keep_conversa::PathHit as Hit;

/// For each group of spellings of one path, the first that exists.
pub fn find(groups: Vec<Vec<String>>) -> Vec<Option<Hit>> {
    keep_conversa::find_paths(groups)
}

/// A test run is not to open anything on the machine it runs on: with
/// `KEEP_LINK_LOG` set, what would have been opened is appended to that file
/// instead (the macOS app has the same hook). True when it was.
fn recorded(line: &str) -> bool {
    use std::io::Write;
    let Some(file) = std::env::var_os("KEEP_LINK_LOG").filter(|f| !f.is_empty()) else { return false };
    if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(log, "{line}");
    }
    true
}

/// Open a file with the program the system has for it, a folder in the file manager.
pub fn open(path: &str) -> Result<(), String> {
    if recorded(path) {
        return Ok(());
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| e.to_string())
}

/// Show a file in the file manager, selected in its folder.
pub fn reveal(path: &str) -> Result<(), String> {
    if recorded(&format!("reveal {path}")) {
        return Ok(());
    }
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| e.to_string())
}

/// What a web address may begin with to be opened from the terminal's text:
/// pages, mail and FTP. The system would hand any other scheme to whatever
/// program registered it, and text a program printed is not to start programs.
fn is_openable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["http://", "https://", "mailto:", "ftp://"].iter().any(|scheme| lower.starts_with(scheme))
}

/// Open an address in the browser, or the mail program.
pub fn open_url(url: &str) -> Result<(), String> {
    if !is_openable(url) {
        return Err(format!("endereço que o Keep não abre: {url}"));
    }
    if recorded(url) {
        return Ok(());
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_mail_and_ftp_are_opened() {
        for url in ["https://example.com/a", "HTTP://x.org", "mailto:a@b.c", "ftp://files.x.org/a"] {
            assert!(is_openable(url), "{url}");
        }
        for url in ["file:///C:/x.exe", "ms-msdt:/id", "javascript:alert(1)", "ssh://host", "tel:+5511999990000", "C:\\x.exe", ""] {
            assert!(!is_openable(url), "{url}");
        }
    }
}
