//! A tab kept by its client while the app has no surface for it.
//!
//! The app lets go of the surfaces of tabs out of sight for long (see
//! `Hibernation` in the macOS app): a surface keeps three render targets of
//! tens of megabytes for as long as it exists. Letting go of one used to mean
//! letting go of everything it held that the daemon does not: the history
//! beyond the page or two the daemon keeps, the main screen under a program on
//! the alternate one, the links in the history, the title, a program's
//! questions answered while nobody was looking.
//!
//! So the client does not go with its surface. All along it has followed what
//! it wrote to the surface into a terminal of its own (`Mirror`), the same
//! size and keeping as much history. When the surface goes, the app having
//! said beforehand that it means to come back (the `hibernate` file beside the
//! client), the client stays attached to the daemon and carries on without
//! one: the tab's output goes into the mirror, the program's questions are
//! answered as the surface would answer them (`facts`, written by the app),
//! and what the program says about itself — a title, a directory, the
//! clipboard, the background colour — is left in files the app watches. When a
//! surface comes back for the tab it finds this client by the directory the
//! app names (`take`), and is handed the whole terminal ([`Terminal::handover`])
//! and the client's very connection to the daemon, so that nothing written in
//! between is missed or repeated. Then the keeper is gone.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::unix::io::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use keep_proto::{ClientMsg, ServerMsg};
use keep_vt::{ClipboardAnswer, ClipboardReader, CursorStyle, Device, Facts, Keyboard, Terminal};

use crate::attach::KittyFlags;

/// Written by the app beside a surface it is about to let go of, and taken
/// away when it will not come back for the tab.
pub const FLAG: &str = "hibernate";
/// Where a surface coming back for the tab asks for it.
pub const SOCKET: &str = "keeper.sock";
/// What the surface would answer about itself; see `read_facts`.
pub const FACTS: &str = "facts";
/// What the program said about itself while kept.
pub const TITLE: &str = "title";
pub const PWD: &str = "pwd";
pub const CLIPBOARD: &str = "clipboard";
pub const BACKGROUND: &str = "background";
/// Written once keeping, with this process's id.
pub const KEPT: &str = "kept";
/// The mirror holds what a handover cannot carry (an image), and the app had
/// better not let go of the surface.
pub const UNKEEPABLE: &str = "unkeepable";
/// Written by a client asked to take a pane over, once it has tried: until
/// then the pane is the old keeper's, and its surface is not to be let go of.
pub const TOOK: &str = "took";
/// A kept program reading the clipboard: the request the keeper leaves for
/// the app, and the answer the app leaves for the keeper.
pub const CLIPBOARD_REQUEST: &str = "clipboard-request";
pub const CLIPBOARD_ANSWER: &str = "clipboard-answer";
/// The keeper asks the app for a surface now: the program is drawing an
/// image, which only a surface can keep.
pub const WAKE: &str = "wake";
/// The app's own files beside the client: whether the surface is on screen,
/// the attach file (read and taken away by the client), and the app's pid,
/// for a later app to tell a directory left behind (`Keeper.sweepOrphans`).
const SHOWING: &str = "showing";
const ATTACH_FILE: &str = ".keep-attach";
const APP_FILE: &str = "app";
/// How much of a sequence cut off at the end of a write the mirror keeps,
/// to hand over: an image's chunk, a clipboard's text.
const CONTINUATION_LIMIT: usize = 1 << 20;
/// How much a keeper holds for a surface to draw an image with.
const HELD_LIMIT: usize = 64 << 20;

/// Whether a directory is one the app made for a surface's client — inside
/// one named `keep-attach` — rather than wherever somebody ran `keep` with an
/// attach file lying about. Only there does a client keep its tab, and only
/// there does it ever remove anything.
pub fn is_attach_dir(dir: &Path) -> bool {
    dir.parent().and_then(|p| p.file_name()).map(|n| n == "keep-attach").unwrap_or(false)
}

/// A line for the tests' record of what a client did (`KEEP_CLIENT_LOG`
/// names the file); nothing at all otherwise. Never the terminal: that is
/// the surface's.
pub fn note(what: std::fmt::Arguments) {
    let Ok(path) = std::env::var("KEEP_CLIENT_LOG") else { return };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    // One write a line: clients note at the same moment, and a line written
    // in pieces was read with another's pieces in between.
    let line = format!("{stamp} {} {what}\n", std::process::id());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

const HELLO: &[u8; 4] = b"KEEP";
const HANDED: &[u8; 4] = b"KEPT";

/// What the app asked of this client, beyond which tab to attach to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Follow the surface into a mirror keeping this much history, in
    /// bytes: the surface's own limit. None: no mirror, no keeping.
    pub mirror: Option<usize>,
    /// Whether the surface clusters graphemes (mode 2027) before any
    /// program says: the mirror must cut text into the same cells.
    pub grapheme: bool,
    /// Whether the surface's cursor blinks (mode 12) before any program
    /// says, as a program asking (DECRQM) is told.
    pub blink: bool,
    /// The surface's cursor shape before any program says (`cursor-style`),
    /// as a program asking (DECRQSS) a keeper is told. None: the mirror's
    /// own, which no program can ask for.
    pub cursor: Option<CursorStyle>,
    /// A kept tab to take over, by the directory its keeper is in.
    pub take: Option<PathBuf>,
    /// The app, whose end is the keeper's.
    pub app: Option<i32>,
    /// The theme's background (`rrggbb`), from which the ground Codex gives the person's messages is worked out
    /// (`ground`). None: the stream goes to the surface untouched.
    pub ground: Option<[u8; 3]>,
    /// The app had not yet settled its theme when it made the surface (at its launch, a `dark:…,light:…` pair is
    /// settled a moment after the first surfaces): `ground` may be the wrong one, and the right one comes beside the
    /// surface's file (`ground::FILE`).
    pub ground_pending: bool,
}

impl Options {
    /// Read the `key=value` lines after the first three of the attach file.
    pub fn parse<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
        let mut options = Self::default();
        for line in lines {
            let Some((key, value)) = line.trim().split_once('=') else { continue };
            match key {
                "mirror" => options.mirror = value.parse().ok().filter(|&n: &usize| n > 0),
                "grapheme" => options.grapheme = value == "1",
                "blink" => options.blink = value == "1",
                "cursor" => options.cursor = CursorStyle::from_config(value),
                "take" => {
                    // Only a directory the app made for a surface: the attach file may be one lying in whatever
                    // folder somebody ran `keep` in, and `take=` names a socket whose descriptor becomes the daemon
                    // connection (every key typed goes through it).
                    options.take = Some(PathBuf::from(value)).filter(|p| !value.is_empty() && p.is_absolute() && is_attach_dir(p))
                }
                "app" => options.app = value.parse().ok().filter(|&p: &i32| p > 0),
                "ground" => options.ground = keep_proto::ground::parse(value),
                "ground-pending" => options.ground_pending = value == "1",
                _ => {}
            }
        }
        options
    }
}

/// The terminal a surface shows, followed byte for byte: the bytes this
/// client writes to it, into a terminal of its own the same size.
pub struct Mirror {
    pub terminal: Terminal,
    size: (u16, u16),
    images: bool,
    /// How much of the images programs send a terminal keeps, as the
    /// library has it: a mirror keeps none while its surface draws them,
    /// a keeper as much as a surface — answering the protocol as it does.
    image_limit: Option<u64>,
    /// The cursor's blinking a program had set, to be said again once the
    /// stream is between sequences: setting the keeper's cursor took it.
    blink_owed: Option<bool>,
    /// What a write ended with that may be the start of an image: the
    /// introducer, or a command whose action is still to come.
    tail: Vec<u8>,
    dir: PathBuf,
    options: Options,
}

