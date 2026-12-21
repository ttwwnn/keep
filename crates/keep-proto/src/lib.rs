//! Wire protocol between the daemon and its clients.
//!
//! Frames are `[tag: u8][len: u32 be][payload]`. The encoding is hand-rolled
//! and deliberately dull: this runs on a local socket carrying keystrokes and
//! screen bytes, so the useful properties are a small dependency surface and
//! framing that cannot desynchronise, not extensibility.

use std::io::{self, IoSlice, Read, Write};

pub mod copia;
pub mod ground;
pub mod mark;
pub mod net;
pub mod pareamento;
pub mod registro;
pub mod senha;
#[cfg(windows)]
mod pipe;

/// Refuse absurd frames rather than trying to allocate them.
pub const MAX_FRAME: usize = 16 * 1024 * 1024;

/// Set in a tab's shell by a daemon that keeps the images drawn there and
/// gives them back to whoever attaches.
pub const IMAGES_ENV: &str = "KEEP_IMAGES";

/// The Keep's version (`build.rs`): the same for the client, the daemon and the apps of one build.
pub const VERSION: &str = env!("KEEP_VERSAO");

/// What `keep ponte` writes first, once it holds a connection to the daemon (docs/remoto.md): whatever comes before
/// it is the noise of the remote shell's startup files, whatever comes after it is the protocol. Read by the `keep`
/// client and by the Android app.
pub const MARCA_DA_PONTE: &[u8] = b"\0keep-ponte 1\n";

/// Written by `keep ponte --cede=<s>` before its mark when it settles the tab's size itself: the phone's size is told
/// while no window of the computer shows the tab, and the phone is told the grid to draw when it is another
/// ([`ServerMsg::Fit`]). The Android app then leaves that to it. One that does not know the option, or runs on a system other than macOS, does not write it, and the app
/// settles it as before.
pub const CEDE_DA_PONTE: &[u8] = b"\0keep-ponte cede\n";

