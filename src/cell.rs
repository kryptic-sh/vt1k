//! A cell of the screen.

use unicode_width::{
    UnicodeWidthChar as _,
    UnicodeWidthStr as _,
};

use crate::Color;
use crate::attrs::Attrs;

/// The most bytes of text a cell keeps: a base character and what combines
/// with it, as vt100 keeps (later codepoints past it are dropped).
const CONTENT_BYTES: usize = 20;
const IS_WIDE: u8 = 0b1000_0000;
const IS_WIDE_CONTINUATION: u8 = 0b0100_0000;
const LEN_BITS: u8 = 0b0001_1111;

/// One cell: its text, how it is drawn and the hyperlink it was written
/// under.
#[derive(Clone, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(try_from = "CellData<alloc::string::String>")
)]
pub struct Cell {
    contents: [u8; CONTENT_BYTES],
    /// The content's byte count, and the wide flags.
    len: u8,
    attrs: Attrs,
    /// The OSC 8 hyperlink, as an index into the screen's links plus one;
    /// 0 for none.
    link: u16,
}

// The screen's own rows hold full cells; the history packs them.
const _: () = assert!(core::mem::size_of::<Cell>() == 38);

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && self.attrs == other.attrs
            && self.link == other.link
            && self.contents_bytes() == other.contents_bytes()
    }
}

/// Its text, not the bytes past it, which equal cells may differ in (as
/// [`PartialEq`] compares them).
impl core::fmt::Debug for Cell {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Cell")
            .field("contents", &self.contents())
            .field("len", &self.len)
            .field("attrs", &self.attrs)
            .field("link", &self.link)
            .finish()
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self::new()
    }
}

impl Cell {
    pub(crate) const fn new() -> Self {
        Self {
            contents: [0; CONTENT_BYTES],
            len: 0,
            attrs: Attrs::new(),
            link: 0,
        }
    }

    /// Nothing was written to it.
    pub(crate) fn is_default(&self) -> bool {
        self.len == 0 && self.link == 0 && self.attrs == Attrs::new()
    }

    /// Text, its contents.
    #[must_use]
    pub fn contents(&self) -> &str {
        // Only whole characters are ever written into `contents`.
        core::str::from_utf8(self.contents_bytes()).unwrap_or_default()
    }

    /// It holds text.
    #[must_use]
    pub fn has_contents(&self) -> bool {
        self.len & LEN_BITS != 0
    }

    /// Its character is two columns wide.
    #[must_use]
    pub const fn is_wide(&self) -> bool {
        self.len & IS_WIDE != 0
    }

    /// It is the second column of the wide character before it.
    #[must_use]
    pub const fn is_wide_continuation(&self) -> bool {
        self.len & IS_WIDE_CONTINUATION != 0
    }

    #[must_use]
    pub const fn fgcolor(&self) -> Color {
        self.attrs.fg
    }

    #[must_use]
    pub const fn bgcolor(&self) -> Color {
        self.attrs.bg
    }

    #[must_use]
    pub const fn bold(&self) -> bool {
        self.attrs.bold()
    }

    #[must_use]
    pub const fn dim(&self) -> bool {
        self.attrs.dim()
    }

    #[must_use]
    pub const fn italic(&self) -> bool {
        self.attrs.italic()
    }

    /// It is underlined, in any style.
    #[must_use]
    pub const fn underline(&self) -> bool {
        self.attrs.underline()
    }

    #[must_use]
    pub fn underline_style(&self) -> crate::UnderlineStyle {
        self.attrs.underline_style()
    }

    /// Its underline's colour; `Default` for the text's own.
    #[must_use]
    pub const fn underline_color(&self) -> Color {
        self.attrs.ul
    }

    #[must_use]
    pub const fn inverse(&self) -> bool {
        self.attrs.inverse()
    }

    /// It blinks (SGR 5 or 6).
    #[must_use]
    pub const fn blink(&self) -> bool {
        self.attrs.blink()
    }

    /// It is hidden (SGR 8).
    #[must_use]
    pub const fn hidden(&self) -> bool {
        self.attrs.hidden()
    }

    /// It is struck through (SGR 9).
    #[must_use]
    pub const fn strikethrough(&self) -> bool {
        self.attrs.strikethrough()
    }

    /// It has a line over it (SGR 53).
    #[must_use]
    pub const fn overline(&self) -> bool {
        self.attrs.overline()
    }

