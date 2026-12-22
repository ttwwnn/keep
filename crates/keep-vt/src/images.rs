//! The images a program drew (the Kitty graphics protocol), kept so that a
//! repaint can draw them again.
//!
//! What the grid holds of an image drawn by Unicode placeholders — Claude
//! Code's thumbnails — is cells of U+10EEEE coloured with the image's id. A
//! repaint carries those cells, and a terminal that never got the image shows
//! an empty frame in their place. So the transmission itself is kept, as the
//! program sent it, and said again before the cells.
//!
//! Which images are still there is the library's to know: deletes, an erased
//! screen, a reset, the two screens. It only stores an image it could decode,
//! and nothing here ever looks at the pixels of a PNG, so the decoder it is
//! given answers every one with a single pixel: no parsing of what programs
//! send in the process that holds every tab, and no memory for it either.

use std::ffi::c_void;
use std::os::raw::c_int;
use std::sync::Once;

use crate::{Terminal, ffi};

/// How much is kept for one terminal, in bytes of transmission, the oldest
/// images going first. Under half of what one frame to a client may carry.
const LIMIT: usize = 6 << 20;
/// The payload of one command, as the protocol caps it.
const CHUNK: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Ground,
    Esc,
    /// Inside an APC, before knowing it is a graphics command.
    Apc,
    Graphics,
}

struct Image {
    id: u32,
    alternate: bool,
    /// Its transmission, ready to be said again: nothing displayed, nothing
    /// answered.
    bytes: Vec<u8>,
}

/// A transmission begun and not finished (`m=1`), its commands as they came.
struct Pending {
    control: Vec<u8>,
    payload: Vec<u8>,
    raw: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Images {
    phase: Phase,
    command: Vec<u8>,
    pending: Option<Pending>,
    /// Oldest first.
    kept: Vec<Image>,
    /// A transmission just completed, to be kept once the library has it.
    done: Option<Pending>,
}

impl Images {
    /// Read up to the end of the next transmission completed in `data`, and
    /// say where that is; None when there is none, all of it read.
    pub(crate) fn scan(&mut self, data: &[u8]) -> Option<usize> {
        let mut at = 0;
        while at < data.len() {
            if self.phase == Phase::Ground {
                // Most of a stream is text: skip to the next escape at once.
                at += data[at..].iter().position(|&b| b == 0x1b)? + 1;
                self.phase = Phase::Esc;
                continue;
            }
            let byte = data[at];
            at += 1;
            // An escape ends whatever sequence it is in, `ESC \` included;
            // CAN and SUB cancel it.
            let next = match (self.phase, byte) {
                (_, 0x1b) => Phase::Esc,
                (_, 0x18 | 0x1a) => Phase::Ground,
                (Phase::Esc, b'_') => Phase::Apc,
                (Phase::Apc, b'G') => {
                    self.command.clear();
                    Phase::Graphics
                }
                (Phase::Graphics, _) => {
                    // Longer than could be kept: let go of, and ignored below.
                    if self.command.len() <= LIMIT {
                        self.command.push(byte);
                    }
                    Phase::Graphics
                }
                _ => Phase::Ground,
            };
            let ended = self.phase == Phase::Graphics && next == Phase::Esc;
            self.phase = next;
            if ended {
                let command = std::mem::take(&mut self.command);
                if self.command_ended(command) {
                    return Some(at);
                }
            }
        }
        None
    }

    /// Whether `command` completed a transmission, left in `done`.
    fn command_ended(&mut self, command: Vec<u8>) -> bool {
        let cut = command.iter().position(|&b| b == b';').unwrap_or(command.len());
        let (control, payload) = (&command[..cut], command.get(cut + 1..).unwrap_or_default());
        if !matches!(key(control, b'a'), None | Some(b"t" | b"T")) {
            return false;
        }
        // A chunk after the first says only whether more come. Anything else
        // begins anew, whatever was left unfinished.
        if control.split(|&b| b == b',').any(|pair| !matches!(pair.first(), None | Some(b'm' | b'q'))) {
            self.pending = None;
        }
        let pending = self.pending.get_or_insert_with(|| Pending {
            control: control.to_vec(),
            payload: Vec::new(),
            raw: Vec::new(),
        });
        if pending.raw.len() <= LIMIT {
            pending.payload.extend_from_slice(payload);
            pending.raw.extend_from_slice(b"\x1b_G");
            pending.raw.extend_from_slice(&command);
            pending.raw.extend_from_slice(b"\x1b\\");
        }
        if key(control, b'm').is_some_and(|m| m == b"1") {
            return false;
        }
        self.done = self.pending.take();
        true
    }

