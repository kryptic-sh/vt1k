//! Rows of history kept small. A row of the screen is a `Vec` of full
//! cells; once it scrolls into the history it is packed into one byte
//! buffer, and unpacked again only where a whole row is wanted.
//!
//! The buffer holds, in order: a flags byte (bit 0: the row wraps), the
//! number of cells and of attribute runs (`u16` each, little-endian), each
//! cell's length byte (its content's byte count and wide flags, as a
//! [`Cell`] keeps it), the runs (each its first cell, link and attributes,
//! [`RUN_BYTES`] long), then every cell's text one after another.

use alloc::{
    boxed::Box,
    vec::Vec,
};

use crate::attrs::Attrs;
use crate::row::Row;
use crate::{
    Cell,
    Color,
};

/// A run's first cell (2 bytes), link (2) and attributes: three colours of
/// [`COLOUR_BYTES`] and the mode (2, little-endian).
const RUN_BYTES: usize = 2 + 2 + 3 * COLOUR_BYTES + 2;
const COLOUR_BYTES: usize = 4;
const HEADER_BYTES: usize = 1 + 2 + 2;
const WRAPPED: u8 = 0b1;

/// One row of history, packed.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "Box<[u8]>")
)]
pub struct PackedRow(Box<[u8]>);

/// Refuses bytes that are not a row [`PackedRow::pack`] gives: too short
/// for the counts they hold, a cell no screen writes, a wide character's
/// second half with no first, or anything packing the row they unpack to
/// would not give back byte for byte (a stray flag, a colour's unused
/// bytes, runs out of order or not merged, blank cells at the end).
#[cfg(feature = "serde")]
impl TryFrom<Box<[u8]>> for PackedRow {
    type Error = &'static str;

    fn try_from(data: Box<[u8]>) -> Result<Self, Self::Error> {
        const MALFORMED: &str = "a packed row's lengths do not add up";
        if data.len() < HEADER_BYTES {
            return Err(MALFORMED);
        }
        let row = Self(data);
        let lens_end = HEADER_BYTES + row.cells();
        let text_at = row
            .runs()
            .checked_mul(RUN_BYTES)
            .map(|runs| lens_end + runs)
            .ok_or(MALFORMED)?;
        let lens = row.0.get(HEADER_BYTES..lens_end).ok_or(MALFORMED)?;
        for &len in lens {
            Cell::check_raw_len(len)?;
        }
        let text: usize = lens.iter().map(|&len| Cell::content_len(len)).sum();
        if text_at.checked_add(text) != Some(row.0.len()) {
            return Err(MALFORMED);
        }
        let unpacked = row.unpack();
        for cell in unpacked.as_slice() {
            cell.check()?;
        }
        unpacked.check_halves()?;
        if Self::pack(&unpacked) != row {
            return Err("a packed row is not as packing gives it");
        }
        Ok(row)
    }
}

impl PackedRow {
    /// `row`'s cells up to the last that is not blank, packed, and the row
    /// left blank: only those cells need blanking, the rest already are.
    pub fn take(row: &mut Row) -> Self {
        let used = row.used();
        let packed = Self::pack_cells(&row.as_slice()[..used], row.wrapped());
        row.clear_first(used);
        packed
    }

    /// `row`'s cells up to the last that is not blank, packed.
    pub fn pack(row: &Row) -> Self {
        Self::pack_cells(&row.as_slice()[..row.used()], row.wrapped())
    }