impl Mirror {
    pub fn new(cols: u16, rows: u16, options: &Options, dir: &Path) -> Option<Self> {
        let scrollback = options.mirror?;
        if !is_attach_dir(dir) {
            return None;
        }
        let mut terminal = Terminal::new(cols.max(1), rows.max(1)).ok()?.with_default_cursor_unset();
        terminal.set_scrollback_limit(scrollback).ok()?;
        // A handover can fall between two writes that split a sequence; the
        // start of it is handed over too (`Terminal::continuation`). Up to a
        // megabyte, or what the tests say.
        let limit = std::env::var("KEEP_CONTINUATION_LIMIT").ok().and_then(|s| s.parse().ok());
        terminal.track_continuation(limit.unwrap_or(CONTINUATION_LIMIT)).ok()?;
        // The modes the surface starts with that this library does not.
        if options.grapheme {
            terminal.write(b"\x1b[?2027h");
        }
        if options.blink {
            terminal.write(b"\x1b[?12h");
        }
        // The surface keeps the images; a handover could not carry them.
        let image_limit = terminal.image_storage_limit();
        let _ = terminal.set_image_storage_limit(0);
        Some(Self {
            terminal,
            size: (cols.max(1), rows.max(1)),
            images: false,
            image_limit,
            blink_owed: None,
            tail: Vec::new(),
            dir: dir.to_path_buf(),
            options: options.clone(),
        })
    }

    /// A mirror made again from a handover of this one.
    fn remade(&self, handover: &[u8]) -> Option<Self> {
        let mut again = Self::new(self.size.0, self.size.1, &self.options, &self.dir)?;
        again.terminal.write(handover);
        again.images = self.images;
        Some(again)
    }

    /// Say again the cursor's blinking owed, if the stream is between
    /// sequences: written into the middle of one, it would end it.
    fn pay_blink(&mut self) {
        if let Some(blinking) = self.blink_owed {
            if self.terminal.at_ground() {
                self.terminal.write(if blinking { b"\x1b[?12h" } else { b"\x1b[?12l" });
                self.blink_owed = None;
            }
        }
    }

    /// Follow what was written to the surface.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.terminal.write(bytes);
        self.pay_blink();
        // An image (the Kitty graphics protocol, the only one the surface
        // draws) is something a handover cannot carry: once one has been
        // seen, the app is told not to let go of this surface.
        if !self.images && places_image(&mut self.tail, bytes) {
            self.images = true;
            let _ = std::fs::write(self.dir.join(UNKEEPABLE), "images\n");
        }
    }

    /// Whether the mirror stands between two sequences, or knows how the one
    /// it is in the middle of began: a handover now loses nothing.
    pub fn can_hand_over(&self) -> bool {
        self.terminal.continuation().is_some()
    }

    /// Whether these bytes, fed next, would put an image in the terminal —
    /// asked without feeding them.
    fn would_place_image(&self, bytes: &[u8]) -> bool {
        let mut carried = self.tail.clone();
        places_image(&mut carried, bytes)
    }

    #[cfg(test)]
    pub fn holds_images(&self) -> bool {
        self.images
    }

    /// The surface's grid, as its terminal reports it: the mirror follows
    /// before what is written next, which the surface will read at that size.
    pub fn follow(&mut self, size: (u16, u16)) {
        if size != self.size && size.0 > 0 && size.1 > 0 && self.terminal.resize(size.0, size.1).is_ok() {
            self.size = size;
        }
    }
}

/// Whether `bytes`, after what `carried` kept of the write before, hold a
/// Kitty graphics command (APC `G`) that leaves an image in the terminal:
/// any but a query (`a=q`, how a program finds out the protocol is spoken
/// at all) and a delete (`a=d`). A command whose action the write cut off,
/// or whose introducer it split, is carried to the next.
fn places_image(carried: &mut Vec<u8>, bytes: &[u8]) -> bool {
    let mut data = std::mem::take(carried);
    data.extend_from_slice(bytes);
    let mut at = 0;
    while let Some(found) = data[at..].windows(3).position(|w| w == b"\x1b_G") {
        let start = at + found + 3;
        // The control data runs to the payload (`;`) or to the end (ESC).
        match data[start..].iter().position(|&b| b == b';' || b == 0x1b) {
            Some(end) => {
                if image_action(&data[start..start + end]) {
                    return true;
                }
                at = start + end;
            }
            // Control data that long is no command this knows: an image,
            // to be safe.
            None if data.len() - start > 256 => return true,
            None => {
                *carried = data[at + found..].to_vec();
                return false;
            }
        }
    }
    // An introducer the write may have split: ESC, or ESC _.
    let keep = if data.ends_with(b"\x1b_") { 2 } else if data.ends_with(b"\x1b") { 1 } else { 0 };
    *carried = data[data.len() - keep..].to_vec();
    false
}

/// Whether a graphics command's control data (`a=T,f=100,…`) puts an image
/// in the terminal: transmit (the default), display, frames, animation.
fn image_action(control: &[u8]) -> bool {
    let action = control
        .split(|&b| b == b',')
        .find_map(|pair| pair.strip_prefix(b"a="))
        .and_then(|value| value.first().copied())
        .unwrap_or(b't');
    !matches!(action, b'q' | b'd')
}

/// Dark or light, as the surface itself answers CSI ? 996 n.
///
/// The app cannot say: a Ghostty surface's answer does not follow what the
/// app tells it of the colour scheme (it answered light, `997;2`, in a dark
/// window on a dark system, measured). So the client asks the surface, with
/// a question of its own written before the tab's output, and again each
/// time the surface goes out of sight; and it listens to the surface telling
/// the program — answers and the reports of mode 2031 alike — on their way
/// back. A keeper answers with what it last heard.
#[derive(Default)]
pub struct Scheme {
    /// 0 not heard, 1 dark, 2 light: as CSI ? 997 says it.
    heard: std::sync::atomic::AtomicU8,
    /// Answers to the client's own questions still to come, not to be passed
    /// on to the program, which asked nothing.
    owed: std::sync::atomic::AtomicU32,
}

impl Scheme {
    /// The question, for the surface; its answer is not the program's.
    pub fn ask(&self) -> &'static [u8] {
        self.owed.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        b"\x1b[?996n"
    }

    /// Dark, light, or nothing heard yet.
    pub fn dark(&self) -> Option<bool> {
        match self.heard.load(std::sync::atomic::Ordering::Acquire) {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }

    /// Input from the surface, with every scheme report in it heard, and the
    /// answers owed to the client's own questions taken out. A report split
    /// between two reads is passed on whole and goes unheard: holding the
    /// start of an escape sequence back would hold back the escape key too,
    /// and nothing but a report starts the way `ESC [ ? 9` does, so only that
    /// much is ever held.
    pub fn filter(&self, held: &mut Vec<u8>, input: &[u8]) -> Vec<u8> {
        use std::sync::atomic::Ordering;
        let mut source = std::mem::take(held);
        source.extend_from_slice(input);
        let mut out = Vec::with_capacity(source.len());
        let mut at = 0;
        while at < source.len() {
            let rest = &source[at..];
            let report = [&b"\x1b[?997;1n"[..], &b"\x1b[?997;2n"[..]]
                .into_iter()
                .find(|r| rest.starts_with(r));
            if let Some(report) = report {
                self.heard.store(report[7] - b'0', Ordering::Release);
                let owed = self.owed.load(Ordering::Acquire);
                if owed > 0 && self.owed.compare_exchange(owed, owed - 1, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                    at += report.len();
                    continue;
                }
                out.extend_from_slice(report);
                at += report.len();
                continue;
            }
            if rest.len() < 9 && rest.len() >= 4 && b"\x1b[?997;".starts_with(&rest[..rest.len().min(7)]) {
                *held = rest.to_vec();
                return out;
            }
            out.push(source[at]);
            at += 1;
        }
        out
    }
}