    /// The commands of a transmission under way, for a terminal about to be
    /// given the rest of it.
    fn under_way(&self) -> &[u8] {
        self.pending.as_ref().map(|p| p.raw.as_slice()).filter(|raw| raw.len() <= LIMIT).unwrap_or_default()
    }
}

/// The value of a key in a command's control data (`a=T,f=100,…`).
fn key(control: &[u8], name: u8) -> Option<&[u8]> {
    control.split(|&b| b == b',').find_map(|pair| match pair {
        [k, b'=', value @ ..] if *k == name => Some(value),
        _ => None,
    })
}

/// A transmission as one that only stores the image, and is not answered.
fn again(done: &Pending) -> Option<(u32, Vec<u8>)> {
    let id: u32 = std::str::from_utf8(key(&done.control, b'i')?).ok()?.parse().ok().filter(|&id| id != 0)?;
    // The bytes themselves, not a file or a memory to read them from, which
    // may be gone by now.
    if done.raw.len() > LIMIT || !matches!(key(&done.control, b't'), None | Some(b"d")) {
        return None;
    }
    let mut out = b"\x1b_Ga=t,q=2".to_vec();
    for name in [b'i', b'f', b's', b'v', b'S', b'o'] {
        if let Some(value) = key(&done.control, name) {
            out.extend_from_slice(&[b',', name, b'=']);
            out.extend_from_slice(value);
        }
    }
    let mut chunks = done.payload.chunks(CHUNK).peekable();
    while let Some(chunk) = chunks.next() {
        out.extend_from_slice(if chunks.peek().is_some() { b",m=1;" } else { b",m=0;" });
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
        if chunks.peek().is_some() {
            out.extend_from_slice(b"\x1b_Gq=2");
        }
    }
    (!done.payload.is_empty()).then_some((id, out))
}

unsafe extern "C" fn one_pixel(
    _userdata: *mut c_void, allocator: *const c_void, data: *const u8, len: usize, out: *mut ffi::SysImage,
) -> bool {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if len < SIGNATURE.len() || unsafe { std::slice::from_raw_parts(data, SIGNATURE.len()) } != SIGNATURE {
        return false;
    }
    let pixel = unsafe { ffi::ghostty_alloc(allocator, 4) };
    if pixel.is_null() {
        return false;
    }
    unsafe {
        pixel.write_bytes(0, 4);
        out.write(ffi::SysImage { width: 1, height: 1, data: pixel, data_len: 4 });
    }
    true
}

impl Terminal {
    /// Keep the images programs draw from here on, for [`Terminal::repaint`]
    /// to draw them again; and how a sequence a write ended in the middle of
    /// began, up to `continuation` bytes. Before anything is written.
    pub fn keep_images(&mut self, continuation: usize) -> Result<(), crate::Error> {
        static DECODER: Once = Once::new();
        DECODER.call_once(|| unsafe {
            ffi::ghostty_sys_set(ffi::SYS_OPT_DECODE_PNG, one_pixel as ffi::DecodePngFn as *const c_void);
        });
        self.track_continuation(continuation)?;
        self.images = Some(Images::default());
        Ok(())
    }

    /// Keep the transmission just completed, the library having read it.
    pub(crate) fn keep_image(&mut self) {
        let alternate = self.on_alternate();
        let Some(mut images) = self.images.take() else { return };
        if let Some((id, bytes)) = images.done.take().as_ref().and_then(again) {
            // Those the program has deleted since, or sends anew.
            images.kept.retain(|i| i.alternate != alternate || (i.id != id && self.has_image(i.id)));
            if self.has_image(id) {
                images.kept.push(Image { id, alternate, bytes });
            }
            let mut size: usize = images.kept.iter().map(|i| i.bytes.len()).sum();
            while size > LIMIT {
                size -= images.kept.remove(0).bytes.len();
            }
        }
        self.images = Some(images);
    }

