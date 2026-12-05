//! What a program in a tab tells the daemon through the terminal itself:
//! what it is doing, and how the last command ended.
//!
//! A program that cannot reach the daemon's socket — an AI held to a folder
//! is denied it on purpose (`keep ia confinar`), a shell on another machine
//! over ssh has no such socket — can still write to its terminal, and every
//! byte it writes passes through the daemon on the way to the screen. So the
//! daemon reads these marks out of a tab's output:
//!
//! - `ESC ] 7501 ; state=<s>[:msg=<base64>] ST`, the state, in the words of
//!   the status sequence other terminals read (`idle`, `working`, `blocked`,
//!   `done`, `error`, `clear`; keys it does not know are passed over), with
//!   the text as base64 of UTF-8;
//! - `ESC ] 133 ; D [; <code>] ST` (and VS Code's `633`), the end of a command
//!   as shell integration announces it;
//! - `ESC ] 7502 ; open=<base64> ST`, something to open where the tab is
//!   being looked at — a URL, or a file by its absolute path on the tab's
//!   computer (`keep abrir`, docs/remoto.md). The daemon passes it on; the
//!   clients act on it.
//!
//! `ST` is `ESC \` or BEL. The marks pass on to the screen untouched: a
//! terminal that does not know them ignores them. Nothing in them is trusted:
//! a mark longer than [`MARK_MAX`] is dropped whole, and the text is cleaned
//! (`clean_state_text`) before anyone keeps it.

use crate::{STATE_BLOCKED, STATE_DONE, STATE_IDLE, STATE_NONE, STATE_WORKING, clean_state_text};

/// The longest mark read, in bytes, from its number to its end. Longer ones
/// (an OSC 52 carrying a clipboard, say) are passed over without being kept.
pub const MARK_MAX: usize = 4096;

/// The OSC number of the state mark.
pub const STATE_OSC: u32 = 7501;

/// The OSC number of the mark asking to open something where the tab is seen.
pub const OPEN_OSC: u32 = 7502;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A `STATE_*` level ([`STATE_NONE`] clears) and its text, cleaned.
    State { level: u8, text: String },
    /// A command ended, with its exit code when the shell said it.
    Exit(Option<i32>),
    /// A URL or an absolute path to open where the tab is seen, as the program asked (nothing in it checked yet
    /// but that it is text without control characters).
    Open(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
}

/// Reads marks out of a stream that may split them anywhere.
#[derive(Debug, Default)]
pub struct Scanner {
    phase: Phase,
    body: Vec<u8>,
    too_long: bool,
}

impl Scanner {
    /// The marks completed by `data`, in order.
    pub fn scan(&mut self, data: &[u8]) -> Vec<Mark> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < data.len() {
            if self.phase == Phase::Ground {
                // Most of a stream is text: skip to the next escape at once.
                match data[i..].iter().position(|&b| b == 0x1b) {
                    Some(at) => {
                        i += at + 1;
                        self.phase = Phase::Esc;
                    }
                    None => return out,
                }
                continue;
            }
            let b = data[i];
            i += 1;
            self.phase = match (self.phase, b) {
                (Phase::Esc, b']') => {
                    self.body.clear();
                    self.too_long = false;
                    Phase::Osc
                }
                (Phase::Esc, 0x1b) => Phase::Esc,
                (Phase::Esc, _) => Phase::Ground,
                (Phase::Osc, 0x07) | (Phase::OscEsc, b'\\') => {
                    if !self.too_long {
                        out.extend(parse(&self.body));
                    }
                    Phase::Ground
                }
                (Phase::Osc, 0x1b) => Phase::OscEsc,
                // CAN and SUB cancel a sequence.
                (Phase::Osc, 0x18 | 0x1a) => Phase::Ground,
                (Phase::Osc, _) => {
                    if self.body.len() < MARK_MAX {
                        self.body.push(b);
                    } else {
                        self.too_long = true;
                    }
                    Phase::Osc
                }
                // An escape that is not the end ends the OSC unread, and may start another.
                (Phase::OscEsc, b']') => {
                    self.body.clear();
                    self.too_long = false;
                    Phase::Osc
                }
                (Phase::OscEsc, 0x1b) => Phase::Esc,
                (Phase::OscEsc, _) | (Phase::Ground, _) => Phase::Ground,
            };
        }
        out
    }
}

fn parse(body: &[u8]) -> Option<Mark> {
    let body = std::str::from_utf8(body).ok()?;
    let (number, rest) = body.split_once(';').unwrap_or((body, ""));
    match number {
        "7501" => {
            let mut level = None;
            let mut text = String::new();
            for field in rest.split(':') {
                match field.split_once('=') {
                    Some(("state", s)) => level = level_named(s),
                    Some(("msg", m)) => text = clean_state_text(&String::from_utf8_lossy(&base64_decode(m)?)),
                    _ => {}
                }
            }
            Some(Mark::State { level: level?, text: if level == Some(STATE_NONE) { String::new() } else { text } })
        }
        "7502" => {
            let target = rest.split(':').find_map(|f| f.strip_prefix("open="))?;
            let target = String::from_utf8(base64_decode(target)?).ok()?;
            (!target.is_empty() && !target.chars().any(char::is_control)).then_some(Mark::Open(target))
        }
        "133" | "633" => {
            let mut fields = rest.split(';');
            (fields.next()? == "D").then(|| Mark::Exit(fields.next().and_then(|c| c.trim().parse().ok())))
        }
        _ => None,
    }
}