/// What the surface would answer, as the app wrote it: `key=value` lines,
/// colours as six hex digits.
pub fn read_facts(dir: &Path) -> Facts {
    let body = std::fs::read_to_string(dir.join(FACTS)).unwrap_or_default();
    parse_facts(&body)
}

pub fn parse_facts(body: &str) -> Facts {
    // What a surface runs as unless its config says otherwise (`term`).
    let mut facts = Facts { terminfo: Some("xterm-ghostty".to_string()), ..Facts::default() };
    for line in body.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key {
            "foreground" => facts.foreground = hex(value),
            "background" => facts.background = hex(value),
            "cursor" => facts.cursor = hex(value),
            "palette" => {
                let palette: Vec<[u8; 3]> = value.split(',').filter_map(hex).collect();
                facts.palette = (palette.len() == 256).then_some(palette);
            }
            "scheme" => facts.dark = match value { "dark" => Some(true), "light" => Some(false), _ => None },
            "cell" => {
                facts.cell = value.split_once(',').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            }
            "xtversion" => facts.xtversion = Some(value.to_string()).filter(|v| !v.is_empty()),
            "terminfo" => facts.terminfo = Some(value.to_string()).filter(|v| !v.is_empty()),
            "da" => {
                // conformance;features…/type;firmware;rom[/unit]
                let parts: Vec<&str> = value.split('/').collect();
                let first: Vec<u16> = parts.first().map(|p| numbers(p)).unwrap_or_default();
                let second: Vec<u16> = parts.get(1).map(|p| numbers(p)).unwrap_or_default();
                if let (Some(&conformance), [device_type, firmware, rom]) = (first.first(), second.as_slice()) {
                    facts.device = Some(Device {
                        conformance,
                        features: first[1..].to_vec(),
                        device_type: *device_type,
                        firmware: *firmware,
                        rom: *rom,
                        tertiary: parts.get(2).and_then(|u| u32::from_str_radix(u, 16).ok()),
                    });
                }
            }
            _ => {}
        }
    }
    facts
}

fn numbers(field: &str) -> Vec<u16> {
    field.split(';').filter_map(|n| n.parse().ok()).collect()
}

fn hex(value: &str) -> Option<[u8; 3]> {
    let value = value.trim().trim_start_matches('#');
    if value.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&value[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// One `key=value` line of the facts, as the app wrote it.
fn fact(dir: &Path, key: &str) -> Option<String> {
    let body = std::fs::read_to_string(dir.join(FACTS)).ok()?;
    body.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=').map(str::to_string))
}

/// The kept program's reads of the clipboard (OSC 52) the app has yet to
/// answer, oldest first: the first is the app's to answer — asked in the
/// request file —, the others wait their turn, as one question at a time is
/// put to the person.
///
/// The keeper does not wait for an answer: a surface asking the person goes
/// on reading the program meanwhile, and so does the keeper — the daemon
/// throws away what a client does not read in time, and a client come for
/// the pane would find nobody to give it. The answer goes to the program
/// when the app gives it (`answer_reads`), or, the pane taken before, the
/// question to the surface that took it (`unanswered`).
#[derive(Default)]
struct Reads {
    queue: VecDeque<Read52>,
    asked: u64,
}

/// One read: the words the app answers it by, and the clipboard the
/// program named, as the answer names it.
struct Read52 {
    id: String,
    kind: u8,
}

impl Reads {
    /// The questions still unanswered, as the program asked them, for the
    /// surface taking the pane to answer.
    fn unanswered(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for read in &self.queue {
            out.extend_from_slice(b"\x1b]52;");
            out.push(read.kind);
            out.extend_from_slice(b";?\x1b\\");
        }
        out
    }
}

/// Who answers the kept program reading the clipboard: the app, which reads
/// the pasteboard as for a surface — asking the person first where
/// `clipboard-read` says to. Where the config denies it, nobody is asked and
/// the question goes unanswered, as a surface leaves it.
fn clipboard_reader(dir: PathBuf, reads: Arc<Mutex<Reads>>) -> ClipboardReader {
    Box::new(move |kind| {
        if fact(&dir, "clipboard-read").as_deref() == Some("deny") {
            return ClipboardAnswer::Nothing;
        }
        let Ok(mut reads) = reads.lock() else { return ClipboardAnswer::Nothing };
        reads.asked += 1;
        let id = format!("{}-{}", std::process::id(), reads.asked);
        reads.queue.push_back(Read52 { id: id.clone(), kind });
        if reads.queue.len() == 1 {
            ask_the_app(&dir, &id);
        }
        // Answered later, by `answer_reads`.
        ClipboardAnswer::Nothing
    })
}

fn ask_the_app(dir: &Path, id: &str) {
    let _ = std::fs::remove_file(dir.join(CLIPBOARD_ANSWER));
    publish(dir, CLIPBOARD_REQUEST, format!("{id}\n").as_bytes());
    note(format_args!("asked the app for the clipboard: {id}"));
}

/// The app's answer to the read it was asked, if it has given it: to the
/// program, as a surface answers — the clipboard named, the text in base64,
/// ended with ST —, and the next read put to the app.
fn answer_reads(reads: &Mutex<Reads>, dir: &Path, daemon: &mut UnixStream) {
    let Ok(mut reads) = reads.lock() else { return };
    let Some(first) = reads.queue.front() else { return };
    let Ok(body) = std::fs::read(dir.join(CLIPBOARD_ANSWER)) else { return };
    let mine = format!("{}\n", first.id);
    let Some(text) = body.strip_prefix(mine.as_bytes()) else { return };
    let _ = std::fs::remove_file(dir.join(CLIPBOARD_ANSWER));
    let mut reply = b"\x1b]52;".to_vec();
    reply.push(first.kind);
    reply.push(b';');
    reply.extend_from_slice(&base64(text));
    reply.extend_from_slice(b"\x1b\\");
    note(format_args!("the app answered {}: {} bytes", first.id, text.len()));
    if send_input(daemon, &reply).is_err() {
        leave(dir);
    }
    reads.queue.pop_front();
    if let Some(next) = reads.queue.front() {
        ask_the_app(dir, &next.id);
    }
}

/// Bytes in base64, padded, as OSC 52 carries them.
fn base64(bytes: &[u8]) -> Vec<u8> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63]);
        out.push(ALPHABET[(n >> 12) as usize & 63]);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] } else { b'=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] } else { b'=' });
    }
    out
}

/// Input for the program, in frames the daemon takes: a surface's client
/// sends what it reads from the surface a buffer at a time, and an answer
/// can be bigger than the biggest frame.
fn send_input(daemon: &mut UnixStream, bytes: &[u8]) -> io::Result<()> {
    for chunk in bytes.chunks(1 << 16) {
        ClientMsg::write_input(daemon, chunk)?;
    }
    Ok(())
}