    /// The images of the screen in use, each transmitted again and its
    /// placeholders' placements after it.
    pub(crate) fn images_again(&self) -> Vec<u8> {
        let Some(images) = self.images.as_ref() else { return Vec::new() };
        let alternate = self.on_alternate();
        // The terminal painted may have been given part of an image before it
        // fell behind, and would take the next one for the rest of it. Every
        // image deleted ends that too — and is no image to a keeper
        // (`keep`'s `places_image`), which would never let go of the tab.
        let mut out = b"\x1b_Ga=d,d=A,q=2\x1b\\".to_vec();
        let mut said = Vec::new();
        for image in images.kept.iter().filter(|i| i.alternate == alternate && self.has_image(i.id)) {
            out.extend_from_slice(&image.bytes);
            said.push(image.id);
        }
        if said.is_empty() {
            return out;
        }
        for [image, placement, columns, rows] in self.virtual_placements() {
            if said.contains(&image) {
                out.extend_from_slice(format!("\x1b_Ga=p,U=1,q=2,i={image},p={placement},c={columns},r={rows}\x1b\\").as_bytes());
            }
        }
        out
    }

    /// The commands of the transmission under way.
    pub(crate) fn image_under_way(&self) -> &[u8] {
        self.images.as_ref().map(Images::under_way).unwrap_or_default()
    }

    fn graphics(&self) -> Option<ffi::KittyGraphics> {
        let mut graphics: ffi::KittyGraphics = std::ptr::null_mut();
        let rc = unsafe {
            ffi::ghostty_terminal_get(self.raw, ffi::DATA_KITTY_GRAPHICS, &mut graphics as *mut _ as *mut c_void)
        };
        (rc == ffi::SUCCESS && !graphics.is_null()).then_some(graphics)
    }

    fn has_image(&self, id: u32) -> bool {
        self.graphics().is_some_and(|g| !unsafe { ffi::ghostty_kitty_graphics_image(g, id) }.is_null())
    }

    /// Image, placement, columns and rows of each placement drawn by
    /// placeholders.
    fn virtual_placements(&self) -> Vec<[u32; 4]> {
        let mut out = Vec::new();
        let Some(graphics) = self.graphics() else { return out };
        let mut iterator: ffi::PlacementIterator = std::ptr::null_mut();
        unsafe {
            if ffi::ghostty_kitty_graphics_placement_iterator_new(std::ptr::null(), &mut iterator) != ffi::SUCCESS {
                return out;
            }
            let filled = ffi::ghostty_kitty_graphics_get(
                graphics,
                ffi::KITTY_GRAPHICS_DATA_PLACEMENT_ITERATOR,
                &mut iterator as *mut _ as *mut c_void,
            );
            while filled == ffi::SUCCESS && ffi::ghostty_kitty_graphics_placement_next(iterator) {
                let mut is_virtual = false;
                ffi::ghostty_kitty_graphics_placement_get(
                    iterator,
                    ffi::PLACEMENT_DATA_IS_VIRTUAL,
                    &mut is_virtual as *mut bool as *mut c_void,
                );
                if is_virtual {
                    out.push(PLACEMENT_FIELDS.map(|field| {
                        let mut value = 0u32;
                        ffi::ghostty_kitty_graphics_placement_get(iterator, field, &mut value as *mut u32 as *mut c_void);
                        value
                    }));
                }
            }
            ffi::ghostty_kitty_graphics_placement_iterator_free(iterator);
        }
        out
    }
}

const PLACEMENT_FIELDS: [c_int; 4] = [
    ffi::PLACEMENT_DATA_IMAGE_ID,
    ffi::PLACEMENT_DATA_PLACEMENT_ID,
    ffi::PLACEMENT_DATA_COLUMNS,
    ffi::PLACEMENT_DATA_ROWS,
];

#[cfg(test)]
mod tests {
    use super::*;

    const ID: u32 = 1_656_628;
    /// Enough for a transmission in more than one command.
    const LETTERS: usize = CHUNK + 400;

    fn terminal() -> Terminal {
        let mut t = Terminal::new(40, 6).expect("terminal");
        t.keep_images(1 << 20).expect("keep images");
        t
    }

    /// What Claude Code 2.1.354 writes for a thumbnail, between two texts.
    fn thumbnail() -> Vec<u8> {
        // The signature and whatever follows: nobody here reads further.
        drawing("f=100", &format!("iVBORw0KGgoA{}", "QUJD".repeat(LETTERS / 4)))
    }

    /// The same in bare pixels, which the library counts: one byte missing
    /// or repeated, and there is no image.
    fn pixels() -> Vec<u8> {
        drawing(&format!("f=24,s={},v=1", LETTERS / 4), &"QUJD".repeat(LETTERS / 4))
    }