    /// The OSC 8 hyperlink it was written under, if any, as an id for
    /// [`Screen::hyperlink`](crate::Screen::hyperlink).
    ///
    /// The id is good only until the screen's next output: a screen holds a
    /// bounded number of links, and gives the ids of those it forgets to new
    /// ones. Keep the [`Hyperlink`](crate::Hyperlink), not the id.
    #[must_use]
    pub const fn hyperlink_id(&self) -> Option<core::num::NonZeroU16> {
        core::num::NonZeroU16::new(self.link)
    }

    pub(crate) const fn attrs(&self) -> &Attrs {
        &self.attrs
    }

    pub(crate) const fn link(&self) -> u16 {
        self.link
    }

    pub(crate) const fn set_link(&mut self, link: u16) {
        self.link = link;
    }

    pub(crate) fn contents_bytes(&self) -> &[u8] {
        &self.contents[..usize::from(self.len & LEN_BITS)]
    }

    pub(crate) const fn raw_len(&self) -> u8 {
        self.len
    }

    /// The content's byte count a length byte holds.
    pub(crate) const fn content_len(raw_len: u8) -> usize {
        (raw_len & LEN_BITS) as usize
    }

    /// A cell from what [`Self::raw_len`], [`Self::contents_bytes`],
    /// [`Self::attrs`] and [`Self::link`] gave.
    pub(crate) fn from_parts(contents: &[u8], raw_len: u8, attrs: Attrs, link: u16) -> Self {
        let mut cell = Self::new();
        let n = contents.len().min(CONTENT_BYTES);
        cell.contents[..n].copy_from_slice(&contents[..n]);
        cell.len = raw_len;
        cell.attrs = attrs;
        cell.link = link;
        cell
    }

    /// Write `c`, alone, with `attrs`, and no link.
    pub(crate) fn set(&mut self, c: char, attrs: Attrs) {
        self.len = 0;
        self.push_char(0, c);
        self.set_wide(c.width().unwrap_or(1) > 1);
        self.attrs = attrs;
        self.link = 0;
    }

    /// Add `c`, a character that combines with what is there (a space when
    /// there is nothing), while there is room.
    pub(crate) fn append(&mut self, c: char) {
        let len = usize::from(self.len & LEN_BITS);
        if len >= CONTENT_BYTES - 4 {
            return;
        }
        if len == 0 {
            self.contents[0] = b' ';
            self.len += 1;
        }
        self.push_char(usize::from(self.len & LEN_BITS), c);
    }

    fn push_char(&mut self, at: usize, c: char) {
        c.encode_utf8(&mut self.contents[at..]);
        // A char's UTF-8 is at most four bytes.
        self.len += c.len_utf8() as u8;
        // Emoji presentation can make a narrow base character wide.
        if c == '\u{FE0F}' {
            self.set_wide(self.contents().width() > 1);
        }
    }

    /// Empty it, drawn with `attrs` and no link.
    pub(crate) const fn clear(&mut self, attrs: Attrs) {
        self.len = 0;
        self.attrs = attrs;
        self.link = 0;
    }

    pub(crate) const fn set_wide(&mut self, wide: bool) {
        if wide {
            self.len |= IS_WIDE;
        } else {
            self.len &= !IS_WIDE;
        }
    }

    pub(crate) const fn set_wide_continuation(&mut self, on: bool) {
        if on {
            self.len |= IS_WIDE_CONTINUATION;
        } else {
            self.len &= !IS_WIDE_CONTINUATION;
        }
    }

    /// A length byte a cell can have: a content's byte count that fits, no
    /// flags but the wide ones, and those as the screen writes them: not
    /// both, a first half with text, a second half without. (A first half
    /// whose text has become narrow, by what combined with it, is let
    /// stand: the screen keeps the flag then too.)
    #[cfg(feature = "serde")]
    pub(crate) const fn check_raw_len(raw_len: u8) -> Result<(), &'static str> {
        let len = Self::content_len(raw_len);
        if len > CONTENT_BYTES || raw_len & !(LEN_BITS | IS_WIDE | IS_WIDE_CONTINUATION) != 0 {
            return Err("a cell's length byte is not one a cell has");
        }
        let wide = raw_len & IS_WIDE != 0;
        let continuation = raw_len & IS_WIDE_CONTINUATION != 0;
        if (wide && (continuation || len == 0)) || (continuation && len != 0) {
            return Err("a cell's wide flags are not as the screen sets them");
        }
        Ok(())
    }

    /// It is a cell the screen could have written: as
    /// [`Self::check_raw_len`], its text whole characters, and attributes
    /// SGR gives.
    #[cfg(feature = "serde")]
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        Self::check_raw_len(self.len)?;
        if core::str::from_utf8(self.contents_bytes()).is_err() {
            return Err("a cell's text is not UTF-8");
        }
        self.attrs.check()
    }
}

