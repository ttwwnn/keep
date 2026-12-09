//! The person's messages and the input box in a Codex conversation, on the colours the theme gives them.
//!
//! Keep's theme draws the person's messages on colour 8 of the palette (lime in Keep Escuro): it is what Claude Code
//! paints them with. Codex paints its own with a colour it makes up, the terminal's background with 16% of white
//! over it (0.173, read off a real conversation on 02/12/2026: `48;2;71;72;72` on Keep Escuro's `#242626`), as a
//! true colour no theme reaches, and on a dark ground it is hard to tell from the ground. Its input box gets another,
//! 12% of white (`48;2;62;64;64`), where Claude Code leaves the terminal's own ground and draws a rule above and one
//! below (the rules are the app's: `CodexRules` on macOS, `codexRules.ts` on Windows). So whoever hands the tab's
//! bytes to the surface (the `keep` client on macOS, the app's session on Windows) sets colour 8 where Codex set the
//! person's ground and the default ground where it set the box's. Only those two colours, which nothing else works
//! out; the rest of the stream goes by as it came.
//!
//! shortcut: dark grounds only, and Codex's 16% and 12%. On a light ground, or when Codex changes its shares, the
//! messages and the box keep the colours Codex gives them: look here when the lime is gone from a Codex tab.

use std::io::{self, Write};

/// The grounds Codex paints over the terminal's background: the person's messages and its input box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Codex {
    pub person: [u8; 3],
    pub input: [u8; 3],
}

/// The grounds Codex paints over `ground`, the terminal's background; None on a light one.
pub fn codex(ground: [u8; 3]) -> Option<Codex> {
    let [r, g, b] = ground.map(f32::from);
    // As Codex tells light from dark, and as it blends: in f32, cut and not rounded.
    if 0.299 * r + 0.587 * g + 0.114 * b > 128.0 {
        return None;
    }
    let white = |share: f32| ground.map(|c| (255.0 * share + f32::from(c) * (1.0 - share)) as u8);
    Some(Codex { person: white(0.16), input: white(0.12) })
}

/// The file beside a surface's `showing` in which the macOS app writes the theme's background (`rrggbb`) once it has
/// settled its theme: what the `keep` client of a surface made before then waits for (`wait`).
pub const FILE: &str = "ground";