    fn pack_cells(cells: &[Cell], wrapped: bool) -> Self {
        let mut runs: Vec<(usize, Attrs, u16)> = Vec::new();
        for (i, cell) in cells.iter().enumerate() {
            let key = (*cell.attrs(), cell.link());
            if runs.last().is_none_or(|&(_, a, l)| (a, l) != key) {
                runs.push((i, key.0, key.1));
            }
        }
        let text: usize = cells.iter().map(|c| c.contents_bytes().len()).sum();
        let mut out =
            Vec::with_capacity(HEADER_BYTES + cells.len() + runs.len() * RUN_BYTES + text);
        out.push(if wrapped { WRAPPED } else { 0 });
        out.extend_from_slice(&count(cells.len()).to_le_bytes());
        out.extend_from_slice(&count(runs.len()).to_le_bytes());
        out.extend(cells.iter().map(Cell::raw_len));
        for (start, attrs, link) in runs {
            out.extend_from_slice(&count(start).to_le_bytes());
            out.extend_from_slice(&link.to_le_bytes());
            for colour in [attrs.fg, attrs.bg, attrs.ul] {
                out.extend_from_slice(&colour_bytes(colour));
            }
            out.extend_from_slice(&attrs.mode.to_le_bytes());
        }
        for cell in cells {
            out.extend_from_slice(cell.contents_bytes());
        }
        Self(out.into_boxed_slice())
    }

    /// The row again, its cells as they were packed.
    pub fn unpack(&self) -> Row {
        let data = &self.0;
        let cells = self.cells();
        let runs = self.runs();
        let lens = &data[HEADER_BYTES..HEADER_BYTES + cells];
        let runs_at = HEADER_BYTES + cells;
        let run = |i: usize| -> (usize, Attrs, u16) {
            let r = &data[runs_at + i * RUN_BYTES..runs_at + (i + 1) * RUN_BYTES];
            let colour = |at: usize| colour_of(&r[at..at + COLOUR_BYTES]);
            let attrs = Attrs {
                fg: colour(4),
                bg: colour(4 + COLOUR_BYTES),
                ul: colour(4 + 2 * COLOUR_BYTES),
                mode: u16::from_le_bytes([r[4 + 3 * COLOUR_BYTES], r[5 + 3 * COLOUR_BYTES]]),
            };
            (
                usize::from(u16::from_le_bytes([r[0], r[1]])),
                attrs,
                u16::from_le_bytes([r[2], r[3]]),
            )
        };
        let mut text = runs_at + runs * RUN_BYTES;
        let mut out = Vec::with_capacity(cells);
        let mut next = 0;
        let mut current = (Attrs::new(), 0);
        for (i, &len) in lens.iter().enumerate() {
            if next < runs && run(next).0 == i {
                let (_, attrs, link) = run(next);
                current = (attrs, link);
                next += 1;
            }
            let bytes = Cell::content_len(len);
            out.push(Cell::from_parts(
                &data[text..text + bytes],
                len,
                current.0,
                current.1,
            ));
            text += bytes;
        }
        Row::from_cells(out, self.wrapped())
    }

    /// The link number of each run of cells, in order.
    pub fn links(&self) -> impl Iterator<Item = u16> + '_ {
        let runs_at = HEADER_BYTES + self.cells();
        let (runs, _) = self.0[runs_at..runs_at + self.runs() * RUN_BYTES].as_chunks::<RUN_BYTES>();
        runs.iter().map(|r| u16::from_le_bytes([r[2], r[3]]))
    }

    /// Every cell's link number replaced by `to` of it, which gives 0 for 0.
    /// A row this changes is packed again, so it stays as packing gives it:
    /// runs now alike merged, and cells now blank at the end dropped.
    pub fn remap_links(&mut self, to: impl Fn(u16) -> u16) {
        if self.links().all(|id| to(id) == id) {
            return;
        }
        let mut row = self.unpack();
        row.remap_links(to);
        *self = Self::pack(&row);
    }

    /// The row's text goes on into the next row.
    pub fn wrapped(&self) -> bool {
        self.0[0] & WRAPPED != 0
    }

    fn cells(&self) -> usize {
        usize::from(u16::from_le_bytes([self.0[1], self.0[2]]))
    }

    fn runs(&self) -> usize {
        usize::from(u16::from_le_bytes([self.0[3], self.0[4]]))
    }
}