/// The command line an ssh server gives the remote shell, which reads it as words: `<programa> <args>`, run by `sh`
/// (any login shell can start it), each word quoted for it, with `~/.local/bin` ahead in the PATH.
pub fn comando_remoto(programa: &str, args: &[&str]) -> String {
    let mut linha = String::from(r#"sh -c 'PATH="$HOME/.local/bin:$PATH"; export PATH; exec "$0" "$@"'"#);
    for palavra in std::iter::once(programa).chain(args.iter().copied()) {
        linha.push(' ');
        linha.push_str(&aspas(palavra));
    }
    linha
}

/// `s` as one word for a POSIX shell.
pub fn aspas(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_./:=@%+,-".contains(c)) {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

const T_LIST: u8 = 0x01;
const T_ATTACH: u8 = 0x02;
const T_NEW_TAB: u8 = 0x03;
const T_RESIZE: u8 = 0x05;
const T_KILL: u8 = 0x06;
const T_CLOSE_TAB: u8 = 0x07;
const T_PREVIEW: u8 = 0x08;
const T_SEARCH: u8 = 0x09;
const T_REARRANGE: u8 = 0x0a;
const T_PREVIEW_VT: u8 = 0x0b;
const T_MOVE_TAB: u8 = 0x0c;
// The same question as `T_LIST`, asked by a client that can read the two
// fields `TabInfo` grew. Renumbered rather than extended for the reason the
// blob tags below were: tab records sit back to back inside one payload with
// no length of their own, so a decoder that stops short of the new fields
// reads the next tab's id out of the middle of this one.
const T_LIST2: u8 = 0x0d;
// The same question again, from a client that wants to know which processes
// stand behind each tab and which daemon is answering — what the app needs to
// tell which conversation runs in which tab without guessing from timestamps.
const T_LIST3: u8 = 0x0e;
// The same question once more, from a client that also wants what each tab
// said about itself (`keep estado`, OSC 7501) and the exit code its shell
// last announced.
const T_LIST4: u8 = 0x0f;
const T_SET_STATE: u8 = 0x10;
// Closing that can be taken back, taking it back, and ending what is held
// (`ClientMsg::CloseLater`). Numbered apart from the run above, which other
// work extends one at a time.
const T_CLOSE_LATER: u8 = 0x21;
const T_REOPEN: u8 = 0x22;
const T_END_CLOSED: u8 = 0x23;
// Panes that float over their tab: the list that says so, and saying it
// (`ClientMsg::SetFloat`). Numbered apart again, for the same reason.
const T_LIST5: u8 = 0x31;
const T_SET_FLOAT: u8 = 0x32;
// Which Keep the daemon is (`ClientMsg::Version`), apart again.
const T_VERSION: u8 = 0x41;

const T_WORKSPACES: u8 = 0x81;
const T_ERROR: u8 = 0x84;
const T_OK: u8 = 0x85;
const T_ENDED: u8 = 0x86;
const T_ATTACHED: u8 = 0x87;
const T_TAB_CREATED: u8 = 0x88;
const T_PREVIEW_TEXT: u8 = 0x89;
// Renumbered when hits gained their history's length: a client that
// expects the field must not read a hit that predates it.
const T_SEARCH_HITS: u8 = 0x9a;
/// The answer to [`T_LIST2`], with `cwd` and `last_active` on every tab.
const T_WORKSPACES2: u8 = 0x9b;
/// The answer to [`T_LIST3`]: the daemon first, then the list with each tab's
/// shell and foreground process.
const T_WORKSPACES3: u8 = 0x9c;
/// The answer to [`T_LIST4`]: [`T_WORKSPACES3`] with the state and the exit
/// code of each tab.
const T_WORKSPACES4: u8 = 0x9d;
/// The answer to [`T_REOPEN`]: the workspace the tabs came back to, and their
/// ids there.
const T_REOPENED: u8 = 0xa1;
/// The answer to [`T_END_CLOSED`]: how many held groups ended.
const T_CLOSED_ENDED: u8 = 0xa2;
/// The answer to [`T_LIST5`]: [`T_WORKSPACES4`] with each pane's float.
const T_WORKSPACES5: u8 = 0xb1;
/// The answer to [`T_VERSION`].
const T_VERSION_TEXT: u8 = 0xc1;
/// [`ServerMsg::Fit`]: from the bridge of a phone's tab, never from the daemon.
const T_FIT: u8 = 0xd1;

// Blob frames carry their payload raw, with no length inside it — the frame
// header already has one. They were renumbered when that redundant length was
// dropped, and the numbers are the version gate: the daemon outlives every
// client, so a client built before the change will meet a daemon built after
// it. Reusing 0x04/0x82/0x83 would have had each side read the other's first
// four payload bytes as a length and desynchronise the stream silently.
// A tag nobody knows is refused at the frame, which is a clean failure.
const T_INPUT: u8 = 0x14;
const T_REPAINT: u8 = 0x92;
const T_OUTPUT: u8 = 0x93;

/// Ask for whichever tab the session lands on, rather than a specific one.
pub const TAB_ANY: u32 = 0;

/// Split placement for a new tab.
pub const SPLIT_NONE: u8 = 0;
pub const SPLIT_RIGHT: u8 = 1;
pub const SPLIT_DOWN: u8 = 2;

/// What a tab says it is doing ([`TabInfo::state`]): nothing said, stopped,
/// at work, waiting on someone, finished. Anything else read off the wire is
/// nothing said.
pub const STATE_NONE: u8 = 0;
pub const STATE_IDLE: u8 = 1;
pub const STATE_WORKING: u8 = 2;
pub const STATE_BLOCKED: u8 = 3;
pub const STATE_DONE: u8 = 4;
/// The longest state text kept, in characters. It is shown in a tooltip and
/// a list, not read as a document.
pub const STATE_TEXT_MAX: usize = 200;
/// [`TabInfo::exit_code`] when no exit has been announced.
pub const EXIT_UNKNOWN: i32 = i32::MIN;

/// How a pane sits ([`Float::mode`]): in its tab's split, floating over the
/// tab, or floating and put away as a capsule at the tab's foot.
pub const FLOAT_NONE: u8 = 0;
pub const FLOAT_SHOWN: u8 = 1;
pub const FLOAT_MINIMIZED: u8 = 2;
/// The whole of a tab's width or height in a [`Float`]'s frame: the frame is
/// a share of the tab, so it fits whatever window shows it.
pub const FLOAT_SCALE: u16 = 10_000;
/// The least a floating pane may be, in either direction, of the tab.
pub const FLOAT_MIN: u16 = 1_000;

/// A pane taken out of its tab's split to float over it, and where.
///
/// The pane keeps its place in the arrangement (`split_of`, `split_dir`): a
/// client draws the split as if the floating panes had closed, and putting
/// one back is putting it where it was. The frame is kept while the pane is
/// in the split too, so floating it again finds it where it last floated.
/// All zero is a pane that has never floated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Float {
    pub mode: u8,
    /// Left, top, width and height, in [`FLOAT_SCALE`]ths of the tab.
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl Float {
    /// Where a pane floats the first time: most of the tab, a little in from
    /// its top left, so the split behind it still shows at two edges.
    pub const FIRST: Float = Float { mode: FLOAT_SHOWN, x: 1_500, y: 1_200, w: 7_000, h: 7_200 };

    pub fn floats(&self) -> bool {
        self.mode != FLOAT_NONE
    }

    /// The frame made to fit the tab: at least [`FLOAT_MIN`] each way and
    /// wholly inside it. A mode nobody knows is no float. A frame never set
    /// (no size) stays unset in the split and floats at [`Float::FIRST`].
    pub fn fitted(self) -> Float {
        let mode = if matches!(self.mode, FLOAT_SHOWN | FLOAT_MINIMIZED) { self.mode } else { FLOAT_NONE };
        if self.w == 0 && self.h == 0 {
            return if mode == FLOAT_NONE { Float::default() } else { Float { mode, ..Float::FIRST } };
        }
        let w = self.w.clamp(FLOAT_MIN, FLOAT_SCALE);
        let h = self.h.clamp(FLOAT_MIN, FLOAT_SCALE);
        Float { mode, x: self.x.min(FLOAT_SCALE - w), y: self.y.min(FLOAT_SCALE - h), w, h }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientMsg {
    List,
    /// [`ClientMsg::List`] from a client that wants `cwd` and `last_active`
    /// too. A daemon that predates them answers "unknown client tag" and
    /// closes, which is the caller's cue to ask the old question instead.
    List2,
    /// [`ClientMsg::List2`] from a client that also wants the processes
    /// behind each tab and the daemon's identity. Refused by a daemon that
    /// predates it, like `List2` before it.
    List3,
    /// [`ClientMsg::List3`] with each tab's state and last exit code.
    List4,
    /// Attach to a tab. `tab` may be [`TAB_ANY`], meaning "the first live tab,
    /// creating one if the workspace has none". The workspace itself is
    /// created on demand.
    Attach { workspace: String, tab: u32, cols: u16, rows: u16 },
    /// `split_of` other than [`TAB_ANY`] makes this tab a pane of that tab,
    /// placed per `split_dir`. The arrangement lives in the daemon so a
    /// reattaching client rebuilds the same layout.
    NewTab {
        workspace: String,
        cwd: Option<String>,
        cols: u16,
        rows: u16,
        split_of: u32,
        split_dir: u8,
    },
    CloseTab { workspace: String, tab: u32 },
    /// The tab's screen as plain text. For showing what a tab is doing
    /// without attaching to it — the daemon already holds the grid, so this
    /// costs a snapshot rather than a client.
    Preview { workspace: String, tab: u32 },
    /// The same screen, as VT sequences rather than as text.
    ///
    /// For an embedder that draws the preview itself and wants it to look
    /// like the terminal it is a picture of. A daemon that predates this
    /// answers "unknown client tag", which is the caller's cue to ask for
    /// the plain one instead.
    PreviewVt { workspace: String, tab: u32 },
    /// Look for `query` in history. The daemon holds the text — including for
    /// tabs no client has ever opened — so it is the only place that can
    /// answer this once rather than once per client.
    ///
    /// An empty `workspace` searches everything; naming one with a tab scopes
    /// the search to that pane, which is the difference between "find it
    /// anywhere" and "find it here".
    Search { query: String, limit: u32, workspace: String, tab: u32 },
    /// Put panes somewhere else in the arrangement, all at once.
    ///
    /// The layout lives here rather than in the app so that it survives every
    /// client, which means moving a pane is something only the daemon can do.
    Rearrange { workspace: String, moves: Vec<PaneMove> },
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    /// End a whole workspace, tabs and all.
    Kill { workspace: String },
    /// Move a tab — panes and all — to another workspace. The shells behind
    /// it carry on untouched; only the filing changes. Answered with
    /// [`ServerMsg::TabCreated`] carrying the tab's id in its new home.
    MoveTab { workspace: String, tab: u32, to: String },
    /// Say what a tab is doing (`keep estado`): one of the `STATE_*` levels
    /// ([`STATE_NONE`] clears it) and a short text. The daemon keeps it
    /// cleaned of control characters and cut to [`STATE_TEXT_MAX`].
    SetState { workspace: String, tab: u32, level: u8, text: String },
    /// Close these tabs — a tab's root and its panes, or a lone pane — so that
    /// they can be taken back for a while ([`ClientMsg::Reopen`]): out of
    /// every list at once, their shells still running out of sight, until the
    /// daemon's hold runs out or their workspace is ended. [`ClientMsg::CloseTab`]
    /// stays the close that cannot be undone. A daemon that predates this
    /// drops the connection on it, the caller's cue to close for good instead.
    CloseLater { workspace: String, tabs: Vec<u32> },
    /// Bring back the tabs closed last that are still held, where they were.
    /// Answered with [`ServerMsg::Reopened`], or an error when none is held.
    Reopen,
    /// End held tabs now: the groups holding any of `tabs` in `workspace`,
    /// every one of `workspace` when `tabs` is empty, and every one held when
    /// `workspace` is empty too. Answered with [`ServerMsg::ClosedEnded`].
    EndClosed { workspace: String, tabs: Vec<u32> },
    /// [`ClientMsg::List4`] with each pane's [`Float`].
    List5,
    /// Float a pane over its tab, put it away as a capsule, move it, or put
    /// it back in the split ([`FLOAT_NONE`]). Refused for the last pane of a
    /// tab left in its split: something has to be under what floats.
    /// Answered with [`ServerMsg::Ok`]. A daemon that predates it drops the
    /// connection, the caller's cue that there is nothing to float with.
    SetFloat { workspace: String, tab: u32, float: Float },
    /// Which Keep this daemon is, answered with [`ServerMsg::Version`]. A
    /// daemon that predates the question drops the connection on it.
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabInfo {
    pub id: u32,
    pub cols: u16,
    pub rows: u16,
    pub clients: u32,
    pub finished: bool,
    /// What the program inside called itself (OSC 0/2). Empty when it has not
    /// said, which is why callers need a fallback label.
    pub title: String,
    /// A command is running, as opposed to a shell waiting at its prompt.
    pub busy: bool,
    /// The tab this one is a pane of, or [`TAB_ANY`] for a standalone tab.
    pub split_of: u32,
    pub split_dir: u8,
    /// Where the tab's foreground process is working: the command's directory
    /// while one runs, the shell's at a prompt. Empty when it could not be
    /// read — a process that exited between the two calls, or one owned by
    /// another user. Only travels on [`T_WORKSPACES2`].
    pub cwd: String,
    /// When a byte last went either way through the tab, in unix
    /// milliseconds. Zero means unknown, which is what a client reading a
    /// [`T_WORKSPACES`] frame gets.
    pub last_active: u64,
    /// What is holding the terminal: the running command's name, or the
    /// shell's at a prompt. Empty when it could not be read.
    ///
    /// A title says what a program calls itself, which it may not do, and
    /// which several tabs may say identically. This says what it *is*.
    pub command: String,
    /// The tab's shell, and whoever holds the terminal now (the shell itself
    /// at a prompt). Zero when unknown — always, on the older answers.
    pub shell_pid: u32,
    pub pid: u32,
    /// What the tab said it is doing: a `STATE_*` level, its text, and when
    /// it said it (unix milliseconds). Only travels on [`T_WORKSPACES4`].
    pub state: u8,
    pub state_text: String,
    pub state_since: u64,
    /// The exit code its shell last announced (OSC 133;D), or the shell's
    /// own once the tab has finished; [`EXIT_UNKNOWN`] when neither. `exits`
    /// counts the announcements, so a waiter can tell a new one from the last.
    pub exit_code: i32,
    pub exits: u32,
    /// Whether the pane floats over its tab, and where. Only travels on
    /// [`T_WORKSPACES5`].
    pub float: Float,
}

impl Default for TabInfo {
    fn default() -> Self {
        TabInfo {
            id: 0,
            cols: 0,
            rows: 0,
            clients: 0,
            finished: false,
            title: String::new(),
            busy: false,
            split_of: TAB_ANY,
            split_dir: SPLIT_NONE,
            cwd: String::new(),
            last_active: 0,
            command: String::new(),
            shell_pid: 0,
            pid: 0,
            state: STATE_NONE,
            state_text: String::new(),
            state_since: 0,
            // Zero would say "exited cleanly", which nobody said.
            exit_code: EXIT_UNKNOWN,
            exits: 0,
            float: Float::default(),
        }
    }
}

/// A tab's state text as it may be kept and shown: written by whatever runs
/// in the tab, so trusted for nothing. Control characters (C0, C1) go, and
/// so do the invisible ones that reorder or hide text (bidi overrides, zero
/// widths), whitespace runs become one space, and it is cut to
/// [`STATE_TEXT_MAX`] characters.
pub fn clean_state_text(text: &str) -> String {
    let hidden = |c: char| {
        matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let kept: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|&c| !hidden(c)).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(STATE_TEXT_MAX).collect()
}

/// Which daemon answered: its process and when it started, in unix
/// milliseconds. A tab id means something only within one daemon's life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DaemonInfo {
    pub pid: u32,
    pub started_ms: u64,
}

/// One line of history that matched, where it lives, and enough around it to
/// recognise the place without going there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub workspace: String,
    pub tab: u32,
    /// Line number within that tab's history, counting from its oldest.
    pub line: u32,
    /// How many lines that history holds, so a client can turn `line` into a
    /// distance from the newest line. The old end of a history is where two
    /// terminals disagree — one trims what the other still has — so the end
    /// they share is the only sound thing to count from.
    pub total: u32,
    pub text: String,
    /// Where the match sits inside `text`, in bytes, so the caller can mark
    /// exactly what matched rather than guessing by searching again.
    pub match_start: u32,
    pub match_len: u32,
    /// The lines immediately before and after, oldest first.
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// Where one pane should end up: the tab it hangs off (0 = a tab of its own)
/// and how it sits against it. The unit of rearranging, plural because a
/// rearrangement that lands halfway is a layout nobody asked for — dropping a
/// pane to the left of another moves both, and either both land or neither
/// does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneMove {
    pub tab: u32,
    pub split_of: u32,
    pub split_dir: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInfo {
    pub name: String,
    pub tabs: Vec<TabInfo>,
}

impl WorkspaceInfo {
    pub fn clients(&self) -> u32 {
        self.tabs.iter().map(|t| t.clients).sum()
    }

    /// Whether any tab is running something.
    pub fn busy(&self) -> bool {
        self.tabs.iter().any(|t| t.busy && !t.finished)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerMsg {
    Workspaces(Vec<WorkspaceInfo>),
    /// The same list with each tab's `cwd` and `last_active` included. Sent
    /// only in answer to [`ClientMsg::List2`], so a client that cannot read
    /// them never meets one.
    Workspaces2(Vec<WorkspaceInfo>),
    /// The answer to [`ClientMsg::List3`].
    Workspaces3(DaemonInfo, Vec<WorkspaceInfo>),
    /// The answer to [`ClientMsg::List4`].
    Workspaces4(DaemonInfo, Vec<WorkspaceInfo>),
    /// The answer to [`ClientMsg::List5`].
    Workspaces5(DaemonInfo, Vec<WorkspaceInfo>),
    /// Which tab the attach landed on. Sent before the repaint, because a
    /// client that asked for [`TAB_ANY`] does not know yet.
    Attached { tab: u32 },
    TabCreated { tab: u32 },
    /// The screen as it stood at attach time.
    Repaint(Vec<u8>),
    Output(Vec<u8>),
    Error(String),
    Ok,
    /// The tab's child exited.
    Ended,
    /// The screen a [`ClientMsg::Preview`] asked for. Empty when the tab is
    /// gone, which the caller shows as nothing rather than as an error.
    PreviewText(String),
    SearchHits(Vec<SearchHit>),
    /// The tabs a [`ClientMsg::Reopen`] brought back: their workspace, and
    /// their ids there — the root first, as they were closed.
    Reopened { workspace: String, tabs: Vec<u32> },
    /// How many held groups a [`ClientMsg::EndClosed`] ended.
    ClosedEnded(u32),
    /// The daemon's [`VERSION`].
    Version(String),
    /// The grid the tab is on when it is not the one this viewer asked for: what to draw from here on, or 0×0 for its
    /// own. Said by `keep ponte --cede` ([`CEDE_DA_PONTE`]) before the repaint drawn on it; no daemon says it.
    Fit { cols: u16, rows: u16 },
}

// ---------------------------------------------------------------- encoding

struct Buf(Vec<u8>);

impl Buf {
    fn new() -> Self {
        Self(Vec::new())
    }
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v);
    }
    fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.0.push(v as u8);
    }
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.0.len() < n {
            return Err(bad("truncated frame"));
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn bytes(&mut self) -> io::Result<Vec<u8>> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
    fn str(&mut self) -> io::Result<String> {
        String::from_utf8(self.bytes()?).map_err(|_| bad("invalid utf-8"))
    }
    fn bool(&mut self) -> io::Result<bool> {
        Ok(self.u8()? != 0)
    }
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// The workspace list, in one of its two layouts.
///
/// Written once rather than twice: the layouts differ by two fields at the
/// tail of each tab record, and two copies of this loop would be two places
/// for the next field to be added to only one of.
/// How much a workspace list says: 1 the original fields, 2 with `cwd`,
/// `last_active` and `command`, 3 with the processes as well.
fn write_workspaces(b: &mut Buf, list: &[WorkspaceInfo], level: u8) {
    b.u32(list.len() as u32);
    for s in list {
        b.str(&s.name);
        b.u32(s.tabs.len() as u32);
        for t in &s.tabs {
            b.u32(t.id);
            b.u16(t.cols);
            b.u16(t.rows);
            b.u32(t.clients);
            b.bool(t.finished);
            b.str(&t.title);
            b.bool(t.busy);
            b.u32(t.split_of);
            b.u8(t.split_dir);
            if level >= 2 {
                b.str(&t.cwd);
                b.u64(t.last_active);
                b.str(&t.command);
            }
            if level >= 3 {
                b.u32(t.shell_pid);
                b.u32(t.pid);
            }
            if level >= 4 {
                b.u8(t.state);
                b.str(&t.state_text);
                b.u64(t.state_since);
                b.u32(t.exit_code as u32);
                b.u32(t.exits);
            }
            if level >= 5 {
                write_float(b, &t.float);
            }
        }
    }
}

fn read_workspaces(c: &mut Cursor, level: u8) -> io::Result<Vec<WorkspaceInfo>> {
    let n = c.u32()? as usize;
    let mut list = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        let name = c.str()?;
        let tab_count = c.u32()? as usize;
        let mut tabs = Vec::with_capacity(tab_count.min(1024));
        for _ in 0..tab_count {
            let mut tab = TabInfo {
                id: c.u32()?,
                cols: c.u16()?,
                rows: c.u16()?,
                clients: c.u32()?,
                finished: c.bool()?,
                title: c.str()?,
                busy: c.bool()?,
                split_of: c.u32()?,
                split_dir: c.u8()?,
                ..TabInfo::default()
            };
            if level >= 2 {
                tab.cwd = c.str()?;
                tab.last_active = c.u64()?;
                tab.command = c.str()?;
            }
            if level >= 3 {
                tab.shell_pid = c.u32()?;
                tab.pid = c.u32()?;
            }
            if level >= 4 {
                tab.state = c.u8()?;
                tab.state_text = c.str()?;
                tab.state_since = c.u64()?;
                tab.exit_code = c.u32()? as i32;
                tab.exits = c.u32()?;
            }
            if level >= 5 {
                tab.float = read_float(c)?;
            }
            tabs.push(tab);
        }
        list.push(WorkspaceInfo { name, tabs });
    }
    Ok(list)
}

fn write_float(b: &mut Buf, f: &Float) {
    b.u8(f.mode);
    b.u16(f.x);
    b.u16(f.y);
    b.u16(f.w);
    b.u16(f.h);
}

fn read_float(c: &mut Cursor) -> io::Result<Float> {
    Ok(Float { mode: c.u8()?, x: c.u16()?, y: c.u16()?, w: c.u16()?, h: c.u16()? })
}

/// A list of tab ids: the count, then each.
fn write_ids(b: &mut Buf, ids: &[u32]) {
    b.u32(ids.len() as u32);
    for id in ids {
        b.u32(*id);
    }
}

fn read_ids(c: &mut Cursor) -> io::Result<Vec<u32>> {
    let n = c.u32()? as usize;
    // Never more than the frame can hold: a count is a claim, the bytes are the proof.
    let mut ids = Vec::with_capacity(n.min(c.0.len() / 4));
    for _ in 0..n {
        ids.push(c.u32()?);
    }
    Ok(ids)
}

fn write_frame(w: &mut impl Write, tag: u8, payload: &[u8]) -> io::Result<()> {
    let mut head = [0u8; 5];
    head[0] = tag;
    head[1..].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    if payload.is_empty() {
        w.write_all(&head)?;
        return w.flush();
    }
    // Header and payload leave in one syscall. Two `write_all`s would double
    // the syscall count on the path that carries every byte of terminal
    // output. A vectored write may still go short, so finish it by hand
    // rather than assuming it wrote everything.
    let total = head.len() + payload.len();
    let mut done = 0usize;
    while done < total {
        let result = if done < head.len() {
            w.write_vectored(&[IoSlice::new(&head[done..]), IoSlice::new(payload)])
        } else {
            w.write(&payload[done - head.len()..])
        };
        match result {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => done += n,
            // `write_all` retries this and we replaced it, so retry it here
            // too: a signal arriving mid-write must not tear the connection
            // down.
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    w.flush()
}

/// Read one frame. `Ok(None)` means the peer closed cleanly between frames.
fn read_frame(r: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0u8; 5];
    match r.read_exact(&mut head) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_be_bytes(head[1..].try_into().unwrap()) as usize;
    if len > MAX_FRAME {
        return Err(bad("frame too large"));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    Ok(Some((head[0], payload)))
}

impl ClientMsg {
    /// Write an input frame straight from borrowed bytes.
    ///
    /// Equivalent to writing [`ClientMsg::Input`], without owning the bytes to
    /// do it — which on a paste means not copying the whole clipboard first.
    pub fn write_input(w: &mut impl Write, data: &[u8]) -> io::Result<()> {
        write_frame(w, T_INPUT, data)
    }

    pub fn write(&self, w: &mut impl Write) -> io::Result<()> {
        let mut b = Buf::new();
        let tag = match self {
            ClientMsg::List => T_LIST,
            ClientMsg::List2 => T_LIST2,
            ClientMsg::List3 => T_LIST3,
            ClientMsg::List4 => T_LIST4,
            ClientMsg::Attach { workspace, tab, cols, rows } => {
                b.str(workspace);
                b.u32(*tab);
                b.u16(*cols);
                b.u16(*rows);
                T_ATTACH
            }
            ClientMsg::NewTab { workspace, cwd, cols, rows, split_of, split_dir } => {
                b.str(workspace);
                b.str(cwd.as_deref().unwrap_or(""));
                b.u16(*cols);
                b.u16(*rows);
                b.u32(*split_of);
                b.0.push(*split_dir);
                T_NEW_TAB
            }
            ClientMsg::CloseTab { workspace, tab } => {
                b.str(workspace);
                b.u32(*tab);
                T_CLOSE_TAB
            }
            ClientMsg::Preview { workspace, tab } => {
                b.str(workspace);
                b.u32(*tab);
                T_PREVIEW
            }
            ClientMsg::PreviewVt { workspace, tab } => {
                b.str(workspace);
                b.u32(*tab);
                T_PREVIEW_VT
            }
            ClientMsg::Search { query, limit, workspace, tab } => {
                b.str(query);
                b.u32(*limit);
                b.str(workspace);
                b.u32(*tab);
                T_SEARCH
            }
            // The frame header already carries the length, so a blob payload
            // goes straight out instead of through `Buf`. That spare copy
            // would otherwise land on every byte typed or pasted.
            ClientMsg::Input(data) => return write_frame(w, T_INPUT, data),
            ClientMsg::Rearrange { workspace, moves } => {
                b.str(workspace);
                b.u32(moves.len() as u32);
                for m in moves {
                    b.u32(m.tab);
                    b.u32(m.split_of);
                    b.u8(m.split_dir);
                }
                T_REARRANGE
            }
            ClientMsg::Resize { cols, rows } => {
                b.u16(*cols);
                b.u16(*rows);
                T_RESIZE
            }
            ClientMsg::Kill { workspace } => {
                b.str(workspace);
                T_KILL
            }
            ClientMsg::MoveTab { workspace, tab, to } => {
                b.str(workspace);
                b.u32(*tab);
                b.str(to);
                T_MOVE_TAB
            }
            ClientMsg::SetState { workspace, tab, level, text } => {
                b.str(workspace);
                b.u32(*tab);
                b.u8(*level);
                b.str(text);
                T_SET_STATE
            }
            ClientMsg::CloseLater { workspace, tabs } => {
                b.str(workspace);
                write_ids(&mut b, tabs);
                T_CLOSE_LATER
            }
            ClientMsg::Reopen => T_REOPEN,
            ClientMsg::EndClosed { workspace, tabs } => {
                b.str(workspace);
                write_ids(&mut b, tabs);
                T_END_CLOSED
            }
            ClientMsg::List5 => T_LIST5,
            ClientMsg::SetFloat { workspace, tab, float } => {
                b.str(workspace);
                b.u32(*tab);
                write_float(&mut b, float);
                T_SET_FLOAT
            }
            ClientMsg::Version => T_VERSION,
        };
        write_frame(w, tag, &b.0)
    }

    pub fn read(r: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((tag, payload)) = read_frame(r)? else { return Ok(None) };
        // A blob payload *is* the frame, so move the buffer rather than
        // copying it out of itself.
        if tag == T_INPUT {
            return Ok(Some(ClientMsg::Input(payload)));
        }
        let mut c = Cursor(&payload);
        let msg = match tag {
            T_LIST => ClientMsg::List,
            T_LIST2 => ClientMsg::List2,
            T_LIST3 => ClientMsg::List3,
            T_LIST4 => ClientMsg::List4,
            T_ATTACH => ClientMsg::Attach {
                workspace: c.str()?,
                tab: c.u32()?,
                cols: c.u16()?,
                rows: c.u16()?,
            },
            T_NEW_TAB => {
                let workspace = c.str()?;
                let cwd = c.str()?;
                ClientMsg::NewTab {
                    workspace,
                    cwd: if cwd.is_empty() { None } else { Some(cwd) },
                    cols: c.u16()?,
                    rows: c.u16()?,
                    split_of: c.u32()?,
                    split_dir: c.u8()?,
                }
            }
            T_CLOSE_TAB => ClientMsg::CloseTab { workspace: c.str()?, tab: c.u32()? },
            T_PREVIEW => ClientMsg::Preview { workspace: c.str()?, tab: c.u32()? },
            T_PREVIEW_VT => ClientMsg::PreviewVt { workspace: c.str()?, tab: c.u32()? },
            T_MOVE_TAB => {
                ClientMsg::MoveTab { workspace: c.str()?, tab: c.u32()?, to: c.str()? }
            }
            T_SEARCH => ClientMsg::Search {
                query: c.str()?,
                limit: c.u32()?,
                workspace: c.str()?,
                tab: c.u32()?,
            },
            T_REARRANGE => {
                let workspace = c.str()?;
                let count = c.u32()?;
                let mut moves = Vec::with_capacity((count as usize).min(4096));
                for _ in 0..count {
                    moves.push(PaneMove {
                        tab: c.u32()?,
                        split_of: c.u32()?,
                        split_dir: c.u8()?,
                    });
                }
                ClientMsg::Rearrange { workspace, moves }
            }
            T_RESIZE => ClientMsg::Resize { cols: c.u16()?, rows: c.u16()? },
            T_KILL => ClientMsg::Kill { workspace: c.str()? },
            T_SET_STATE => ClientMsg::SetState {
                workspace: c.str()?,
                tab: c.u32()?,
                level: c.u8()?,
                text: c.str()?,
            },
            T_CLOSE_LATER => ClientMsg::CloseLater { workspace: c.str()?, tabs: read_ids(&mut c)? },
            T_REOPEN => ClientMsg::Reopen,
            T_END_CLOSED => ClientMsg::EndClosed { workspace: c.str()?, tabs: read_ids(&mut c)? },
            T_LIST5 => ClientMsg::List5,
            T_SET_FLOAT => ClientMsg::SetFloat { workspace: c.str()?, tab: c.u32()?, float: read_float(&mut c)? },
            T_VERSION => ClientMsg::Version,
            _ => return Err(bad("unknown client tag")),
        };
        Ok(Some(msg))
    }
}

impl ServerMsg {
    /// Write an output frame straight from borrowed bytes.
    ///
    /// The daemon hands one chunk to every client watching a tab, all sharing
    /// the same allocation. Building a [`ServerMsg::Output`] to write it would
    /// undo that by copying the chunk once per client — which is the cost the
    /// sharing exists to avoid.
    pub fn write_output(w: &mut impl Write, data: &[u8]) -> io::Result<()> {
        write_frame(w, T_OUTPUT, data)
    }

    pub fn write(&self, w: &mut impl Write) -> io::Result<()> {
        let mut b = Buf::new();
        let tag = match self {
            ServerMsg::Workspaces(list) => {
                write_workspaces(&mut b, list, 1);
                T_WORKSPACES
            }
            ServerMsg::Workspaces2(list) => {
                write_workspaces(&mut b, list, 2);
                T_WORKSPACES2
            }
            ServerMsg::Workspaces3(daemon, list) => {
                b.u32(daemon.pid);
                b.u64(daemon.started_ms);
                write_workspaces(&mut b, list, 3);
                T_WORKSPACES3
            }
            ServerMsg::Workspaces4(daemon, list) => {
                b.u32(daemon.pid);
                b.u64(daemon.started_ms);
                write_workspaces(&mut b, list, 4);
                T_WORKSPACES4
            }
            ServerMsg::Workspaces5(daemon, list) => {
                b.u32(daemon.pid);
                b.u64(daemon.started_ms);
                write_workspaces(&mut b, list, 5);
                T_WORKSPACES5
            }
            ServerMsg::Attached { tab } => {
                b.u32(*tab);
                T_ATTACHED
            }
            ServerMsg::TabCreated { tab } => {
                b.u32(*tab);
                T_TAB_CREATED
            }
            // As with `ClientMsg::Input`: the frame is the payload, and this
            // is the path every byte the terminal produces travels down.
            ServerMsg::Repaint(data) => return write_frame(w, T_REPAINT, data),
            ServerMsg::Output(data) => return write_frame(w, T_OUTPUT, data),
            ServerMsg::Error(msg) => {
                b.str(msg);
                T_ERROR
            }
            ServerMsg::PreviewText(text) => {
                b.str(text);
                T_PREVIEW_TEXT
            }
            ServerMsg::SearchHits(hits) => {
                b.u32(hits.len() as u32);
                for hit in hits {
                    b.str(&hit.workspace);
                    b.u32(hit.tab);
                    b.u32(hit.line);
                    b.u32(hit.total);
                    b.str(&hit.text);
                    b.u32(hit.match_start);
                    b.u32(hit.match_len);
                    b.u32(hit.before.len() as u32);
                    for line in &hit.before {
                        b.str(line);
                    }
                    b.u32(hit.after.len() as u32);
                    for line in &hit.after {
                        b.str(line);
                    }
                }
                T_SEARCH_HITS
            }
            ServerMsg::Ok => T_OK,
            ServerMsg::Ended => T_ENDED,
            ServerMsg::Reopened { workspace, tabs } => {
                b.str(workspace);
                write_ids(&mut b, tabs);
                T_REOPENED
            }
            ServerMsg::ClosedEnded(count) => {
                b.u32(*count);
                T_CLOSED_ENDED
            }
            ServerMsg::Version(version) => {
                b.str(version);
                T_VERSION_TEXT
            }
            ServerMsg::Fit { cols, rows } => {
                b.u16(*cols);
                b.u16(*rows);
                T_FIT
            }
        };
        write_frame(w, tag, &b.0)
    }

    pub fn read(r: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((tag, payload)) = read_frame(r)? else { return Ok(None) };
        if tag == T_OUTPUT {
            return Ok(Some(ServerMsg::Output(payload)));
        }
        if tag == T_REPAINT {
            return Ok(Some(ServerMsg::Repaint(payload)));
        }
        let mut c = Cursor(&payload);
        let msg = match tag {
            T_WORKSPACES => ServerMsg::Workspaces(read_workspaces(&mut c, 1)?),
            T_WORKSPACES2 => ServerMsg::Workspaces2(read_workspaces(&mut c, 2)?),
            T_WORKSPACES3 => {
                let daemon = DaemonInfo { pid: c.u32()?, started_ms: c.u64()? };
                ServerMsg::Workspaces3(daemon, read_workspaces(&mut c, 3)?)
            }
            T_WORKSPACES4 => {
                let daemon = DaemonInfo { pid: c.u32()?, started_ms: c.u64()? };
                ServerMsg::Workspaces4(daemon, read_workspaces(&mut c, 4)?)
            }
            T_WORKSPACES5 => {
                let daemon = DaemonInfo { pid: c.u32()?, started_ms: c.u64()? };
                ServerMsg::Workspaces5(daemon, read_workspaces(&mut c, 5)?)
            }
            T_ATTACHED => ServerMsg::Attached { tab: c.u32()? },
            T_TAB_CREATED => ServerMsg::TabCreated { tab: c.u32()? },
            T_ERROR => ServerMsg::Error(c.str()?),
            T_PREVIEW_TEXT => ServerMsg::PreviewText(c.str()?),
            T_SEARCH_HITS => {
                let n = c.u32()? as usize;
                let mut hits = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    let workspace = c.str()?;
                    let tab = c.u32()?;
                    let line = c.u32()?;
                    let total = c.u32()?;
                    let text = c.str()?;
                    let match_start = c.u32()?;
                    let match_len = c.u32()?;
                    let mut before = Vec::new();
                    for _ in 0..c.u32()? {
                        before.push(c.str()?);
                    }
                    let mut after = Vec::new();
                    for _ in 0..c.u32()? {
                        after.push(c.str()?);
                    }
                    hits.push(SearchHit {
                        workspace, tab, line, total, text, match_start, match_len, before, after,
                    });
                }
                ServerMsg::SearchHits(hits)
            }
            T_OK => ServerMsg::Ok,
            T_ENDED => ServerMsg::Ended,
            T_REOPENED => ServerMsg::Reopened { workspace: c.str()?, tabs: read_ids(&mut c)? },
            T_CLOSED_ENDED => ServerMsg::ClosedEnded(c.u32()?),
            T_VERSION_TEXT => ServerMsg::Version(c.str()?),
            T_FIT => ServerMsg::Fit { cols: c.u16()?, rows: c.u16()? },
            _ => return Err(bad("unknown server tag")),
        };
        Ok(Some(msg))
    }
}

/// Where the daemon listens. Honours `KEEP_SOCKET` so tests never collide
/// with a real daemon the developer is running.
pub fn socket_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("KEEP_SOCKET") {
        // On Windows the address is a pipe name, and anything else given
        // here is folded into one; see `pipe::name_for`.
        #[cfg(windows)]
        return pipe::name_for(std::path::Path::new(&p));
        #[cfg(not(windows))]
        return p.into();
    }
    default_socket_path()
}

/// Where `keep host servir <nome>` answers for a named host (docs/remoto.md): the daemon of that computer, through
/// ssh, as if it were this one's. Beside ssh's shared connections, in the user's own folder (`/tmp/keep-ssh-<uid>`,
/// 0700), on unix — the Mac app reckons the same path; a pipe of the user's on Windows.
pub fn host_address(nome: &str) -> std::path::PathBuf {
    #[cfg(windows)]
    return pipe::name_for(std::path::Path::new(&format!(
        "keep-host-{}-{nome}",
        std::env::var("USERNAME").unwrap_or_default()
    )));
    #[cfg(not(windows))]
    std::path::PathBuf::from(format!("/tmp/keep-ssh-{}/host-{nome}.sock", unsafe { libc::geteuid() }))
}

/// A named pipe rather than a file: see `net`. The name carries the user's
/// SID for the same reason the socket elsewhere carries their name.
#[cfg(windows)]
pub fn default_socket_path() -> std::path::PathBuf {
    pipe::default_name()
}

/// Where the daemon listens when `KEEP_SOCKET` does not say: the one the apps show.
#[cfg(not(windows))]
pub fn default_socket_path() -> std::path::PathBuf {
    // Keyed by user so two accounts on one machine never share a socket.
    // $UID is not exported by most shells, so use the name instead.
    let who = std::env::var("USER").unwrap_or_else(|_| "default".into());
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty());
    socket_in(runtime.as_deref().map(std::path::Path::new), temp_dir().as_deref(), &who, cfg!(target_os = "linux"))
}

/// Where the socket goes, given the runtime folder of the login, the temporary folder and the user's name.
///
/// `runtime_goes` where a logout takes the runtime folder: on Linux systemd removes it (`/run/user/<uid>`) with
/// everything in it when the user's last login ends, and a server reached by ssh ends a login every time it is left
/// — the daemon would go on running with nobody able to reach it, and the next client would start another
/// (docs/remoto.md). There the socket goes in the temporary folder, and a daemon from before, whose socket is still
/// in the runtime folder, is found there for as long as it is. Elsewhere (macOS, where the app reckons the same way)
/// the runtime folder, when there is one, comes first.
#[cfg(not(windows))]
fn socket_in(
    runtime: Option<&std::path::Path>,
    temp: Option<&std::path::Path>,
    who: &str,
    runtime_goes: bool,
) -> std::path::PathBuf {
    let name = format!("keep-{who}.sock");
    let runtime = runtime.filter(|dir| !runtime_goes || dir.join(&name).exists());
    runtime.or(temp).unwrap_or(std::path::Path::new("/tmp")).join(name)
}

/// TMPDIR or, on macOS, the user's own temporary folder (`/var/folders/…/T`, the one launchd gives the apps as
/// TMPDIR and a login by ssh may not have): a Mac reached by ssh answers with the daemon its own app talks to.
#[cfg(not(windows))]
fn temp_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("TMPDIR").filter(|d| !d.is_empty()).map(Into::into).or_else(user_temp_dir)
}

#[cfg(target_os = "macos")]
fn user_temp_dir() -> Option<std::path::PathBuf> {
    let mut buf = vec![0u8; 1024];
    // SAFETY: the buffer is valid for its length, and confstr writes no more than that, NUL included.
    let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buf.as_mut_ptr().cast(), buf.len()) };
    if n <= 1 || n > buf.len() {
        return None;
    }
    buf.truncate(n - 1);
    Some(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(buf).into())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn user_temp_dir() -> Option<std::path::PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip_client(msg: ClientMsg) {
        let mut buf = Vec::new();
        msg.write(&mut buf).unwrap();
        let back = ClientMsg::read(&mut buf.as_slice()).unwrap().unwrap();
        assert_eq!(msg, back);
    }

    fn roundtrip_server(msg: ServerMsg) {
        let mut buf = Vec::new();
        msg.write(&mut buf).unwrap();
        let back = ServerMsg::read(&mut buf.as_slice()).unwrap().unwrap();
        assert_eq!(msg, back);
    }

    #[test]
    fn client_messages_round_trip() {
        roundtrip_client(ClientMsg::List);
        roundtrip_client(ClientMsg::Rearrange { workspace: "a".into(), moves: vec![] });
        roundtrip_client(ClientMsg::Rearrange {
            workspace: "b é".into(),
            moves: vec![
                PaneMove { tab: 4, split_of: 0, split_dir: 0 },
                PaneMove { tab: 7, split_of: 4, split_dir: 2 },
            ],
        });
        roundtrip_client(ClientMsg::Attach {
            workspace: "www".into(),
            tab: 3,
            cols: 120,
            rows: 40,
        });
        roundtrip_client(ClientMsg::Attach {
            workspace: "www".into(),
            tab: TAB_ANY,
            cols: 80,
            rows: 24,
        });
        roundtrip_client(ClientMsg::NewTab {
            workspace: "proj".into(),
            cwd: Some("/Users/x/y z".into()),
            cols: 80,
            rows: 24,
            split_of: TAB_ANY,
            split_dir: SPLIT_NONE,
        });
        roundtrip_client(ClientMsg::NewTab {
            workspace: "n".into(),
            cwd: None,
            cols: 1,
            rows: 1,
            split_of: 7,
            split_dir: SPLIT_DOWN,
        });
        roundtrip_client(ClientMsg::CloseTab { workspace: "proj".into(), tab: 7 });
        roundtrip_client(ClientMsg::CloseLater { workspace: "proj é".into(), tabs: vec![7, 9, 12] });
        roundtrip_client(ClientMsg::CloseLater { workspace: "p".into(), tabs: vec![] });
        roundtrip_client(ClientMsg::Reopen);
        roundtrip_client(ClientMsg::EndClosed { workspace: String::new(), tabs: vec![] });
        roundtrip_client(ClientMsg::EndClosed { workspace: "proj".into(), tabs: vec![3] });
        roundtrip_client(ClientMsg::Preview { workspace: "proj".into(), tab: 2 });
        roundtrip_client(ClientMsg::PreviewVt { workspace: "proj".into(), tab: 2 });
        roundtrip_client(ClientMsg::MoveTab {
            workspace: "proj".into(),
            tab: 2,
            to: "other".into(),
        });
        roundtrip_client(ClientMsg::Search {
            query: "error".into(), limit: 200, workspace: String::new(), tab: 0,
        });
        roundtrip_client(ClientMsg::Search {
            query: "é".into(), limit: 1, workspace: "www".into(), tab: 4,
        });
        roundtrip_client(ClientMsg::Input(vec![0x1b, b'[', b'A', 0x00, 0xff]));
        roundtrip_client(ClientMsg::Resize { cols: 65535, rows: 1 });
        roundtrip_client(ClientMsg::Kill { workspace: "gone".into() });
    }

    #[test]
    fn a_list_of_ids_longer_than_its_frame_is_refused_not_allocated() {
        let mut buf = Vec::new();
        ClientMsg::CloseLater { workspace: "w".into(), tabs: vec![1] }.write(&mut buf).unwrap();
        // The count claims four billion ids; the frame holds one.
        let at = 5 + 4 + 1;
        buf[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(ClientMsg::read(&mut buf.as_slice()).is_err());
    }

    /// The version is the product's, raised by every PR in the Windows app's manifest, not the crates' 0.0.1.
    #[test]
    fn the_version_is_the_apps() {
        let manifesto =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/windows/package.json")).unwrap();
        assert!(manifesto.contains(&format!("\"version\": \"{VERSION}\"")), "{VERSION}");
        assert_ne!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn server_messages_round_trip() {
        roundtrip_server(ServerMsg::Ok);
        roundtrip_server(ServerMsg::Ended);
        roundtrip_server(ServerMsg::Reopened { workspace: "www é".into(), tabs: vec![4, 5] });
        roundtrip_server(ServerMsg::ClosedEnded(3));
        roundtrip_server(ServerMsg::Version(VERSION.into()));
        roundtrip_client(ClientMsg::Version);
        roundtrip_server(ServerMsg::Error("no such session".into()));
        roundtrip_server(ServerMsg::PreviewText("$ cargo test\n   ok".into()));
        roundtrip_server(ServerMsg::PreviewText(String::new()));
        roundtrip_server(ServerMsg::SearchHits(vec![]));
        roundtrip_server(ServerMsg::SearchHits(vec![
            SearchHit {
                workspace: "www".into(), tab: 3, line: 812, total: 4096, text: "error: é".into(),
                match_start: 0, match_len: 5,
                before: vec!["one".into(), "two".into()],
                after: vec!["three".into()],
            },
            SearchHit {
                workspace: "a".into(), tab: 1, line: 0, total: 1, text: String::new(),
                match_start: 0, match_len: 0, before: vec![], after: vec![],
            },
        ]));
        roundtrip_server(ServerMsg::Output(vec![0; 1000]));
        roundtrip_server(ServerMsg::Repaint(b"\x1b[2J\x1b[Hhi".to_vec()));
        roundtrip_server(ServerMsg::Attached { tab: 4 });
        roundtrip_server(ServerMsg::TabCreated { tab: 9 });
        roundtrip_server(ServerMsg::Workspaces(vec![
            WorkspaceInfo { name: "a".into(), tabs: vec![] },
            WorkspaceInfo {
                name: "b é".into(),
                tabs: vec![
                    TabInfo {
                        id: 1,
                        cols: 80,
                        rows: 24,
                        clients: 0,
                        finished: false,
                        title: String::new(),
                        busy: false,
                        split_of: TAB_ANY,
                        split_dir: SPLIT_NONE,
                        cwd: String::new(),
                        last_active: 0,
                        command: String::new(),
                        shell_pid: 0,
                        pid: 0,
                        ..TabInfo::default()
                    },
                    TabInfo {
                        id: 2,
                        cols: 100,
                        rows: 30,
                        clients: 2,
                        finished: true,
                        title: "nvim src/main.rs".into(),
                        busy: true,
                        split_of: 1,
                        split_dir: SPLIT_RIGHT,
                        cwd: String::new(),
                        last_active: 0,
                        command: String::new(),
                        shell_pid: 0,
                        pid: 0,
                        ..TabInfo::default()
                    },
                ],
            },
        ]));
    }

    /// The v2 list carries the three fields the v1 one drops.
    ///
    /// Both directions matter and neither is the other's mirror: a v2 frame
    /// must bring `cwd`, `last_active` and `command` home intact, and a v1
    /// frame must arrive with them emptied rather than read short.
    #[test]
    fn workspaces2_carries_cwd_and_last_active() {
        let tabs = vec![
            TabInfo {
                id: 1,
                cols: 80,
                rows: 24,
                clients: 1,
                finished: false,
                title: "✳ building".into(),
                busy: true,
                split_of: TAB_ANY,
                split_dir: SPLIT_NONE,
                cwd: "/Users/someone/www/projeto/api".into(),
                last_active: 1_756_600_000_123,
                command: "claude".into(),
                shell_pid: 0,
                pid: 0,
                ..TabInfo::default()
            },
            TabInfo {
                id: 2,
                cols: 80,
                rows: 24,
                clients: 0,
                finished: false,
                title: String::new(),
                busy: false,
                split_of: 1,
                split_dir: SPLIT_DOWN,
                cwd: String::new(),
                last_active: u64::MAX,
                command: String::new(),
                shell_pid: 0,
                pid: 0,
                ..TabInfo::default()
            },
        ];
        let list = vec![WorkspaceInfo { name: "projeto".into(), tabs: tabs.clone() }];
        roundtrip_server(ServerMsg::Workspaces2(list.clone()));
        let mut with_pids = list.clone();
        for w in &mut with_pids {
            for (i, t) in w.tabs.iter_mut().enumerate() {
                t.shell_pid = 4000 + i as u32;
                t.pid = 5000 + i as u32;
            }
        }
        roundtrip_server(ServerMsg::Workspaces3(
            DaemonInfo { pid: 696, started_ms: 1_791_000_000_000 },
            with_pids.clone(),
        ));
        roundtrip_client(ClientMsg::List3);
        let mut with_state = with_pids.clone();
        with_state[0].tabs[0].state = STATE_BLOCKED;
        with_state[0].tabs[0].state_text = "deploy: confirmar?".into();
        with_state[0].tabs[0].state_since = 1_791_000_000_500;
        with_state[0].tabs[0].exit_code = -3;
        with_state[0].tabs[0].exits = 7;
        roundtrip_server(ServerMsg::Workspaces4(DaemonInfo { pid: 696, started_ms: 9 }, with_state));
        roundtrip_client(ClientMsg::List4);
        roundtrip_client(ClientMsg::SetState {
            workspace: "projeto".into(),
            tab: 2,
            level: STATE_WORKING,
            text: "testes longos".into(),
        });
        // Down the third tag the state is not said: what arrives is "nothing said", not a stale zero exit.
        let mut buf = Vec::new();
        ServerMsg::Workspaces3(DaemonInfo::default(), with_pids.clone()).write(&mut buf).unwrap();
        let Some(ServerMsg::Workspaces3(_, back)) = ServerMsg::read(&mut &buf[..]).unwrap() else { panic!() };
        assert_eq!((back[0].tabs[0].state, back[0].tabs[0].exit_code), (STATE_NONE, EXIT_UNKNOWN));

        // Down the old tag, the same tabs come back stripped of both.
        let mut buf = Vec::new();
        ServerMsg::Workspaces(list).write(&mut buf).unwrap();
        let mut r = &buf[..];
        let Some(ServerMsg::Workspaces(back)) = ServerMsg::read(&mut r).unwrap() else {
            panic!("expected a v1 workspace list")
        };
        assert_eq!(back[0].tabs.len(), 2);
        assert_eq!(back[0].tabs[0].title, "✳ building");
        assert_eq!(back[0].tabs[0].split_dir, SPLIT_NONE);
        assert_eq!(back[0].tabs[1].id, 2, "a short read would find this in the wrong place");
        for tab in &back[0].tabs {
            assert_eq!(tab.command, "");
            assert_eq!(tab.cwd, "");
            assert_eq!(tab.last_active, 0);
        }
    }

    /// The fifth list carries each pane's float, and the fourth leaves it out
    /// rather than reading it short.
    #[test]
    fn workspaces5_carries_the_float() {
        let float = Float { mode: FLOAT_MINIMIZED, x: 1200, y: 800, w: 6000, h: 5500 };
        let tabs = vec![
            TabInfo { id: 1, title: "zsh".into(), state: STATE_DONE, ..TabInfo::default() },
            TabInfo { id: 2, split_of: 1, split_dir: SPLIT_RIGHT, float, ..TabInfo::default() },
            TabInfo { id: 3, split_of: 2, split_dir: SPLIT_DOWN, ..TabInfo::default() },
        ];
        let list = vec![WorkspaceInfo { name: "w é".into(), tabs }];
        roundtrip_server(ServerMsg::Workspaces5(DaemonInfo { pid: 3, started_ms: 4 }, list.clone()));
        roundtrip_client(ClientMsg::List5);
        roundtrip_client(ClientMsg::SetFloat { workspace: "w é".into(), tab: 2, float });
        roundtrip_client(ClientMsg::SetFloat { workspace: "w".into(), tab: 9, float: Float::default() });

        let mut buf = Vec::new();
        ServerMsg::Workspaces4(DaemonInfo::default(), list).write(&mut buf).unwrap();
        let Some(ServerMsg::Workspaces4(_, back)) = ServerMsg::read(&mut &buf[..]).unwrap() else { panic!() };
        assert_eq!(back[0].tabs[1].float, Float::default(), "the fourth list does not say it");
        assert_eq!(back[0].tabs[2].id, 3, "a short read would find this in the wrong place");
        assert_eq!(back[0].tabs[0].state, STATE_DONE);
    }

    #[test]
    fn a_float_is_fitted_to_its_tab() {
        let f = |mode, x, y, w, h| Float { mode, x, y, w, h };
        // Inside already: kept.
        assert_eq!(f(FLOAT_SHOWN, 100, 200, 5000, 4000).fitted(), f(FLOAT_SHOWN, 100, 200, 5000, 4000));
        // Too far right and down: pulled in, the size kept.
        assert_eq!(f(FLOAT_SHOWN, 9000, 9500, 5000, 4000).fitted(), f(FLOAT_SHOWN, 5000, 6000, 5000, 4000));
        // Too small, too big.
        assert_eq!(f(FLOAT_MINIMIZED, 0, 0, 10, 60_000).fitted(), f(FLOAT_MINIMIZED, 0, 0, FLOAT_MIN, FLOAT_SCALE));
        // A mode nobody knows is no float; a frame never set floats at the first place and stays unset in the split.
        assert_eq!(f(9, 1, 1, 5000, 5000).fitted().mode, FLOAT_NONE);
        assert_eq!(f(FLOAT_SHOWN, 0, 0, 0, 0).fitted(), Float::FIRST);
        assert_eq!(f(FLOAT_MINIMIZED, 7, 7, 0, 0).fitted(), Float { mode: FLOAT_MINIMIZED, ..Float::FIRST });
        assert_eq!(f(FLOAT_NONE, 7, 7, 0, 0).fitted(), Float::default());
        assert_eq!(Float::FIRST.fitted(), Float::FIRST, "the first place fits");
        assert!(f(FLOAT_MINIMIZED, 0, 0, 0, 0).floats() && !Float::default().floats());
    }

    #[test]
    fn a_state_text_is_kept_as_text_and_nothing_else() {
        assert_eq!(clean_state_text("  deploy\u{1b}]52;c;AAAA\u{7} em\n\tprodução "), "deploy ]52;c;AAAA em produção");
        assert_eq!(clean_state_text("a\u{202e}b\u{200b}c\u{9b}31m"), "abc 31m");
        assert_eq!(clean_state_text(&"x".repeat(STATE_TEXT_MAX + 50)).chars().count(), STATE_TEXT_MAX);
        assert_eq!(clean_state_text("日本語 ação"), "日本語 ação");
    }

    #[test]
    fn workspace_client_count_sums_its_tabs() {
        let s = WorkspaceInfo {
            name: "x".into(),
            tabs: vec![
                TabInfo {
                    id: 1,
                    cols: 80,
                    rows: 24,
                    clients: 2,
                    finished: false,
                    title: String::new(),
                    busy: false,
                    split_of: TAB_ANY,
                    split_dir: SPLIT_NONE,
                    cwd: String::new(),
                    last_active: 0,
                    command: String::new(),
                    shell_pid: 0,
                    pid: 0,
                    ..TabInfo::default()
                },
                TabInfo {
                    id: 2,
                    cols: 80,
                    rows: 24,
                    clients: 1,
                    finished: false,
                    title: String::new(),
                    busy: false,
                    split_of: TAB_ANY,
                    split_dir: SPLIT_NONE,
                    cwd: String::new(),
                    last_active: 0,
                    command: String::new(),
                    shell_pid: 0,
                    pid: 0,
                    ..TabInfo::default()
                },
            ],
        };
        assert_eq!(s.clients(), 3);
    }

    /// A blob payload is the frame and nothing else.
    ///
    /// The frame header already carries the length, so a second one inside the
    /// payload buys nothing and costs a copy of every byte of terminal output.
    /// This pins that: 5 bytes of header, then the data.
    #[test]
    fn blob_frames_carry_no_second_length() {
        let mut buf = Vec::new();
        ServerMsg::Output(vec![7u8; 1000]).write(&mut buf).unwrap();
        assert_eq!(buf.len(), 5 + 1000, "output frame is not header + payload");
        assert_eq!(&buf[5..], &[7u8; 1000][..]);

        let mut buf = Vec::new();
        ClientMsg::Input(vec![9u8; 40]).write(&mut buf).unwrap();
        assert_eq!(buf.len(), 5 + 40, "input frame is not header + payload");

        // The borrowed writers must produce the very same bytes.
        let mut borrowed = Vec::new();
        ClientMsg::write_input(&mut borrowed, &[9u8; 40]).unwrap();
        assert_eq!(borrowed, buf);
    }

    /// The blob tags must never go back to the values that meant the old
    /// layout. A daemon outlives its clients, so the two formats meet.
    #[test]
    fn blob_tags_do_not_reuse_the_old_numbers() {
        for (new, old) in [(T_INPUT, 0x04), (T_REPAINT, 0x82), (T_OUTPUT, 0x83)] {
            assert_ne!(new, old, "a blob tag was reset to its pre-change value");
        }
        // And an old peer's frame is refused rather than misread.
        let mut buf = vec![0x04u8];
        buf.extend_from_slice(&8u32.to_be_bytes());
        buf.extend_from_slice(&[0, 0, 0, 4, b'a', b'b', b'c', b'd']);
        let err = ClientMsg::read(&mut buf.as_slice()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    /// Framing must survive several messages back to back on one stream.
    #[test]
    fn frames_do_not_desynchronise() {
        let mut buf = Vec::new();
        ClientMsg::Input(vec![1, 2, 3]).write(&mut buf).unwrap();
        ClientMsg::Resize { cols: 10, rows: 20 }.write(&mut buf).unwrap();
        ClientMsg::List.write(&mut buf).unwrap();

        let mut r = buf.as_slice();
        assert_eq!(ClientMsg::read(&mut r).unwrap().unwrap(), ClientMsg::Input(vec![1, 2, 3]));
        assert_eq!(
            ClientMsg::read(&mut r).unwrap().unwrap(),
            ClientMsg::Resize { cols: 10, rows: 20 }
        );
        assert_eq!(ClientMsg::read(&mut r).unwrap().unwrap(), ClientMsg::List);
        assert_eq!(ClientMsg::read(&mut r).unwrap(), None, "clean end of stream");
    }

    #[test]
    fn oversized_frame_is_refused_not_allocated() {
        let mut buf = vec![T_INPUT];
        buf.extend_from_slice(&(u32::MAX).to_be_bytes());
        let err = ClientMsg::read(&mut buf.as_slice()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    /// The socket outlives the login: in the temporary folder, never in the runtime folder systemd empties at the
    /// last logout — except for a daemon from before, still listening there.
    #[cfg(unix)]
    #[test]
    fn the_socket_is_not_put_where_a_logout_removes_it() {
        use std::path::Path;
        let run = std::env::temp_dir().join(format!("keep-run-{}", std::process::id()));
        std::fs::create_dir_all(&run).unwrap();
        let tmp = Path::new("/var/tmp/x");
        // Linux: the runtime folder goes with the last login.
        assert_eq!(socket_in(Some(&run), Some(tmp), "ana", true), tmp.join("keep-ana.sock"));
        assert_eq!(socket_in(Some(&run), None, "ana", true), Path::new("/tmp/keep-ana.sock"));
        assert_eq!(socket_in(None, None, "ana", true), Path::new("/tmp/keep-ana.sock"));
        std::fs::write(run.join("keep-ana.sock"), b"").unwrap();
        let antes = socket_in(Some(&run), Some(tmp), "ana", true);
        assert_eq!(antes, run.join("keep-ana.sock"), "a daemon from before is found");
        assert_eq!(socket_in(Some(&run), Some(tmp), "bia", true), tmp.join("keep-bia.sock"));
        // Elsewhere, as before (and as the Mac app reckons it).
        assert_eq!(socket_in(Some(&run), Some(tmp), "bia", false), run.join("keep-bia.sock"));
        assert_eq!(socket_in(None, Some(tmp), "bia", false), tmp.join("keep-bia.sock"));
        let _ = std::fs::remove_dir_all(&run);
    }

    /// Without TMPDIR (a login by ssh), the folder launchd gives the apps as TMPDIR: the Mac's own daemon.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_without_tmpdir_finds_the_folder_of_its_apps() {
        let own = user_temp_dir().expect("the user's temporary folder");
        assert!(own.is_dir() && own.starts_with("/var/folders"), "{}", own.display());
        // When the session's TMPDIR is the one launchd gave it (and not a test's own), it is the same folder.
        let launchd = std::env::var_os("TMPDIR").map(std::path::PathBuf::from).filter(|t| t.starts_with("/var/folders"));
        if let Some(tmpdir) = launchd {
            assert_eq!(own, tmpdir);
        }
    }
}