/// Stand in for the surface: answer as the facts say it would, and read the
/// clipboard through the app.
fn stand_in(mirror: &mut Mirror, facts: Facts, dir: &Path, reads: &Arc<Mutex<Reads>>) {
    if let Some(limit) = mirror.image_limit {
        let _ = mirror.terminal.set_image_storage_limit(limit);
    }
    // The surface's cursor until a program says otherwise, as it answers a
    // program asking: the mirror's own, until now, no program can ask for.
    // Both put the cursor's blinking (mode 12) back to the default: what
    // it was — a program's — is said again, between sequences.
    let blinking = mirror.terminal.dec_mode(12);
    if let Some(style) = mirror.options.cursor {
        mirror.terminal.set_default_cursor_style(style);
    }
    mirror.terminal.set_default_cursor_blink(mirror.options.blink);
    if mirror.terminal.dec_mode(12) != blinking {
        mirror.blink_owed = Some(blinking);
        mirror.pay_blink();
    }
    let _ = mirror.terminal.act_as_terminal(facts);
    let _ = mirror.terminal.read_clipboard_with(clipboard_reader(dir.to_path_buf(), Arc::clone(reads)));
}

/// Write a file the app reads, whole or not at all.
fn publish(dir: &Path, name: &str, body: &[u8]) {
    let staging = dir.join(format!(".{name}.{}", std::process::id()));
    if std::fs::write(&staging, body).is_ok() {
        let _ = std::fs::rename(&staging, dir.join(name));
    }
}

/// Ask a kept tab's keeper for it: the terminal as it stands, at this grid,
/// and the connection to the daemon it was kept through.
///
/// A keeper that cannot be had is told to go — its flag taken away, which it
/// sees within a quarter of a second — rather than left answering the
/// program alongside this client, which then attaches the ordinary way.
pub fn take(dir: &Path, cols: u16, rows: u16) -> io::Result<(UnixStream, Vec<u8>)> {
    let taken = try_take(dir, cols, rows);
    if taken.is_err() {
        let _ = std::fs::remove_file(dir.join(FLAG));
    }
    taken
}

/// The most a keeper may say it hands over: a screen and what the mirror holds, nowhere near this.
const SNAPSHOT_LIMIT: usize = 256 << 20;

fn try_take(dir: &Path, cols: u16, rows: u16) -> io::Result<(UnixStream, Vec<u8>)> {
    use std::os::unix::fs::MetadataExt;
    // The keeper is this user's: a directory (and so a socket) made by anybody else is not handed a connection.
    if !is_attach_dir(dir) || std::fs::metadata(dir)?.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::other("not a keeper directory of this user"));
    }
    // The app may have let go of the surface a moment ago, its client still
    // on its way to keeping and not yet listening: worth waiting for while
    // the app still says it means the pane to be kept.
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut conn = loop {
        match connect_in(dir) {
            Ok(conn) => break conn,
            Err(error) if Instant::now() >= deadline || !dir.join(FLAG).exists() => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    conn.set_read_timeout(Some(Duration::from_secs(20)))?;
    let mut hello = HELLO.to_vec();
    hello.extend_from_slice(&cols.to_be_bytes());
    hello.extend_from_slice(&rows.to_be_bytes());
    conn.write_all(&hello)?;
    let (header, fd) = recv_with_fd(&conn, 8)?;
    let fd = fd.ok_or_else(|| io::Error::other("the keeper sent no connection"))?;
    // Owned from here, whatever happens next.
    let daemon = unsafe { UnixStream::from_raw_fd(fd) };
    if &header[..4] != HANDED {
        return Err(io::Error::other("the keeper said something else"));
    }
    let len = u32::from_be_bytes(header[4..8].try_into().unwrap()) as usize;
    if len > SNAPSHOT_LIMIT {
        return Err(io::Error::other("the keeper's snapshot is larger than any screen"));
    }
    let mut snapshot = vec![0u8; len];
    conn.read_exact(&mut snapshot)?;
    daemon.set_read_timeout(None)?;
    note(format_args!("took over {} at {cols}x{rows}: {len} bytes", dir.display()));
    Ok((daemon, snapshot))
}

/// The keeper's socket, by name, from inside its directory: a socket's path
/// has to fit in a hundred-odd bytes, and the app's temporary directory
/// alone takes half.
fn connect_in(dir: &Path) -> io::Result<UnixStream> {
    let here = std::env::current_dir()?;
    std::env::set_current_dir(dir)?;
    let connected = UnixStream::connect(SOCKET);
    std::env::set_current_dir(&here)?;
    connected
}

/// Say, beside this client, that it has tried to take its pane over: the
/// app lets go of the surface only after, the pane being the old keeper's
/// until then.
pub fn tried_to_take(dir: &Path, taken: bool) {
    publish(dir, TOOK, if taken { b"1\n" } else { b"0\n" });
}

/// Everything a keeper needs from the client it was.
pub struct Kept {
    pub daemon: UnixStream,
    pub mirror: Mirror,
    pub flags: KittyFlags,
    pub dir: PathBuf,
    pub app: Option<i32>,
    /// What the surface last said of dark and light.
    pub dark: Option<bool>,
}

/// Dark or light, as the surface would say it: what it said last, until the
/// app says otherwise — the app writes the facts again when the window
/// changes appearance, which the surface would have heard of too.
struct Shade {
    heard: Option<bool>,
    told: Option<bool>,
}

impl Shade {
    fn now(&self) -> Option<bool> {
        self.heard.or(self.told)
    }

    /// The facts the app wrote, with dark or light as the surface would say it.
    fn facts(&mut self, dir: &Path) -> Facts {
        let mut facts = read_facts(dir);
        if facts.dark != self.told {
            // A change since the surface was heard: the app's word now.
            if self.told.is_some() {
                self.heard = None;
            }
            self.told = facts.dark;
        }
        facts.dark = self.now();
        facts
    }
}

/// Carry on without a surface, until one comes for the tab or the app lets
/// it go. Never returns.
pub fn keep(kept: Kept) -> ! {
    let Kept { mut daemon, mut mirror, mut flags, dir, app, dark } = kept;
    // The terminal this client wrote to is gone. Its end, held on to, keeps
    // the pseudo-terminal from being freed, and there are only so many.
    if let Ok(null) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/null") {
        for fd in 0..3 {
            unsafe { libc::dup2(null.as_raw_fd(), fd) };
        }
    }
    let mut shade = Shade { heard: dark, told: read_facts(&dir).dark };
    let mut facts_seen = modified(&dir.join(FACTS));
    let reads = Arc::new(Mutex::new(Reads::default()));
    stand_in(&mut mirror, shade.facts(&dir), &dir, &reads);
    // Nobody is looking: the app hid the surface before letting it go, and
    // its last word to the daemon said so. Said again, in case it did not.
    let _ = ClientMsg::Resize { cols: 0, rows: 0 }.write(&mut daemon);
    let listener = match UnixListener::bind(SOCKET) {
        Ok(listener) => Some(listener),
        Err(_) => {
            // A socket left over from a keeper that died: nobody answers it.
            let _ = std::fs::remove_file(SOCKET);
            UnixListener::bind(SOCKET).ok()
        }
    };
    // A keeper nobody can reach is a pane nobody gets back: the surface that
    // comes for it attaches afresh, and two answering the program is one
    // too many.
    let Some(listener) = listener else { leave(&dir) };
    let _ = listener.set_nonblocking(true);
    publish(&dir, KEPT, format!("{}\n", std::process::id()).as_bytes());
    note(format_args!("keeping {} at {}x{}, dark {:?}", dir.display(), mirror.size.0, mirror.size.1, shade.now()));
    let mut background = mirror.terminal.background_colour();
    let mut checked = Instant::now();
    // A client come for the pane while the mirror was in the middle of a
    // sequence it cannot say the start of: handed over between two, or
    // after a while whatever the mirror is in the middle of.
    let mut waiting: Option<(UnixStream, u16, u16, Instant)> = None;
    // The program began drawing an image: what it writes from then on is
    // held, as it came, for the surface the app is asked for, which draws
    // it — an image is the one thing a handover cannot carry. The mirror
    // stops where the image began. Given up on, if no surface comes, by
    // feeding the mirror all the same: the image lost, nothing else.
    let mut held: Option<(Vec<u8>, Instant)> = None;
    let mut wakes: u32 = 0;
    // How long a surface is waited for: a minute, or what the tests say.
    let patience = std::env::var("KEEP_WAKE_PATIENCE")
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Duration::from_secs_f64)
        .unwrap_or(Duration::from_secs(60));

    let mut answers_checked = Instant::now();
    loop {
        let listening = if waiting.is_none() { Some(listener.as_raw_fd()) } else { None };
        // A read of the clipboard the app has yet to answer is looked for
        // more often than the rest.
        let reading = reads.lock().map(|r| !r.queue.is_empty()).unwrap_or(false);
        let ready = readable(daemon.as_raw_fd(), listening, if reading { 50 } else { 250 });
        if reading && answers_checked.elapsed() >= Duration::from_millis(50) {
            answers_checked = Instant::now();
            answer_reads(&reads, &dir, &mut daemon);
        }
        if ready.0 {
            let bytes = match ServerMsg::read(&mut daemon) {
                Ok(Some(ServerMsg::Output(data))) => data,
                Ok(Some(ServerMsg::Repaint(data))) => {
                    // As the client writes a repaint to its surface.
                    let mut bytes = b"\x1b[H\x1b[2J".to_vec();
                    if !KittyFlags::declared_in(&data) {
                        bytes.extend_from_slice(KittyFlags::FORGET);
                        flags.reset();
                    }
                    bytes.extend_from_slice(&data);
                    bytes
                }
                Ok(Some(_)) => Vec::new(),
                Ok(None) | Err(_) => leave(&dir),
            };
            if held.is_none() && !bytes.is_empty() && mirror.would_place_image(&bytes) {
                // Each time said anew: the app hears a file change, not one
                // that says what it said before.
                wakes += 1;
                note(format_args!("an image while kept: asking the app for a surface ({wakes})"));
                publish(&dir, WAKE, format!("image {wakes}\n").as_bytes());
                held = Some((Vec::new(), Instant::now()));
            }
            match held.as_mut() {
                Some((kept, _)) => kept.extend_from_slice(&bytes),
                None => {
                    flags.observe(&bytes);
                    mirror.feed(&bytes);
                }
            }
            pass_on(&mut mirror, &mut daemon, &dir, &mut background);
        }
        if ready.1 {
            if let Ok((conn, _)) = listener.accept() {
                if let Some((conn, cols, rows)) = greet(conn) {
                    waiting = Some((conn, cols, rows, Instant::now()));
                }
            }
        }
        // No surface came for the image, or what it held grew too big to
        // hold: the mirror takes it all the same.
        if let Some((kept, since)) = held.as_ref() {
            if waiting.is_none() && (since.elapsed() >= patience || kept.len() > HELD_LIMIT) {
                note(format_args!("no surface came for the image: {} bytes to the mirror", kept.len()));
                let (kept, _) = held.take().expect("held");
                flags.observe(&kept);
                mirror.feed(&kept);
                // What the program asked meanwhile is answered now, and what
                // it said of itself told.
                pass_on(&mut mirror, &mut daemon, &dir, &mut background);
                let _ = std::fs::remove_file(dir.join(WAKE));
            }
        }
        if let Some((conn, cols, rows, since)) = waiting.take() {
            if mirror.can_hand_over() || since.elapsed() >= Duration::from_secs(2) {
                let keyboard = Keyboard { main: flags.pushed(false), alternate: flags.pushed(true) };
                let after = held.as_ref().map(|(kept, _)| kept.as_slice()).unwrap_or_default();
                // An answer the app has just given goes to the program; a
                // read still unanswered, to the surface taking the pane, as
                // if the program asked it now.
                answer_reads(&reads, &dir, &mut daemon);
                let unanswered = reads.lock().map(|r| r.unanswered()).unwrap_or_default();
                match hand_over(conn, cols, rows, &daemon, &mut mirror, &keyboard, &unanswered, after) {
                    Ok(()) => leave(&dir),
                    // The terminal was read for the handover, which leaves it
                    // changed: made again from what was to be handed over —
                    // the questions said after it, which the mirror made
                    // again does not stand in to hear, still the app's.
                    Err(Failed(Some(snapshot))) => {
                        if let Some(mut again) = mirror.remade(&snapshot) {
                            stand_in(&mut again, shade.facts(&dir), &dir, &reads);
                            mirror = again;
                        }
                    }
                    Err(Failed(None)) => {}
                }
            } else {
                waiting = Some((conn, cols, rows, since));
            }
        }
        if checked.elapsed() >= Duration::from_millis(250) {
            checked = Instant::now();
            if !dir.join(FLAG).exists() || app.map(|pid| !alive(pid)).unwrap_or(false) {
                leave(&dir);
            }
            let seen = modified(&dir.join(FACTS));
            if seen != facts_seen {
                facts_seen = seen;
                let before = shade.now();
                let facts = shade.facts(&dir);
                // As a surface told of a new scheme tells a program that
                // asked to be told (mode 2031).
                if let Some(dark) = shade.now().filter(|&d| Some(d) != before) {
                    if mirror.terminal.dec_mode(2031) {
                        let report = format!("\x1b[?997;{}n", if dark { 1 } else { 2 });
                        let _ = send_input(&mut daemon, report.as_bytes());
                    }
                }
                let _ = mirror.terminal.act_as_terminal(facts);
            }
        }
    }
}