/// The level a state word names. `error` wants someone, as a question does.
pub fn level_named(word: &str) -> Option<u8> {
    Some(match word {
        "idle" => STATE_IDLE,
        "working" => STATE_WORKING,
        "blocked" | "error" => STATE_BLOCKED,
        "done" => STATE_DONE,
        "clear" => STATE_NONE,
        _ => return None,
    })
}

/// The word a level is said with in the mark.
pub fn level_word(level: u8) -> &'static str {
    match level {
        STATE_IDLE => "idle",
        STATE_WORKING => "working",
        STATE_BLOCKED => "blocked",
        STATE_DONE => "done",
        _ => "clear",
    }
}

/// The mark saying `level` and `text`, ready to write to a terminal.
pub fn state_mark(level: u8, text: &str) -> Vec<u8> {
    let text = clean_state_text(text);
    let mut out = format!("\x1b]{STATE_OSC};state={}", level_word(level));
    if level != STATE_NONE && !text.is_empty() {
        out.push_str(":msg=");
        out.push_str(&base64_encode(text.as_bytes()));
    }
    out.push_str("\x1b\\");
    out.into_bytes()
}

/// The mark asking to open `target` where the tab is seen, ready to write to a terminal.
pub fn open_mark(target: &str) -> Vec<u8> {
    format!("\x1b]{OPEN_OSC};open={}\x1b\\", base64_encode(target.as_bytes())).into_bytes()
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ALPHABET[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Standard base64, padded or not. `None` on anything else.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let v = ALPHABET.iter().position(|&a| a == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_goes_both_ways() {
        for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar", "ação 日本"] {
            assert_eq!(base64_decode(&base64_encode(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_decode("Zm8").unwrap(), b"fo");
        assert_eq!(base64_decode("Zm*="), None);
    }

    #[test]
    fn the_state_the_cli_writes_is_the_state_read() {
        let mut s = Scanner::default();
        let mark = state_mark(STATE_BLOCKED, "deploy: confirmar?");
        assert_eq!(s.scan(&mark), vec![Mark::State { level: STATE_BLOCKED, text: "deploy: confirmar?".into() }]);
        assert_eq!(s.scan(&state_mark(STATE_NONE, "ignorado")), vec![Mark::State { level: STATE_NONE, text: String::new() }]);
    }

    #[test]
    fn a_mark_split_anywhere_is_still_read() {
        let stream = [b"texto \x1b[1mx\x1b[0m ".as_slice(), &state_mark(STATE_WORKING, "testes"), b"\x1b]133;D;3\x07$ "].concat();
        for cut in 0..stream.len() {
            let mut s = Scanner::default();
            let mut got = s.scan(&stream[..cut]);
            got.extend(s.scan(&stream[cut..]));
            assert_eq!(
                got,
                vec![Mark::State { level: STATE_WORKING, text: "testes".into() }, Mark::Exit(Some(3))],
                "cortado em {cut}"
            );
        }
    }

    #[test]
    fn nothing_but_the_marks_is_read_and_nothing_trusted() {
        let mut s = Scanner::default();
        // The title, a cwd, the clipboard: none is a mark.
        assert!(s.scan(b"\x1b]0;t\x07\x1b]7;file:///x\x1b\\\x1b]52;c;QUFB\x07").is_empty());
        // Too long, dropped whole, and the next one still read.
        let long = format!("\x1b]7501;state=working:msg={}\x07", "QUFB".repeat(MARK_MAX));
        assert!(s.scan(long.as_bytes()).is_empty());
        assert_eq!(s.scan(b"\x1b]633;D\x07"), vec![Mark::Exit(None)]);
        // An unknown state, bad base64: nothing.
        assert!(s.scan(b"\x1b]7501;state=talvez\x07\x1b]7501;state=done:msg=@@\x07").is_empty());
        // Escapes inside the text come out as spaces, keys not known are passed over.
        let msg = base64_encode("a\x1b]52;c;QQ==\x07b".as_bytes());
        assert_eq!(
            s.scan(format!("\x1b]7501;id=x/y:state=error:msg={msg}:kind=auth\x1b\\").as_bytes()),
            vec![Mark::State { level: STATE_BLOCKED, text: "a ]52;c;QQ== b".into() }]
        );
        // A cancelled sequence, and one cut by another escape, say nothing.
        assert!(s.scan(b"\x1b]7501;state=done\x18\x1b]133;D;1\x1b[0m").is_empty());
        assert_eq!(s.scan(b"\x1b]133;D;0\x1b\x1b]133;D;9\x07"), vec![Mark::Exit(Some(9))]);
    }

    /// What `keep abrir` writes is what a client reads, however the output is cut; text with controls is no target.
    #[test]
    fn the_open_mark_goes_across_whole() {
        let url = "https://exemplo.invalid/entrar?redirect_uri=http%3A%2F%2Flocalhost%3A8765%2F&ç=1";
        let mark = open_mark(url);
        for cut in 0..mark.len() {
            let mut s = Scanner::default();
            let mut got = s.scan(&mark[..cut]);
            got.extend(s.scan(&mark[cut..]));
            assert_eq!(got, vec![Mark::Open(url.into())], "cut at {cut}");
        }
        let mut s = Scanner::default();
        let bad = format!("\x1b]7502;open={}\x07", base64_encode(b"/tmp/a\nb"));
        assert!(s.scan(bad.as_bytes()).is_empty());
        assert!(s.scan(b"\x1b]7502;open=\x07\x1b]7502;nada=QQ==\x07").is_empty());
    }
}
