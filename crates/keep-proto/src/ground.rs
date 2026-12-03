//! The person's messages in a Codex conversation, on the ground the theme gives them.
//!
//! Keep's theme draws the person's messages on colour 8 of the palette (lime in Keep Escuro): it is what Claude Code
//! paints them with. Codex paints its own with a colour it makes up, the terminal's background with 16% of white
//! over it (0.173, read off a real conversation on 02/12/2026: `48;2;71;72;72` on Keep Escuro's `#242626`), as a
//! true colour no theme reaches, and on a dark ground it is hard to tell from the ground. So whoever hands the
//! tab's bytes to the surface (the `keep` client on macOS, the app's session on Windows) sets colour 8 where Codex
//! set that ground. Only that colour, which nothing else works out; the rest of the stream goes by as it came.
//!
//! shortcut: dark grounds only, and Codex's 16%. On a light ground, or when Codex changes its share, the messages
//! keep the colour Codex gives them: look here when the lime is gone from a Codex tab.

use std::io::{self, Write};

/// The ground Codex gives the person's messages over `ground`, the terminal's background; None on a light one.
pub fn codex_person(ground: [u8; 3]) -> Option<[u8; 3]> {
    let [r, g, b] = ground.map(f32::from);
    // As Codex tells light from dark, and as it blends: in f32, cut and not rounded.
    if 0.299 * r + 0.587 * g + 0.114 * b > 128.0 {
        return None;
    }
    Some(ground.map(|c| (255.0 * 0.16 + f32::from(c) * 0.84) as u8))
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

/// A writer to the surface that sets colour 8 where the stream sets `target` as the background.
pub struct Recolour<W: Write> {
    out: W,
    target: Option<[u8; 3]>,
    /// The start of a sequence the last write ended in the middle of.
    held: Vec<u8>,
    scratch: Vec<u8>,
}

impl<W: Write> Recolour<W> {
    pub fn new(out: W, target: Option<[u8; 3]>) -> Self {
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

/// `buf`, after what was `held`, into `out` with the target ground replaced; a sequence left open goes to `held`.
pub fn recolour(held: &mut Vec<u8>, target: [u8; 3], buf: &[u8], out: &mut Vec<u8>) {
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

/// The parameters of an SGR, with `48;2;r;g;b` (or `48:2::r:g:b`) of the target turned into colour 8.
fn sgr(params: &[u8], target: [u8; 3], out: &mut Vec<u8>) {
    let parts: Vec<&[u8]> = params.split(|b| *b == b';').collect();
    let mut k = 0;
    while k < parts.len() {
        if k > 0 {
            out.push(b';');
        }
        if parts[k] == b"48" && parts.get(k + 1) == Some(&&b"2"[..]) && k + 4 < parts.len() && is(&parts[k + 2..k + 5], target) {
            out.extend_from_slice(b"48;5;8");
            k += 5;
            continue;
        }
        let fields: Vec<&[u8]> = parts[k].split(|b| *b == b':').collect();
        if matches!(fields.len(), 5 | 6) && fields[0] == b"48" && fields[1] == b"2" && is(&fields[fields.len() - 3..], target) {
            out.extend_from_slice(b"48:5:8");
        } else {
            out.extend_from_slice(parts[k]);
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

    /// What reaches the surface when `chunks` are written one by one.
    fn through(chunks: &[&[u8]]) -> Vec<u8> {
        let mut writer = Recolour::new(Vec::new(), Some(LIME));
        for chunk in chunks {
            writer.write_all(chunk).unwrap();
        }
        writer.out
    }

    #[test]
    fn codex_person_is_the_ground_with_a_sixth_of_white() {
        // Keep Escuro, as a real Codex 0.173 painted the person's message on it.
        assert_eq!(codex_person([0x24, 0x26, 0x26]), Some(LIME));
        assert_eq!(codex_person([0, 0, 0]), Some([40, 40, 40]));
        // A light ground: Codex darkens it by a share not known here.
        assert_eq!(codex_person([0xfa, 0xfa, 0xfa]), None);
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
    fn everything_else_goes_by_as_it_came() {
        for same in [
            &b"plain text, no escape"[..],
            b"\x1b[48;2;62;64;64m",            // Codex's own box, another grey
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
    fn without_a_target_nothing_is_touched() {
        let mut writer = Recolour::new(Vec::new(), None);
        writer.write_all(b"\x1b[48;2;71;72;72m").unwrap();
        assert_eq!(writer.out, b"\x1b[48;2;71;72;72m");
    }
}