struct Failed(Option<Vec<u8>>);

/// What the mirror's program did since last asked, carried out as its
/// surface would: the answers to the program, through the daemon; what it
/// says of itself, to the app.
fn pass_on(mirror: &mut Mirror, daemon: &mut UnixStream, dir: &Path, background: &mut Option<[u8; 3]>) {
    let events = mirror.terminal.take_events();
    if !events.replies.is_empty() && send_input(daemon, &events.replies).is_err() {
        leave(dir);
    }
    if events.title {
        publish(dir, TITLE, mirror.terminal.title().as_bytes());
    }
    if events.pwd {
        publish(dir, PWD, mirror.terminal.pwd().as_bytes());
    }
    if let Some(text) = events.clipboard.last() {
        publish(dir, CLIPBOARD, text);
    }
    let now = mirror.terminal.background_colour();
    if now != *background {
        *background = now;
        if let Some([r, g, b]) = now {
            publish(dir, BACKGROUND, format!("{r:02x}{g:02x}{b:02x}\n").as_bytes());
        }
    }
}

/// The grid a client come for the pane asks for, as its first words say.
fn greet(mut conn: UnixStream) -> Option<(UnixStream, u16, u16)> {
    let _ = conn.set_nonblocking(false);
    let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));
    let mut hello = [0u8; 8];
    if conn.read_exact(&mut hello).is_err() || &hello[..4] != HELLO {
        return None;
    }
    Some((conn, u16::from_be_bytes([hello[4], hello[5]]), u16::from_be_bytes([hello[6], hello[7]])))
}