/// A row's count of cells or runs, which a row's width (a `u16`) bounds.
fn count(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

const fn colour_bytes(c: Color) -> [u8; COLOUR_BYTES] {
    match c {
        Color::Default => [0, 0, 0, 0],
        Color::Idx(i) => [1, i, 0, 0],
        Color::Rgb(r, g, b) => [2, r, g, b],
    }
}

const fn colour_of(b: &[u8]) -> Color {
    match b[0] {
        1 => Color::Idx(b[1]),
        2 => Color::Rgb(b[1], b[2], b[3]),
        _ => Color::Default,
    }
}

/// Bytes that are not a row packing gives are refused.
#[cfg(all(test, feature = "serde"))]
mod tests {
    use alloc::boxed::Box;
    use alloc::vec::Vec;

    use super::{
        HEADER_BYTES,
        PackedRow,
        RUN_BYTES,
    };
    use crate::attrs::Attrs;
    use crate::row::Row;
    use crate::{
        Cell,
        Color,
    };

    /// `ab` in red then `c` plain, wrapping: two runs.
    fn packed() -> Vec<u8> {
        let mut red = Attrs::new();
        red.fg = Color::Idx(1);
        let mut cells = alloc::vec![Cell::new(); 3];
        cells[0].set('a', red);
        cells[1].set('b', red);
        cells[2].set('c', Attrs::new());
        PackedRow::pack(&Row::from_cells(cells, true)).0.into_vec()
    }

    fn load(bytes: Vec<u8>) -> Result<PackedRow, &'static str> {
        PackedRow::try_from(bytes.into_boxed_slice())
    }

    /// How the bytes are broken, and the refusal that names it.
    type Break = (fn(&mut Vec<u8>), &'static str);

    #[test]
    fn a_packed_row_loads() {
        let bytes = packed();
        assert_eq!(load(bytes.clone()).map(|r| r.0), Ok(Box::from(bytes)));
    }

    #[test]
    fn bytes_packing_does_not_give_are_refused() {
        let malformed = "a packed row's lengths do not add up";
        let repacked = "a packed row is not as packing gives it";
        let first_run = HEADER_BYTES + 3;
        let breaks: &[Break] = &[
            (|b| b.truncate(HEADER_BYTES - 1), malformed),
            (
                |b| {
                    b.pop();
                },
                malformed,
            ),
            (|b| b.push(b'x'), malformed),
            (|b| b[1] = 0xff, malformed),
            (|b| b[3] = 0xff, malformed),
            (|b| b[0] |= 0b10, repacked),
            (
                |b| b[HEADER_BYTES] |= 0b0010_0000,
                "a cell's length byte is not one a cell has",
            ),
            (
                |b| b[HEADER_BYTES] |= 0b0100_0000,
                "a cell's wide flags are not as the screen sets them",
            ),
            // The first run's first cell, then the second's.
            (|b| b[HEADER_BYTES + 3] = 1, repacked),
            (|b| b[HEADER_BYTES + 3 + RUN_BYTES] = 0, repacked),
            // The first run's foreground: its kind, then an unused byte.
            (|b| b[HEADER_BYTES + 3 + 4] = 3, repacked),
            (|b| b[HEADER_BYTES + 3 + 6] = 1, repacked),
            // The first run's mode, its high byte.
            (
                |b| b[HEADER_BYTES + 3 + 17] = 0x80,
                "attributes no SGR gives",
            ),
            (
                |b| b[HEADER_BYTES + 3 + 2 * RUN_BYTES] = 0xff,
                "a cell's text is not UTF-8",
            ),
            // A blank cell after the last written one.
            (
                |b| {
                    b[1] = 4;
                    b.insert(HEADER_BYTES + 3, 0);
                },
                repacked,
            ),
        ];
        assert_eq!(packed().len(), first_run + 2 * RUN_BYTES + 3);
        for (i, (break_it, why)) in breaks.iter().enumerate() {
            let mut bytes = packed();
            break_it(&mut bytes);
            assert_eq!(load(bytes).err(), Some(*why), "break {i}");
        }
    }

    /// A wide character's second half alone, as a row packs it.
    #[test]
    fn a_second_half_alone_is_refused() {
        let mut cells = alloc::vec![Cell::new(); 2];
        cells[0].set_wide_continuation(true);
        cells[1].set('x', Attrs::new());
        let bytes = PackedRow::pack(&Row::from_cells(cells, false)).0.into_vec();
        assert_eq!(
            load(bytes).err(),
            Some("a wide character's second half has no first")
        );
    }
}