    fn drawing(format: &str, payload: &str) -> Vec<u8> {
        let (first, rest) = payload.split_at(CHUNK);
        let mut out = b"before\r\n".to_vec();
        out.extend_from_slice(format!("\x1b_Ga=T,U=1,q=2,{format},i={ID},c=2,r=1,p=1,m=1;{first}\x1b\\").as_bytes());
        out.extend_from_slice(format!("\x1b_Gm=0,q=2;{rest}\x1b\\").as_bytes());
        out.extend_from_slice(format!("\x1b_Ga=p,U=1,q=2,i={ID},c=2,r=1,p=1\x1b\\").as_bytes());
        let [_, r, g, b] = ID.to_be_bytes();
        out.extend_from_slice(
            format!("\x1b[38;2;{r};{g};{b}m\u{10eeee}\u{305}\u{305}\u{10eeee}\u{305}\u{30d}\x1b[39m\r\nafter").as_bytes(),
        );
        out
    }

    /// A client's terminal, given a repaint as `keep` writes it.
    fn attached(to: &Terminal) -> Terminal {
        let mut client = terminal();
        client.answer_queries().expect("answers");
        client.write(b"\x1b[H\x1b[2J");
        client.write(&to.repaint().expect("repaint"));
        client
    }

    #[test]
    fn a_repaint_draws_the_images_again() {
        let mut t = terminal();
        t.write(&thumbnail());
        let mut client = attached(&t);
        assert!(client.has_image(ID), "the image was not sent again");
        assert_eq!(client.virtual_placements(), vec![[ID, 1, 2, 1]]);
        assert_eq!(client.text().unwrap(), t.text().unwrap());
        let shown = String::from_utf8(client.snapshot(crate::Format::Vt).unwrap()).unwrap();
        assert!(shown.contains("38;2;25;71;52m\u{10eeee}"), "the placeholders lost the image's id: {shown:?}");
        assert!(client.take_replies().is_empty(), "the program would read an answer it did not ask for");
        // What the program deletes stays gone, and so does a reset's.
        t.write(format!("\x1b_Ga=d,d=I,i={ID},q=2\x1b\\").as_bytes());
        assert!(!attached(&t).has_image(ID));
        t.write(&thumbnail());
        t.write(b"\x1bc");
        assert!(!attached(&t).has_image(ID));
    }

    /// The client that fell behind, and is painted over what it had: some of
    /// a transmission, or all of an image since deleted.
    #[test]
    fn a_repaint_over_half_an_image_draws_it_whole() {
        let stream = pixels();
        let mut whole = terminal();
        whole.write(&stream);
        let expected = whole.text().unwrap();
        for (had, missed) in [(100, 200), (100, 4300), (4300, 4400), (4300, stream.len()), (stream.len(), stream.len())] {
            let mut t = terminal();
            t.write(&stream[..missed]);
            let mut client = terminal();
            client.write(&stream[..had]);
            client.write(b"\x1b[H\x1b[2J");
            client.write(&t.repaint().expect("repaint"));
            client.write(&stream[missed..]);
            assert_eq!(client.text().unwrap(), expected, "had {had}, missed to {missed}");
            assert!(client.has_image(ID), "had {had}, missed to {missed}: no image");
        }
    }

    /// A client attaching — or caught up after falling behind — at any byte
    /// of an image's transmission ends up as one that was there all along.
    #[test]
    fn a_repaint_in_the_middle_of_an_image_loses_and_leaks_nothing() {
        let stream = pixels();
        let mut whole = terminal();
        whole.write(&stream);
        let expected = whole.text().unwrap();
        for cut in 0..stream.len() {
            let mut t = terminal();
            t.write(&stream[..cut]);
            let mut client = attached(&t);
            client.write(&stream[cut..]);
            assert_eq!(client.text().unwrap(), expected, "cut at {cut}");
            assert!(client.has_image(ID), "cut at {cut}: no image");
        }
    }

    #[test]
    fn the_rest_of_a_sequence_too_long_to_say_again_is_not_drawn() {
        let mut t = Terminal::new(40, 6).expect("terminal");
        t.keep_images(16).expect("keep images");
        t.write(b"text\x1b]52;c;QUJDQUJDQUJDQUJDQUJD");
        let mut client = attached(&t);
        client.write(b"QUJDQUJD\x1b\\!");
        assert_eq!(client.text().unwrap().trim_end(), "text!");
    }
}