/// Give the tab to the client that asked: the whole terminal, fitted to its
/// grid, and the connection to the daemon, unread past the last frame read
/// here.
fn hand_over(
    mut conn: UnixStream, cols: u16, rows: u16, daemon: &UnixStream, mirror: &mut Mirror, keyboard: &Keyboard,
    then: &[u8], after: &[u8],
) -> Result<(), Failed> {
    let before = mirror.size;
    mirror.follow((cols, rows));
    let snapshot = mirror.terminal.handover_then(Some(keyboard), then);
    note(format_args!(
        "handing over at {cols}x{rows} (kept at {}x{}): {} bytes, {} rows, {} held",
        before.0, before.1, snapshot.len(), mirror.terminal.total_rows(), after.len()
    ));
    let mut header = HANDED.to_vec();
    header.extend_from_slice(&((snapshot.len() + after.len()) as u32).to_be_bytes());
    if send_with_fd(&conn, &header, daemon.as_raw_fd()).is_err() {
        return Err(Failed(Some(snapshot)));
    }
    // The connection is the other client's now: whatever happens to the
    // rest, nothing more is read from it here. After the terminal, what was
    // held from an image on, for the surface to draw as it came.
    let _ = conn.write_all(&snapshot).and_then(|_| conn.write_all(after));
    Ok(())
}

/// Stop keeping: the socket and the directory go with this process — the
/// files the app and the client put there, then the directory if that
/// leaves it empty, and nothing else.
fn leave(dir: &Path) -> ! {
    note(format_args!("leaving {}", dir.display()));
    clear_out(dir);
    std::process::exit(0)
}

fn clear_out(dir: &Path) {
    for name in [
        SOCKET, FLAG, FACTS, TITLE, PWD, CLIPBOARD, BACKGROUND, KEPT, UNKEEPABLE, TOOK, CLIPBOARD_REQUEST,
        CLIPBOARD_ANSWER, WAKE, SHOWING, ATTACH_FILE, APP_FILE,
    ] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let _ = std::fs::remove_dir(dir);
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn alive(pid: i32) -> bool {
    // Signal 0 asks only whether there is such a process to signal.
    let rc = unsafe { libc::kill(pid, 0) };
    rc == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Which of the two can be read without waiting, waiting at most `ms`.
fn readable(a: RawFd, b: Option<RawFd>, ms: i32) -> (bool, bool) {
    let mut fds = [
        libc::pollfd { fd: a, events: libc::POLLIN, revents: 0 },
        libc::pollfd { fd: b.unwrap_or(-1), events: libc::POLLIN, revents: 0 },
    ];
    let count = if b.is_some() { 2 } else { 1 };
    let rc = unsafe { libc::poll(fds.as_mut_ptr(), count as libc::nfds_t, ms) };
    if rc <= 0 {
        return (false, false);
    }
    let hit = |f: &libc::pollfd| f.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0;
    (hit(&fds[0]), count == 2 && hit(&fds[1]))
}

/// Wait until the daemon's socket can be read, or `wake` can — the latter
/// is the client's own surface going away — or `ms` have gone by.
pub fn wait(daemon: RawFd, wake: RawFd, ms: i32) -> (bool, bool) {
    readable(daemon, Some(wake), ms)
}

fn send_with_fd(sock: &UnixStream, data: &[u8], fd: RawFd) -> io::Result<()> {
    let mut iov = libc::iovec { iov_base: data.as_ptr() as *mut libc::c_void, iov_len: data.len() };
    let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) } as usize;
    let mut control = vec![0u8; space];
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
    msg.msg_controllen = space as _;
    unsafe {
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        if cmsg.is_null() {
            return Err(io::Error::other("no room for the connection"));
        }
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
        std::ptr::write_unaligned(libc::CMSG_DATA(cmsg) as *mut RawFd, fd);
    }
    let sent = unsafe { libc::sendmsg(sock.as_raw_fd(), &msg, 0) };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }
    let sent = sent as usize;
    if sent < data.len() {
        (&*sock).write_all(&data[sent..])?;
    }
    Ok(())
}