/// A cell as it is serialized: its text, its wide flags (the length
/// byte's), attributes and link.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename = "Cell")]
pub struct CellData<T> {
    text: T,
    flags: u8,
    attrs: Attrs,
    link: u16,
}

#[cfg(feature = "serde")]
impl serde::Serialize for Cell {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        CellData {
            text: self.contents(),
            flags: self.len & !LEN_BITS,
            attrs: self.attrs,
            link: self.link,
        }
        .serialize(serializer)
    }
}

/// Refuses a cell no screen writes: text too long or not UTF-8, wide
/// flags as [`Cell::check_raw_len`] refuses them, or attributes no SGR
/// gives.
#[cfg(feature = "serde")]
impl TryFrom<CellData<alloc::string::String>> for Cell {
    type Error = &'static str;

    fn try_from(data: CellData<alloc::string::String>) -> Result<Self, Self::Error> {
        if data.flags & LEN_BITS != 0 {
            return Err("a cell's flags hold a length");
        }
        let text = data.text.as_bytes();
        let len = u8::try_from(text.len())
            .ok()
            .filter(|&n| usize::from(n) <= CONTENT_BYTES)
            .ok_or("a cell's text is too long")?;
        let cell = Self::from_parts(text, len | data.flags, data.attrs, data.link);
        cell.check()?;
        Ok(cell)
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "serde")]
    use alloc::string::String;

    use super::Cell;
    #[cfg(feature = "serde")]
    use super::{
        CellData,
        IS_WIDE,
        IS_WIDE_CONTINUATION,
    };
    use crate::attrs::Attrs;

    /// Equal cells print the same, whatever was in them before.
    #[test]
    fn equal_cells_debug_the_same() {
        let mut cell = Cell::new();
        cell.set('日', Attrs::new());
        cell.set('a', Attrs::new());
        let mut fresh = Cell::new();
        fresh.set('a', Attrs::new());
        assert_eq!(cell, fresh);
        assert_eq!(alloc::format!("{cell:?}"), alloc::format!("{fresh:?}"));
    }

    #[cfg(feature = "serde")]
    fn load(text: &str, flags: u8, attrs: Attrs) -> Result<Cell, &'static str> {
        Cell::try_from(CellData {
            text: String::from(text),
            flags,
            attrs,
            link: 1,
        })
    }

    /// A cell loads as it was.
    #[cfg(feature = "serde")]
    #[test]
    fn a_cell_loads_as_it_was() {
        let mut cell = Cell::new();
        cell.set('日', Attrs::new());
        cell.append('\u{301}');
        cell.set_link(1);
        let bytes = postcard::to_allocvec(&cell).unwrap();
        assert_eq!(postcard::from_bytes::<Cell>(&bytes).unwrap(), cell);
        assert!(load("日", IS_WIDE, Attrs::new()).unwrap().is_wide());
        assert!(load("", IS_WIDE_CONTINUATION, Attrs::new()).is_ok());
        // Refused, through serde too.
        let bad = postcard::to_allocvec(&CellData {
            text: "x",
            flags: 1,
            attrs: Attrs::new(),
            link: 0,
        })
        .unwrap();
        assert!(postcard::from_bytes::<Cell>(&bad).is_err());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_cell_no_screen_writes_is_refused() {
        let mut bad = Attrs::new();
        bad.mode = 1 << 15;
        let plain = Attrs::new();
        let flags = "a cell's wide flags are not as the screen sets them";
        let cases = [
            (load(&"x".repeat(21), 0, plain), "a cell's text is too long"),
            (load(&"x".repeat(32), 0, plain), "a cell's text is too long"),
            (load("x", 1, plain), "a cell's flags hold a length"),
            (
                load("x", 0b0010_0000, plain),
                "a cell's length byte is not one a cell has",
            ),
            (load("日", IS_WIDE | IS_WIDE_CONTINUATION, plain), flags),
            (load("", IS_WIDE, plain), flags),
            (load("x", IS_WIDE_CONTINUATION, plain), flags),
            (load("x", 0, bad), "attributes no SGR gives"),
        ];
        for (i, (got, why)) in cases.into_iter().enumerate() {
            assert_eq!(got.err(), Some(why), "case {i}");
        }
    }
}