/// The theme's background in `file` (`FILE`), once it is there: looked for every few milliseconds, for `limit` at
/// most. For the first screen of a surface the app made before it settled its theme.
pub fn wait(file: &std::path::Path, limit: std::time::Duration) -> Option<[u8; 3]> {
    let start = std::time::Instant::now();
    loop {
        if let Some(ground) = std::fs::read_to_string(file).ok().and_then(|t| parse(t.trim())) {
            return Some(ground);
        }
        if start.elapsed() >= limit {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// `rrggbb`, as the app writes a colour in the attach file.
pub fn parse(hex: &str) -> Option<[u8; 3]> {
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// What a sequence still open at the end of a write is kept to, waiting for its end: one longer goes out as it is.
const HELD_MAX: usize = 256;

/// A writer to the surface that sets colour 8 and the default ground where the stream sets Codex's.
pub struct Recolour<W: Write> {
    out: W,
    target: Option<Codex>,
    /// The start of a sequence the last write ended in the middle of.
    held: Vec<u8>,
    scratch: Vec<u8>,
}

impl<W: Write> Recolour<W> {
    pub fn new(out: W, target: Option<Codex>) -> Self {
        Self { out, target, held: Vec::new(), scratch: Vec::new() }
    }
}

impl<W: Write> Write for Recolour<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(target) = self.target else { return self.out.write(buf) };
        // Nothing to look at: no sequence open, none begun.
        if self.held.is_empty() && !buf.contains(&0x1b) {
            self.out.write_all(buf)?;
            return Ok(buf.len());
        }
        self.scratch.clear();
        recolour(&mut self.held, target, buf, &mut self.scratch);
        self.out.write_all(&self.scratch)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// `buf`, after what was `held`, into `out` with Codex's grounds replaced; a sequence left open goes to `held`.
pub fn recolour(held: &mut Vec<u8>, target: Codex, buf: &[u8], out: &mut Vec<u8>) {
    let mut data = std::mem::take(held);
    data.extend_from_slice(buf);
    let mut i = 0;
    while i < data.len() {
        let Some(found) = data[i..].iter().position(|b| *b == 0x1b) else {
            out.extend_from_slice(&data[i..]);
            return;
        };
        let esc = i + found;
        out.extend_from_slice(&data[i..esc]);
        let Some(&next) = data.get(esc + 1) else {
            // The escape alone at the end: what it opens comes with the next write.
            *held = data[esc..].to_vec();
            return;
        };
        if next != b'[' {
            out.push(0x1b);
            i = esc + 1;
            continue;
        }
        // CSI: parameter and intermediate bytes, then the final one.
        let mut end = esc + 2;
        while end < data.len() && (0x20..=0x3f).contains(&data[end]) {
            end += 1;
        }
        if end == data.len() {
            if data.len() - esc > HELD_MAX {
                out.extend_from_slice(&data[esc..]);
            } else {
                *held = data[esc..].to_vec();
            }
            return;
        }
        if data[end] == b'm' {
            out.extend_from_slice(b"\x1b[");
            sgr(&data[esc + 2..end], target, out);
            out.push(b'm');
        } else {
            out.extend_from_slice(&data[esc..=end]);
        }
        i = end + 1;
    }
}

/// The parameters of an SGR, with `48;2;r;g;b` (or `48:2::r:g:b`) of the person's ground turned into colour 8 and
/// that of the input box into the default ground.
fn sgr(params: &[u8], target: Codex, out: &mut Vec<u8>) {
    let parts: Vec<&[u8]> = params.split(|b| *b == b';').collect();
    let swap = |rgb: &[&[u8]], colon: bool| -> Option<&'static [u8]> {
        if is(rgb, target.person) {
            Some(if colon { b"48:5:8" } else { b"48;5;8" })
        } else if is(rgb, target.input) {
            Some(b"49")
        } else {
            None
        }
    };
    let mut k = 0;
    while k < parts.len() {
        if k > 0 {
            out.push(b';');
        }
        if parts[k] == b"48" && parts.get(k + 1) == Some(&&b"2"[..]) && k + 4 < parts.len() {
            if let Some(with) = swap(&parts[k + 2..k + 5], false) {
                out.extend_from_slice(with);
                k += 5;
                continue;
            }
        }
        let fields: Vec<&[u8]> = parts[k].split(|b| *b == b':').collect();
        match matches!(fields.len(), 5 | 6) && fields[0] == b"48" && fields[1] == b"2" {
            true => out.extend_from_slice(swap(&fields[fields.len() - 3..], true).unwrap_or(parts[k])),
            false => out.extend_from_slice(parts[k]),
        }
        k += 1;
    }
}

/// Whether three decimal fields are the target, give or take one in each: Codex's arithmetic, not ours.
fn is(rgb: &[&[u8]], target: [u8; 3]) -> bool {
    rgb.iter().zip(target).all(|(field, want)| {
        std::str::from_utf8(field).ok().and_then(|t| t.parse::<u8>().ok()).is_some_and(|got| got.abs_diff(want) <= 1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIME: [u8; 3] = [71, 72, 72];
    const KEEP_ESCURO: Codex = Codex { person: LIME, input: [62, 64, 64] };

    /// What reaches the surface when `chunks` are written one by one.
    fn through(chunks: &[&[u8]]) -> Vec<u8> {
        let mut writer = Recolour::new(Vec::new(), Some(KEEP_ESCURO));
        for chunk in chunks {
            writer.write_all(chunk).unwrap();
        }
        writer.out
    }

    #[test]
    fn codex_grounds_are_the_ground_with_white_over_it() {
        // Keep Escuro, as a real Codex 0.173 painted the person's message and its input box on it.
        assert_eq!(codex([0x24, 0x26, 0x26]), Some(KEEP_ESCURO));
        assert_eq!(codex([0, 0, 0]), Some(Codex { person: [40, 40, 40], input: [30, 30, 30] }));
        // A ground that is not grey, Ghostty's own: a real Codex 0.173 painted its box `48;2;65;69;76` on it
        // (09/12/2026), cut and not rounded in each channel (65.8, 69.3, 76.4).
        assert_eq!(codex([0x28, 0x2c, 0x34]), Some(Codex { person: [74, 77, 84], input: [65, 69, 76] }));
        // A light ground: Codex darkens it by a share not known here.
        assert_eq!(codex([0xfa, 0xfa, 0xfa]), None);
        assert_eq!(parse("242626"), Some([0x24, 0x26, 0x26]));
        assert_eq!(parse("24262"), None);
        assert_eq!(parse("zz2626"), None);
        assert_eq!(parse("çç26"), None);
    }

    #[test]
    fn the_persons_ground_becomes_colour_8() {
        assert_eq!(through(&[b"a\x1b[48;2;71;72;72mb"]), b"a\x1b[48;5;8mb");
        // Among other attributes, in either order, and one off in each channel.
        assert_eq!(through(&[b"\x1b[1;2;48;2;71;72;72;38;2;1;2;3m"]), b"\x1b[1;2;48;5;8;38;2;1;2;3m");
        assert_eq!(through(&[b"\x1b[48;2;70;73;72m"]), b"\x1b[48;5;8m");
        // As a terminal writes a colour back, with colons.
        assert_eq!(through(&[b"\x1b[1;48:2::71:72:72m"]), b"\x1b[1;48:5:8m");
        assert_eq!(through(&[b"\x1b[48:2:71:72:72m"]), b"\x1b[48:5:8m");
    }

    #[test]
    fn the_input_box_takes_the_terminals_ground() {
        // As Codex 0.173 paints a padding row and the prompt of its box.
        assert_eq!(through(&[b"\x1b[0m\x1b[48;2;62;64;64m    \x1b[0m"]), b"\x1b[0m\x1b[49m    \x1b[0m");
        assert_eq!(
            through(&[b"\x1b[1m\x1b[38;2;254;188;91m\x1b[48;2;62;64;64m\xe2\x80\xba"]),
            "\u{1b}[1m\u{1b}[38;2;254;188;91m\u{1b}[49m›".as_bytes()
        );
        assert_eq!(through(&[b"\x1b[2;48:2::62:64:64m"]), b"\x1b[2;49m");
        // The letter in that grey is not a ground.
        assert_eq!(through(&[b"\x1b[38;2;62;64;64m"]), b"\x1b[38;2;62;64;64m");
    }

    #[test]
    fn everything_else_goes_by_as_it_came() {
        for same in [
            &b"plain text, no escape"[..],
            b"\x1b[48;2;52;54;54m",            // another grey
            b"\x1b[38;2;71;72;72m",            // the same colour as the letter
            b"\x1b[48;2;71;72m",               // cut short
            b"\x1b[48;5;71;72;72m",            // an indexed colour and two other attributes
            b"\x1b[0m\x1b[H\x1b[2J\x1b[?25l",  // not colours
            b"\x1b]8;;http://x/48;2;71;72;72m\x1b\\", // inside a link's address
            b"\x1b[48;2;71;72;72H",            // the numbers of another sequence
            "ação \u{1b}[1mé\u{1b}[0m".as_bytes(),
        ] {
            assert_eq!(through(&[same]), same, "{}", String::from_utf8_lossy(same));
        }
    }

    #[test]
    fn a_sequence_cut_between_two_writes_is_put_together() {
        let whole = b"x\x1b[1;48;2;71;72;72my";
        for cut in 1..whole.len() {
            assert_eq!(through(&[&whole[..cut], &whole[cut..]]), b"x\x1b[1;48;5;8my", "cut at {cut}");
        }
        // Byte by byte.
        let bytes: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(through(&bytes), b"x\x1b[1;48;5;8my");
    }

    #[test]
    fn a_sequence_that_never_ends_is_not_kept_for_ever() {
        let mut long = b"\x1b[".to_vec();
        long.extend(std::iter::repeat_n(b'1', HELD_MAX + 10));
        assert_eq!(through(&[&long]), long);
    }

    #[test]
    fn the_settled_ground_is_waited_for() {
        let dir = std::env::temp_dir().join(format!("keep-ground-wait-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        let _ = std::fs::remove_file(&file);
        assert_eq!(wait(&file, std::time::Duration::from_millis(30)), None);
        let writer = {
            let file = file.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(60));
                std::fs::write(&file, "242626\n").unwrap();
            })
        };
        assert_eq!(wait(&file, std::time::Duration::from_secs(5)), Some([0x24, 0x26, 0x26]));
        writer.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn without_a_target_nothing_is_touched() {
        let mut writer = Recolour::new(Vec::new(), None);
        writer.write_all(b"\x1b[48;2;71;72;72m").unwrap();
        assert_eq!(writer.out, b"\x1b[48;2;71;72;72m");
    }
}