fn recv_with_fd(sock: &UnixStream, len: usize) -> io::Result<(Vec<u8>, Option<RawFd>)> {
    let mut buf = vec![0u8; len];
    let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut libc::c_void, iov_len: len };
    let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) } as usize;
    let mut control = vec![0u8; space];
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
    msg.msg_controllen = space as _;
    let got = unsafe { libc::recvmsg(sock.as_raw_fd(), &mut msg, 0) };
    if got <= 0 {
        return Err(if got == 0 { io::Error::from(io::ErrorKind::UnexpectedEof) } else { io::Error::last_os_error() });
    }
    let mut fd = None;
    unsafe {
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        if !cmsg.is_null() && (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
            let received = std::ptr::read_unaligned(libc::CMSG_DATA(cmsg) as *const RawFd);
            libc::fcntl(received, libc::F_SETFD, libc::FD_CLOEXEC);
            fd = Some(received);
        }
    }
    let got = got as usize;
    if got < len {
        (&*sock).read_exact(&mut buf[got..])?;
    }
    Ok((buf, fd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_attach_file_options_are_read() {
        let options = Options::parse(
            ["mirror=10000000", "grapheme=1", "blink=1", "take=/tmp/keep-attach/x", "app=123", "nonsense", "later=1"]
                .into_iter(),
        );
        assert_eq!(options.mirror, Some(10_000_000));
        assert!(options.grapheme);
        assert!(options.blink);
        assert_eq!(options.take.as_deref(), Some(Path::new("/tmp/keep-attach/x")));
        assert_eq!(options.app, Some(123));
        assert!(!options.ground_pending);
        assert_eq!(Options::parse(["take=relative", "mirror=0"].into_iter()), Options::default());
        let options = Options::parse(["ground=ffffff", "ground-pending=1"].into_iter());
        assert_eq!((options.ground, options.ground_pending), (Some([0xff; 3]), true));
    }

    #[test]
    fn the_facts_are_read() {
        let palette: Vec<String> = (0..256).map(|i| format!("{:02x}0000", i as u8)).collect();
        let body = format!(
            "foreground=ffffff\nbackground=282c34\ncursor=#ffffff\nscheme=light\ncell=16,34\n\
             xtversion=ghostty 1.3.2\nda=62;22;52/1;10;0\npalette={}\n",
            palette.join(",")
        );
        let facts = parse_facts(&body);
        assert_eq!(facts.background, Some([0x28, 0x2c, 0x34]));
        assert_eq!(facts.cursor, Some([0xff; 3]));
        assert_eq!(facts.dark, Some(false));
        assert_eq!(facts.cell, Some((16, 34)));
        assert_eq!(facts.xtversion.as_deref(), Some("ghostty 1.3.2"));
        assert_eq!(facts.palette.as_ref().map(|p| p[7]), Some([7, 0, 0]));
        let device = facts.device.expect("device");
        assert_eq!((device.conformance, device.features.as_slice()), (62, &[22u16, 52][..]));
        assert_eq!((device.device_type, device.firmware, device.rom, device.tertiary), (1, 10, 0, None));
        assert_eq!(parse_facts("da=62;22/1;10;0/00ab01ff\n").device.unwrap().tertiary, Some(0x00ab01ff));
    }

    /// A directory as the app makes one for a client, in a directory of the
    /// test's own, taken away with `done_with`.
    fn attach_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("keep-keeper-test-{}-{name}", std::process::id()))
            .join("keep-attach")
            .join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn done_with(dir: &Path) {
        if let Some(base) = dir.parent().and_then(Path::parent) {
            std::fs::remove_dir_all(base).ok();
        }
    }

    /// An image, even one whose introducer or whose action two writes split,
    /// is told to the app: a handover cannot carry it. A program asking
    /// whether images are spoken at all, or deleting one, leaves none.
    #[test]
    fn an_image_marks_the_surface_as_not_to_be_let_go_of() {
        let cases: [(&[&[u8]], bool); 8] = [
            (&[b"text \x1b_Ga=T;AAAA\x1b\\"], true),
            (&[b"text \x1b", b"_Ga=T;AAAA\x1b\\"], true),
            (&[b"text \x1b_", b"Gf=100;AAAA\x1b\\"], true),
            (&[b"text \x1b_Gi=31,s=1,v=1,", b"a=p,f=24;AAAA\x1b\\"], true),
            (&[b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\"], false),
            (&[b"\x1b_Gi=31,a=", b"q;AAAA\x1b\\"], false),
            (&[b"\x1b_Ga=d,d=A\x1b\\ more"], false),
            (&[b"\x1b_Ga=q;\x1b\\then \x1b_Ga=t;AAAA\x1b\\"], true),
        ];
        for (n, (chunks, image)) in cases.iter().enumerate() {
            let dir = attach_dir(&format!("image-{n}"));
            let options = Options { mirror: Some(1_000_000), ..Options::default() };
            let mut mirror = Mirror::new(20, 5, &options, &dir).unwrap();
            mirror.feed(b"before");
            assert!(!mirror.holds_images());
            for chunk in chunks.iter() {
                mirror.feed(chunk);
            }
            let what = chunks.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>();
            assert_eq!(mirror.holds_images(), *image, "{what:?}");
            assert_eq!(dir.join(UNKEEPABLE).exists(), *image, "{what:?}");
            done_with(&dir);
        }
    }

    /// A mirror, and so a keeper, only where the app put the client: a
    /// directory of its own inside `keep-attach`.
    #[test]
    fn a_client_keeps_only_in_a_directory_the_app_made() {
        let options = Options { mirror: Some(1_000_000), ..Options::default() };
        let mine = attach_dir("mine");
        assert!(Mirror::new(20, 5, &options, &mine).is_some());
        done_with(&mine);
        let elsewhere = std::env::temp_dir().join(format!("keep-not-attach-{}", std::process::id()));
        std::fs::create_dir_all(&elsewhere).unwrap();
        assert!(Mirror::new(20, 5, &options, &elsewhere).is_none());
        assert!(!is_attach_dir(Path::new("/home/somebody/repo")));
        assert!(is_attach_dir(Path::new("/var/folders/x/T/keep-attach/0E2B")));
        std::fs::remove_dir_all(&elsewhere).ok();
    }

    /// Leaving takes the files the app and the client put there, and the
    /// directory if nothing else is in it: never anything else.
    #[test]
    fn leaving_removes_only_what_keeping_put_there() {
        let dir = attach_dir("leave");
        for name in [FLAG, FACTS, TITLE, KEPT, SHOWING, ATTACH_FILE] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        std::fs::write(dir.join("somebody's"), "precious").unwrap();
        clear_out(&dir);
        assert!(dir.join("somebody's").exists(), "a file not of keeping");
        assert!(!dir.join(FLAG).exists() && !dir.join(ATTACH_FILE).exists());
        std::fs::remove_file(dir.join("somebody's")).unwrap();
        clear_out(&dir);
        assert!(!dir.exists(), "an empty directory goes");
        done_with(&dir);
    }

    /// Dark or light: as the surface said, until the app writes another
    /// scheme into the facts; then the app's.
    #[test]
    fn the_scheme_heard_gives_way_to_the_apps_once_it_changes() {
        let dir = attach_dir("shade");
        std::fs::write(dir.join(FACTS), "scheme=dark\n").unwrap();
        let mut shade = Shade { heard: Some(false), told: read_facts(&dir).dark };
        assert_eq!(shade.facts(&dir).dark, Some(false), "the surface's word");
        std::fs::write(dir.join(FACTS), "scheme=dark\nbackground=000000\n").unwrap();
        assert_eq!(shade.facts(&dir).dark, Some(false), "a change of colour alone");
        std::fs::write(dir.join(FACTS), "scheme=light\n").unwrap();
        assert_eq!(shade.facts(&dir).dark, Some(false), "now light");
        std::fs::write(dir.join(FACTS), "scheme=dark\n").unwrap();
        assert_eq!(shade.facts(&dir).dark, Some(true), "and dark again, as the app says");
        done_with(&dir);
    }

    /// The surface's word on dark and light is heard; the answers to the
    /// client's own questions go no further; the program's own pass through.
    #[test]
    fn the_scheme_is_heard_and_the_answers_owed_are_kept() {
        let scheme = Scheme::default();
        let mut held = Vec::new();
        assert_eq!(scheme.dark(), None);
        assert_eq!(scheme.ask(), b"\x1b[?996n");
        assert_eq!(scheme.filter(&mut held, b"ab\x1b[?997;2ncd"), b"abcd", "owed: taken out");
        assert_eq!(scheme.dark(), Some(false));
        assert_eq!(scheme.filter(&mut held, b"\x1b[?997;1n"), b"\x1b[?997;1n", "the program's: passed on");
        assert_eq!(scheme.dark(), Some(true));
        // Split after ESC [ ? 9: held and heard; split earlier: passed on.
        scheme.ask();
        assert_eq!(scheme.filter(&mut held, b"x\x1b[?99"), b"x");
        assert_eq!(scheme.filter(&mut held, b"7;2ny"), b"y");
        assert_eq!(scheme.dark(), Some(false));
        assert_eq!(scheme.filter(&mut held, b"\x1b"), b"\x1b", "an escape key is never held");
        assert_eq!(scheme.filter(&mut held, b"[A"), b"[A");
    }

    /// A program reading the clipboard is not waited on: each read is put
    /// to the app in turn, and answered as the app answers it, in the words
    /// a surface answers with; one left when the pane is taken is asked of
    /// the surface that takes it.
    #[test]
    fn reads_of_the_clipboard_are_answered_as_the_app_answers_them() {
        let dir = attach_dir("reads");
        let reads = Arc::new(Mutex::new(Reads::default()));
        let mut reader = clipboard_reader(dir.clone(), Arc::clone(&reads));
        assert!(matches!(reader(b'c'), ClipboardAnswer::Nothing), "not waited on");
        assert!(matches!(reader(b's'), ClipboardAnswer::Nothing));
        let first = std::fs::read_to_string(dir.join(CLIPBOARD_REQUEST)).unwrap();
        let (mut daemon, mut program) = UnixStream::pair().unwrap();
        program.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // An answer to another read is not this one's.
        std::fs::write(dir.join(CLIPBOARD_ANSWER), "someone-else\nnot this").unwrap();
        answer_reads(&reads, &dir, &mut daemon);
        assert_eq!(reads.lock().unwrap().queue.len(), 2, "unanswered yet");
        std::fs::write(dir.join(CLIPBOARD_ANSWER), format!("{first}pasted")).unwrap();
        answer_reads(&reads, &dir, &mut daemon);
        let answer = ClientMsg::read(&mut program).unwrap();
        assert_eq!(answer, Some(ClientMsg::Input(b"\x1b]52;c;cGFzdGVk\x1b\\".to_vec())));
        let second = std::fs::read_to_string(dir.join(CLIPBOARD_REQUEST)).unwrap();
        assert_ne!(second, first, "the next read put to the app");
        assert!(!dir.join(CLIPBOARD_ANSWER).exists(), "the answer taken");
        assert_eq!(reads.lock().unwrap().unanswered(), b"\x1b]52;s;?\x1b\\");
        // The person said no: answered empty, as a surface answers.
        std::fs::write(dir.join(CLIPBOARD_ANSWER), &second).unwrap();
        answer_reads(&reads, &dir, &mut daemon);
        assert_eq!(ClientMsg::read(&mut program).unwrap(), Some(ClientMsg::Input(b"\x1b]52;s;\x1b\\".to_vec())));
        assert!(reads.lock().unwrap().unanswered().is_empty());
        // Where the config denies it, nobody is asked.
        std::fs::remove_file(dir.join(CLIPBOARD_REQUEST)).unwrap();
        std::fs::write(dir.join(FACTS), "clipboard-read=deny\n").unwrap();
        assert!(matches!(reader(b'c'), ClipboardAnswer::Nothing));
        assert!(!dir.join(CLIPBOARD_REQUEST).exists());
        assert!(reads.lock().unwrap().queue.is_empty());
        done_with(&dir);
    }

    /// A mirror keeps none of the images its surface draws; standing in for
    /// the surface, it keeps them as the surface does, and answers a program
    /// asking whether they are spoken as the surface answers.
    #[test]
    fn a_mirror_keeps_images_only_once_it_stands_in() {
        let dir = attach_dir("images-kept");
        let options = Options { mirror: Some(1 << 20), ..Options::default() };
        let mut mirror = Mirror::new(80, 24, &options, &dir).expect("a mirror");
        let surface = Terminal::new(80, 24).unwrap().image_storage_limit();
        assert!(surface.unwrap_or(0) > 0, "a terminal keeps images: {surface:?}");
        assert_eq!(mirror.terminal.image_storage_limit(), Some(0), "the mirror of a surface keeps none");
        stand_in(&mut mirror, parse_facts(""), &dir, &Arc::new(Mutex::new(Reads::default())));
        assert_eq!(mirror.terminal.image_storage_limit(), surface, "standing in, as many as a terminal");
        mirror.feed(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\");
        assert_eq!(mirror.terminal.take_events().replies, b"\x1b_Gi=31;OK\x1b\\");
        done_with(&dir);
    }

    /// Standing in, a mirror answers a program asking for the cursor's
    /// shape (DECRQSS) with the surface's — the config's, a blinking bar
    /// here —, and a handover still says no shape where no program chose
    /// one: the surface taking over keeps its own.
    #[test]
    fn a_keeper_answers_with_the_surfaces_cursor_and_hands_over_none() {
        let dir = attach_dir("cursor-kept");
        let options = Options::parse(["mirror=1048576", "blink=1", "cursor=bar"].into_iter());
        assert_eq!(options.cursor, Some(CursorStyle::Bar));
        assert_eq!(Options::parse(["cursor=sideways"].into_iter()).cursor, None, "a word it does not know");
        let mut mirror = Mirror::new(80, 24, &options, &dir).expect("a mirror");
        stand_in(&mut mirror, parse_facts(""), &dir, &Arc::new(Mutex::new(Reads::default())));
        mirror.feed(b"\x1bP$q q\x1b\\");
        assert_eq!(String::from_utf8_lossy(&mirror.terminal.take_events().replies), "\x1bP1$r5 q\x1b\\");
        // And a program putting the cursor back to the default (CSI 0 q) has
        // the surface's: a bar, blinking as the config says.
        mirror.feed(b"\x1b[2 q\x1b[0 q\x1bP$q q\x1b\\");
        assert_eq!(String::from_utf8_lossy(&mirror.terminal.take_events().replies), "\x1bP1$r5 q\x1b\\", "after CSI 0 q");
        let handed = mirror.terminal.handover(None);
        assert!(!String::from_utf8_lossy(&handed).contains(" q"), "no shape said: {:?}", String::from_utf8_lossy(&handed));
        // One a program chose is said, as before.
        let mut chosen = Mirror::new(80, 24, &options, &dir).expect("a mirror");
        stand_in(&mut chosen, parse_facts(""), &dir, &Arc::new(Mutex::new(Reads::default())));
        chosen.feed(b"\x1b[4 q");
        assert!(chosen.terminal.handover(None).windows(5).any(|w| w == b"\x1b[4 q"));
        done_with(&dir);
    }

    /// The cursor's blinking a program set stays the program's when the
    /// keeper takes the surface's cursor — said again at once between
    /// sequences, and only once the stream is between them if it is in the
    /// middle of one, which it would otherwise end.
    #[test]
    fn a_programs_blinking_outlasts_the_keepers_cursor() {
        let dir = attach_dir("cursor-blink");
        let options = Options::parse(["mirror=1048576", "blink=1", "cursor=bar"].into_iter());
        let reads = Arc::new(Mutex::new(Reads::default()));
        let mut mirror = Mirror::new(80, 24, &options, &dir).expect("a mirror");
        mirror.feed(b"\x1b[?12l");
        stand_in(&mut mirror, parse_facts(""), &dir, &reads);
        assert!(!mirror.terminal.dec_mode(12), "blinking off, as the program left it");
        let mut cut = Mirror::new(80, 24, &options, &dir).expect("a mirror");
        cut.feed(b"\x1b[?12l\x1b]2;half a ti");
        stand_in(&mut cut, parse_facts(""), &dir, &reads);
        cut.feed(b"tle\x07");
        assert_eq!(cut.terminal.title(), "half a title", "the sequence it was in the middle of, whole");
        assert!(!cut.terminal.dec_mode(12), "and blinking off once it ended");
        done_with(&dir);
    }

    /// What a surface runs as, unless the app says otherwise.
    #[test]
    fn the_terminfo_entry_is_ghosttys_unless_said() {
        assert_eq!(parse_facts("").terminfo.as_deref(), Some("xterm-ghostty"));
        assert_eq!(parse_facts("terminfo=xterm-256color\n").terminfo.as_deref(), Some("xterm-256color"));
    }

    #[test]
    fn base64_as_osc_52_carries_it() {
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE=")] {
            assert_eq!(base64(plain.as_bytes()), coded.as_bytes(), "{plain:?}");
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xbf]), b"+/+/");
    }

    /// An answer bigger than the biggest frame the daemon takes goes in
    /// several.
    #[test]
    fn input_goes_in_frames_the_daemon_takes() {
        let (mut daemon, mut program) = UnixStream::pair().unwrap();
        let big = vec![b'x'; keep_proto::MAX_FRAME + 10];
        let writer = std::thread::spawn(move || send_input(&mut daemon, &big).unwrap());
        let mut got = 0;
        while got < keep_proto::MAX_FRAME + 10 {
            match ClientMsg::read(&mut program).unwrap() {
                Some(ClientMsg::Input(data)) => got += data.len(),
                other => panic!("{other:?}"),
            }
        }
        writer.join().unwrap();
        assert_eq!(got, keep_proto::MAX_FRAME + 10);
    }

    /// The connection goes across with the bytes, still connected.
    #[test]
    fn a_connection_is_handed_across() {
        let (left, right) = UnixStream::pair().unwrap();
        let (mut ours, mut theirs) = UnixStream::pair().unwrap();
        send_with_fd(&left, b"KEPT\0\0\0\x05", theirs.as_raw_fd()).unwrap();
        let (header, fd) = recv_with_fd(&right, 8).unwrap();
        assert_eq!(header, b"KEPT\0\0\0\x05");
        let mut received = unsafe { UnixStream::from_raw_fd(fd.expect("an fd")) };
        ours.write_all(b"hello").unwrap();
        let mut got = [0u8; 5];
        received.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"hello");
        theirs.write_all(b"x").unwrap();
    }
}

#[cfg(test)]
mod take_tests {
    use super::*;

    #[test]
    fn take_names_only_a_directory_the_app_made() {
        let parse = |line: &str| Options::parse([line].into_iter()).take;
        assert_eq!(parse("take=/tmp/keep-attach/abc"), Some(PathBuf::from("/tmp/keep-attach/abc")));
        assert_eq!(parse("take=/tmp/x"), None, "a folder somebody ran keep in");
        assert_eq!(parse("take=relative/keep-attach/abc"), None);
        assert_eq!(parse("take="), None);
    }
}
