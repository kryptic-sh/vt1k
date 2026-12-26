//! The fuzz targets' bodies, one function per target taking the fuzzer's
//! bytes. The `fuzz_targets/` binaries only call them, so they build on
//! stable too, where `tests/replay.rs` runs every seed and regression input
//! through them.
//!
//! Each target checks an invariant (the screen's bounds, the same screen
//! however the output is split across calls, reads that agree with each
//! other), not only that nothing panics.
//!
//! The inputs start with a few header bytes (the screen's size, options,
//! where to cut); the rest is the program's output. A seed is those header
//! bytes and then real terminal output.

use core::num::NonZeroU16;
use core::sync::atomic::{
    AtomicUsize,
    Ordering,
};

use vt1k::capture::RowContents;
use vt1k::{
    Callbacks,
    Cell,
    Parser,
    Screen,
};

/// A target's body: the fuzzer's bytes in, a panic for a failure.
pub type Target = fn(&[u8]);

/// Every target, by name, as `fuzz_targets/` and the replay test know them.
pub const TARGETS: &[(&str, Target)] = &[
    ("parser", parser),
    ("chunking", chunking),
    ("capture", capture),
    ("snapshot_roundtrip", snapshot_roundtrip),
    ("snapshot_load", snapshot_load),
];

/// `data` cut into chunks whose lengths follow `pattern` in turn (empty
/// chunks included), for the targets that split output across calls.
fn chunks<'a>(data: &'a [u8], pattern: &[u8]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut rest = data;
    let mut i = 0;
    while !rest.is_empty() {
        let len = pattern
            .get(i % pattern.len().max(1))
            .map_or(rest.len(), |&b| usize::from(b % 32));
        let (head, tail) = rest.split_at(len.min(rest.len()));
        out.push(head);
        rest = tail;
        i += 1;
        if out.len() > 4 * data.len() + 8 {
            out.push(rest);
            break;
        }
    }
    out
}

/// A screen size from two header bytes: up to 40 rows of 120 columns.
fn size(rows: u8, cols: u8) -> (NonZeroU16, NonZeroU16) {
    let n = |v: u16| NonZeroU16::new(v).unwrap_or(NonZeroU16::MIN);
    (n(u16::from(rows % 40) + 1), n(u16::from(cols % 120) + 1))
}

/// Every callback, written down in order, for comparing two parsers.
#[derive(Debug, Default, PartialEq)]
struct Log(Vec<String>);

impl Callbacks for Log {
    fn audible_bell(&mut self, _: &mut Screen) {
        self.0.push("bell".into());
    }

    fn visual_bell(&mut self, _: &mut Screen) {
        self.0.push("visual bell".into());
    }

    fn resize(&mut self, _: &mut Screen, request: (u16, u16)) {
        self.0.push(format!("resize {request:?}"));
    }

    fn set_window_icon_name(&mut self, _: &mut Screen, icon_name: &[u8]) {
        self.0.push(format!("icon {icon_name:?}"));
    }

    fn set_window_title(&mut self, _: &mut Screen, title: &[u8]) {
        self.0.push(format!("title {title:?}"));
    }

    fn copy_to_clipboard(&mut self, _: &mut Screen, ty: &[u8], data: &[u8]) {
        self.0.push(format!("copy {ty:?} {data:?}"));
    }

    fn paste_from_clipboard(&mut self, _: &mut Screen, ty: &[u8]) {
        self.0.push(format!("paste {ty:?}"));
    }

    fn unhandled_char(&mut self, _: &mut Screen, c: char) {
        self.0.push(format!("char {c:?}"));
    }

    fn unhandled_control(&mut self, _: &mut Screen, b: u8) {
        self.0.push(format!("control {b}"));
    }

    fn unhandled_escape(&mut self, _: &mut Screen, i1: Option<u8>, i2: Option<u8>, b: u8) {
        self.0.push(format!("escape {i1:?} {i2:?} {b}"));
    }

    fn unhandled_csi(
        &mut self,
        _: &mut Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        self.0.push(format!("csi {i1:?} {i2:?} {params:?} {c:?}"));
    }

    fn unhandled_osc(&mut self, _: &mut Screen, params: &[&[u8]]) {
        self.0.push(format!("osc {params:?}"));
    }

    fn on_scroll(&mut self, contents: RowContents<'_>, alternate_screen: bool) {
        self.0.push(format!(
            "scroll {alternate_screen} {} {:?}",
            contents.wrapped(),
            contents.cells()
        ));
    }
}

/// The screen stays inside itself: the cursor on it (its column at most
/// the width, where a character just went into the last), every cell of
/// it there and none past it, each wide character's second half beside it
/// (with `halves`; see docs/backlog/wide-character-halves.md for where a
/// wide character loses its second half: in the last column, and once the
/// screen was one column wide), the view no further back than the history,
/// which is no longer than it may be, and the tab stops and scroll region on
/// the screen.
fn check_bounds(screen: &Screen, halves: bool) {
    let (rows, cols) = screen.size();
    let (rows, cols) = (rows.get(), cols.get());
    let (r, c) = screen.cursor_position();
    assert!(
        r < rows && c <= cols,
        "cursor {r},{c} outside {rows}x{cols}"
    );
    assert_eq!(screen.rows(0, cols).count(), usize::from(rows));
    assert!(screen.cell(rows, 0).is_none() && screen.cell(0, cols).is_none());
    for r in 0..rows {
        for c in 0..cols {
            let cell = screen
                .cell(r, c)
                .unwrap_or_else(|| panic!("no cell {r},{c} in {rows}x{cols}"));
            if halves && cell.is_wide() && c + 1 < cols {
                assert!(
                    screen
                        .cell(r, c + 1)
                        .is_some_and(Cell::is_wide_continuation),
                    "wide {r},{c} has no second half in {rows}x{cols}"
                );
            }
            if cell.is_wide_continuation() {
                assert!(
                    c > 0 && screen.cell(r, c - 1).is_some_and(Cell::is_wide),
                    "second half {r},{c} has no first in {rows}x{cols}"
                );
            }
        }
    }
    assert!(screen.scrollback() <= screen.scrollback_len());
    assert!(screen.scrollback_len() <= screen.scrollback_capacity());
    assert!(screen.tab_stops().all(|t| t < cols));
    let (top, bottom) = screen.scroll_region();
    assert!(
        top <= bottom && bottom < rows,
        "region {top}..{bottom} in {rows}"
    );
}

/// A host that does what the program asks for: resizes the screen from
/// inside the parser (`CSI 8 ; rows ; cols t`), and reads every row lost.
/// It notes whether the screen was ever one column wide.
struct Host {
    one_column: bool,
}

impl Callbacks for Host {
    fn resize(&mut self, screen: &mut Screen, (rows, cols): (u16, u16)) {
        let n = |v: u16, max: u16| NonZeroU16::new(v.clamp(1, max)).unwrap_or(NonZeroU16::MIN);
        screen.set_size(n(rows, 60), n(cols, 150));
        self.one_column |= screen.size().1.get() == 1;
    }

    fn on_scroll(&mut self, contents: RowContents<'_>, _: bool) {
        let cells = contents.cells();
        assert!(cells.len() <= usize::from(u16::MAX));
        let _ = contents.wrapped();
    }
}

/// The parser over any output at any size: after every piece of it, and
/// every resize between pieces, the screen stays inside itself
/// ([`check_bounds`]).
///
/// Header: rows, columns, options (bit 0 reflow, bit 1 history, bit 2 no
/// alternate screen), two more sizes, four cut lengths. A cut length's
/// bit 7 resizes after its piece (bit 6 through [`Parser::set_size`],
/// otherwise [`Screen::set_size`]), and bit 5 scrolls the view back.
pub fn parser(data: &[u8]) {
    let &[
        rows,
        cols,
        options,
        r1,
        c1,
        r2,
        c2,
        p0,
        p1,
        p2,
        p3,
        ref rest @ ..,
    ] = data
    else {
        return;
    };
    let (rows, cols) = size(rows, cols);
    let history = if options & 2 != 0 { 32 } else { 0 };
    let one_column = cols.get() == 1;
    let mut p = Parser::new_with_callbacks(rows, cols, history, Host { one_column });
    p.screen_mut().set_reflow(options & 1 != 0);
    p.screen_mut().set_alternate_allowed(options & 4 == 0);
    let pattern = [p0, p1, p2, p3];
    let sizes = [size(r1, c1), size(r2, c2)];
    // A wide character in one column has no second half, and keeps none
    // when the screen widens (docs/backlog/wide-character-halves.md).
    let halves = |p: &Parser<Host>| !p.callbacks().one_column;
    for (i, piece) in chunks(rest, &pattern).into_iter().enumerate() {
        p.process(piece);
        check_bounds(p.screen(), halves(&p));
        let cut = pattern[i % pattern.len()];
        if cut & 0x80 != 0 {
            let (rows, cols) = sizes[i / pattern.len() % sizes.len()];
            if cut & 0x40 != 0 {
                p.set_size(rows, cols);
            } else {
                p.screen_mut().set_size(rows, cols);
            }
            p.callbacks_mut().one_column |= cols.get() == 1;
            check_bounds(p.screen(), halves(&p));
        }
        if cut & 0x20 != 0 {
            p.screen_mut().set_scrollback(usize::from(cut % 8));
            check_bounds(p.screen(), halves(&p));
        }
    }
}

/// What one parser made of some output, to compare: every callback, the
/// public reads (text, cursor, modes, tab stops), and the whole screen's
/// state (its `Debug`: every cell, the history, the saved cursor), each
/// once at the end and again after a last piece shows what the parser
/// itself still held.
#[derive(Debug, PartialEq)]
struct Seen {
    log: Log,
    reads: [String; 2],
    state: [String; 2],
}

fn reads(s: &Screen) -> String {
    format!(
        "{:?} cursor {:?} {:?} {:?} alternate {} {:?} modes {:?} {:?} tabs {:?}",
        s.contents(),
        s.cursor_position(),
        s.cursor_style(),
        s.alternate_saved(),
        s.alternate_screen(),
        (s.scrollback_len(), s.scroll_region(), s.origin_mode()),
        (
            s.application_keypad(),
            s.application_cursor(),
            s.hide_cursor(),
            s.insert_mode(),
            s.autowrap(),
            s.bracketed_paste(),
            s.mouse_protocol_mode(),
            s.mouse_protocol_encoding(),
            s.mouse_utf8(),
        ),
        (
            s.focus_reports(),
            s.cursor_blinking(),
            s.cursor_very_visible(),
            s.fgcolor(),
            s.bgcolor(),
        ),
        s.tab_stops().collect::<Vec<_>>(),
    )
}

fn feed(rows: NonZeroU16, cols: NonZeroU16, options: u8, pieces: &[&[u8]]) -> Seen {
    let history = if options & 2 != 0 { 16 } else { 0 };
    let mut p = Parser::new_with_callbacks(rows, cols, history, Log::default());
    p.screen_mut().set_reflow(options & 1 != 0);
    p.screen_mut().set_alternate_allowed(options & 4 == 0);
    for piece in pieces {
        p.process(piece);
    }
    let (read, state) = (reads(p.screen()), format!("{:?}", p.screen()));
    // What the vte parser and any bytes held back still hold, shown: CAN
    // ends any sequence, then a character.
    p.process(b"\x18x");
    let (_, log) = p.screen_and_callbacks_mut();
    Seen {
        log: core::mem::take(log),
        reads: [read, reads(p.screen())],
        state: [state, format!("{:?}", p.screen())],
    }
}

/// Output fed in one call and cut into pieces at fuzzer-chosen points gives
/// the same screen, every cell, cursor, mode and history row, the same
/// callbacks in the same order, and the same parser state after.
///
/// Header: rows, columns, options (as [`parser`]'s), four cut lengths.
pub fn chunking(data: &[u8]) {
    let &[rows, cols, options, p0, p1, p2, p3, ref rest @ ..] = data else {
        return;
    };
    let (rows, cols) = size(rows, cols);
    let whole = feed(rows, cols, options, &[rest]);
    let cut = feed(rows, cols, options, &chunks(rest, &[p0, p1, p2, p3]));
    assert_eq!(whole.log, cut.log, "callbacks differ");
    assert_eq!(whole.reads, cut.reads, "screens read differently");
    assert_eq!(whole.state, cut.state, "screens' state differs");
}

/// The rows lost to the history's end, of the normal screen.
#[derive(Default)]
struct Lost(Vec<(Vec<Cell>, bool)>);

impl Callbacks for Lost {
    fn on_scroll(&mut self, contents: RowContents<'_>, alternate_screen: bool) {
        if !alternate_screen {
            self.0
                .push((contents.cells().into_owned(), contents.wrapped()));
        }
    }
}

/// `cells` without the blank cells at its end, as a row of history keeps
/// it.
fn used(cells: &[Cell]) -> &[Cell] {
    let blank = Cell::default();
    let end = cells.iter().rposition(|c| *c != blank).map_or(0, |i| i + 1);
    &cells[..end]
}

/// Whether the output holds a full reset (`ESC c`, with anything vte lets
/// stand between them), which drops the history without telling the
/// callbacks.
fn has_full_reset(output: &[u8]) -> bool {
    let mut escape = false;
    for &b in output {
        match b {
            0x1b => escape = true,
            b'c' if escape => return true,
            0x00..=0x17 | 0x19 | 0x1c..=0x1f | 0x7f..=0xff if escape => {}
            _ => escape = false,
        }
    }
    false
}

/// The most links a screen holds: vt1k's own, which is private.
const HYPERLINKS_CAPACITY: usize = 4096;

/// Whether the output could hold more links than a screen does: each takes
/// an OSC, so a `]`. Past that, which links a screen forgets goes by the
/// rows its history holds, and rows already lost keep their numbers.
fn may_forget_links(output: &[u8]) -> bool {
    output.iter().filter(|&&b| b == b']').count() > HYPERLINKS_CAPACITY
}

/// A row's text as [`Screen::rows`] promises it, from its cells: `width`
/// columns from `start`, blanks between text kept and trailing ones not,
/// a wide character's second half left out.
fn text_of(screen: &Screen, row: u16, start: u16, width: u16) -> String {
    let cols = screen.size().1.get();
    let end = start.saturating_add(width).min(cols);
    let mut out = String::new();
    let mut written = start;
    let mut after_wide = false;
    for col in start..end {
        let Some(cell) = screen.cell(row, col) else {
            break;
        };
        if after_wide {
            after_wide = false;
            continue;
        }
        after_wide = cell.is_wide();
        if cell.has_contents() {
            out.extend((written..col).map(|_| ' '));
            out.push_str(cell.contents());
            written = col + if cell.is_wide() { 2 } else { 1 };
        }
    }
    out
}

/// Every read of one screen, over the ranges `picks` choose (any `u16`,
/// past the screen too): none panics, each row's text is its cells' text,
/// [`Screen::contents`] is the rows joined, [`Screen::contents_between`]
/// is the rows it spans joined the same way, and the cells the screen
/// shows are those of the lines [`Screen::line_cells`] numbers.
fn check_reads(screen: &Screen, picks: [u16; 4]) {
    let (rows, cols) = screen.size();
    let (rows, cols) = (rows.get(), cols.get());
    let [a, b, c, d] = picks;

    for (start, width) in [(0, cols), (a, b), (a % cols, b % (cols + 1))] {
        let texts: Vec<String> = screen.rows(start, width).collect();
        assert_eq!(texts.len(), usize::from(rows));
        for (r, text) in (0..rows).zip(&texts) {
            assert_eq!(
                *text,
                text_of(screen, r, start, width),
                "row {r} from {start}, {width}"
            );
        }
    }

    // `contents`: the rows, a newline after each but a wrapped one (and
    // for an empty row a wrapped one runs into), trailing newlines left
    // out.
    let mut joined = String::new();
    let mut wrapping = false;
    for (r, text) in (0..rows).zip(screen.rows(0, cols)) {
        if text.is_empty() && wrapping {
            joined.push('\n');
        }
        joined.push_str(&text);
        wrapping = screen.row_wrapped(r);
        if !wrapping {
            joined.push('\n');
        }
    }
    assert_eq!(screen.contents(), joined.trim_end_matches('\n'));

    // `contents_between`, anywhere: within the screen, the start row's
    // text from its column, the rows between, and the end row's up to its
    // column, a newline after each row but a wrapped one.
    for (r1, c1, r2, c2) in [(a, b, c, d), (a % rows, b % cols, c % rows, d % (cols + 1))] {
        let between = screen.contents_between(r1, c1, r2, c2);
        if r2 >= rows || c1 >= cols || c2 > cols {
            continue;
        }
        let expected = match r1.cmp(&r2) {
            core::cmp::Ordering::Less => {
                let mut out = text_of(screen, r1, c1, cols - c1);
                for r in r1..r2 {
                    if r > r1 {
                        out.push_str(&text_of(screen, r, 0, cols));
                    }
                    if !screen.row_wrapped(r) {
                        out.push('\n');
                    }
                }
                out.push_str(&text_of(screen, r2, 0, c2));
                out
            }
            core::cmp::Ordering::Equal if c1 < c2 => text_of(screen, r1, c1, c2 - c1),
            _ => String::new(),
        };
        assert_eq!(between, expected, "between {r1},{c1} and {r2},{c2}");
    }

    // The view shows lines `len - scrollback` on; a row of history holds
    // only its cells up to the last written, the rest blank.
    let len = screen.scrollback_len();
    let first = len - screen.scrollback();
    for r in 0..rows {
        let line = first + usize::from(r);
        let cells = screen
            .line_cells(line)
            .unwrap_or_else(|| panic!("no line {line} for row {r}"));
        for col in 0..cols {
            let shown = screen
                .cell(r, col)
                .unwrap_or_else(|| panic!("no cell {r},{col}"));
            let blank = Cell::default();
            let kept = cells.get(usize::from(col)).unwrap_or(&blank);
            assert_eq!(shown, kept, "cell {r},{col} against line {line}");
        }
        assert_eq!(screen.row_wrapped(r), screen.line_wrapped(line), "row {r}");
    }
    assert!(screen.line_cells(len + usize::from(rows)).is_none());
    let _ = screen.line_cells(usize::from(a) * usize::from(b));
    let _ = screen.line_wrapped(usize::from(c) * usize::from(d));

    assert_eq!(
        screen.normal_screen_row_cells(a).is_some(),
        screen.alternate_screen() && a < rows
    );
    let _ = screen.normal_screen_row_wrapped(a);
}

/// The screen's reads after any output, over any ranges: they never panic
/// and agree with each other ([`check_reads`]), at the bottom and with the
/// view scrolled back; and the rows lost to the history's end
/// ([`vt1k::capture`]), followed by the history, are the same rows
/// whatever the history keeps (two parsers keeping different amounts,
/// unless a full reset drops a history silently or links may be forgotten;
/// read on the normal screen).
///
/// Header: rows, columns, two history sizes, four range bytes, a view
/// offset.
pub fn capture(data: &[u8]) {
    let &[rows, cols, h1, h2, a, b, c, d, view, ref rest @ ..] = data else {
        return;
    };
    let (rows, cols) = size(rows, cols);
    let h1 = usize::from(h1 % 8);
    let h2 = h1 + 1 + usize::from(h2 % 32);
    let mut small = Parser::new_with_callbacks(rows, cols, h1, Lost::default());
    let mut large = Parser::new_with_callbacks(rows, cols, h2, Lost::default());
    small.process(rest);
    large.process(rest);

    // Small numbers, or (bit 7) ones near `u16::MAX`.
    let picks = [a, b, c, d].map(|v| {
        if v & 0x80 == 0 {
            u16::from(v)
        } else {
            u16::MAX - u16::from(v & 0x7f)
        }
    });
    for p in [&small, &large] {
        check_reads(p.screen(), picks);
        let mut screen = p.screen().clone();
        for back in [1, usize::from(view), usize::MAX] {
            screen.set_scrollback(back);
            check_reads(&screen, picks);
        }
    }

    let lines = |p: &Parser<Lost>| {
        let screen = p.screen();
        let history = (0..screen.scrollback_len()).map(|i| {
            let cells = screen.line_cells(i).unwrap_or_default();
            (used(&cells).to_vec(), screen.line_wrapped(i))
        });
        let lost = p
            .callbacks()
            .0
            .iter()
            .map(|(cells, w)| (used(cells).to_vec(), *w));
        lost.chain(history).collect::<Vec<_>>()
    };
    // The alternate screen hides the normal screen's history.
    if !has_full_reset(rest) && !may_forget_links(rest) && !small.screen().alternate_screen() {
        assert_eq!(
            lines(&small),
            lines(&large),
            "rows lost and kept, history {h1} and {h2}"
        );
    }
    let (s, l) = (small.screen(), large.screen());
    assert_eq!(s.contents(), l.contents());
    assert_eq!(s.cursor_position(), l.cursor_position());
}

/// The most rows and columns [`snapshot_roundtrip`] gives a screen: few,
/// as it takes a snapshot at nearly every byte.
const ROUNDTRIP_ROWS: u8 = 8;
const ROUNDTRIP_COLS: u8 = 16;

/// How many snapshots [`snapshot_roundtrip`] has taken through serde, and
/// at how many idle points it resumed, for the replay test to see that
/// its seeds reach both.
pub static ROUNDTRIP_SERIALIZED: AtomicUsize = AtomicUsize::new(0);
pub static ROUNDTRIP_RESUMED: AtomicUsize = AtomicUsize::new(0);

/// [`Parser::is_idle`] against vte itself: output fed in a first call and
/// then a byte at a time, and at every point the parser calls idle a parser
/// built afresh from its screen ([`Parser::from_screen_with_callbacks`])
/// put in its place to take the rest; at the end, the same screen and
/// callbacks, and the same state after what vte still held is shown (as
/// [`chunking`] shows it), as a parser fed it all with the host's one step
/// (below) between two calls. A point called idle wrongly drops the
/// sequence or character open there, which the rest of the output then
/// reads differently.
///
/// The first idle point's screen goes through serde (postcard) and must
/// come back equal; the others are cloned, a snapshot costing about ten
/// times a clone (6.5 µs against 0.64 µs per idle point, measured on
/// 2026-11-29 over a shell session's output on a 6x12 screen). The screen
/// at the end, after the resize and all the output, goes through serde
/// too.
///
/// Header: rows, columns, options (bit 0 reflow, bit 1 history, bit 2 no
/// alternate screen, bit 3 the view scrolled back), the first call's
/// length, where in the rest the host steps in, and the size it resizes to
/// there (rows in the high four bits, columns in the low four), before
/// scrolling the view back (with bit 3).
pub fn snapshot_roundtrip(data: &[u8]) {
    let &[rows, cols, options, first, at, resize, ref rest @ ..] = data else {
        return;
    };
    let n = |v: u8, max: u8| NonZeroU16::new(u16::from(v % max) + 1).unwrap_or(NonZeroU16::MIN);
    let (rows, cols) = (n(rows, ROUNDTRIP_ROWS), n(cols, ROUNDTRIP_COLS));
    let resize = (
        n(resize >> 4, ROUNDTRIP_ROWS),
        n(resize & 0xf, ROUNDTRIP_COLS),
    );
    let history = if options & 2 != 0 { 8 } else { 0 };
    let new = || {
        let mut p = Parser::new_with_callbacks(rows, cols, history, Log::default());
        p.screen_mut().set_reflow(options & 1 != 0);
        p.screen_mut().set_alternate_allowed(options & 4 == 0);
        p
    };
    let step = |p: &mut Parser<Log>| {
        p.set_size(resize.0, resize.1);
        if options & 8 != 0 {
            p.screen_mut().set_scrollback(usize::from(at % 4) + 1);
        }
    };

    let (head, tail) = rest.split_at(usize::from(first).min(rest.len()));
    let at = usize::from(at) % (tail.len() + 1);
    let mut whole = new();
    whole.process(&rest[..head.len() + at]);
    step(&mut whole);
    whole.process(&rest[head.len() + at..]);

    let mut p = new();
    p.process(head);
    let mut serialized = false;
    for i in 0..=tail.len() {
        if i > 0 {
            p.process(&tail[i - 1..i]);
        }
        if i == at {
            step(&mut p);
        }
        if !p.is_idle() {
            continue;
        }
        let screen = if serialized {
            p.screen().clone()
        } else {
            serialized = true;
            ROUNDTRIP_SERIALIZED.fetch_add(1, Ordering::Relaxed);
            let bytes = postcard::to_allocvec(p.screen()).expect("a screen serializes");
            let screen: Screen = postcard::from_bytes(&bytes)
                .unwrap_or_else(|e| panic!("its own screen refused: {e}"));
            assert!(screen == *p.screen(), "the screen changed through serde");
            screen
        };
        ROUNDTRIP_RESUMED.fetch_add(1, Ordering::Relaxed);
        let log = core::mem::take(p.callbacks_mut());
        p = Parser::from_screen_with_callbacks(screen, log);
    }

    for end in [&b""[..], b"\x18x"] {
        p.process(end);
        whole.process(end);
        assert_eq!(p.callbacks(), whole.callbacks(), "callbacks differ");
        assert_eq!(p.screen(), whole.screen(), "screens differ");
    }
    // After the resize and all the output too, not only at the first idle
    // point: a screen the parser made always loads.
    check_reloads(whole.screen(), "at the end");
}

/// The rows of [`parted_sizes`]' screen, before and after its resize.
pub const PARTED_ROWS: u16 = 4;
/// The columns [`parted_sizes`]' screen starts with, which the normal
/// screen keeps while the alternate screen shows.
pub const PARTED_COLS: u16 = 16;
/// The columns [`parted_sizes`] resizes to while the alternate screen
/// shows.
pub const PARTED_ALTERNATE_COLS: u16 = 8;

/// A screen whose two screens' sizes parted: reflow on, the alternate
/// screen shown, then resized narrower ([`PARTED_COLS`] to
/// [`PARTED_ALTERNATE_COLS`]), which leaves the normal screen its width
/// until the alternate screen goes. Unless `reflow` stays on, it is then
/// turned off, and leaving the alternate screen keeps the sizes apart: such
/// a screen is refused, as [`PARTED_SIZES_OUTPUT`] after it would panic
/// (vt1k's docs/backlog/alternate-screen-resize.md). The `snapshot_load`
/// regression input `alternate-sizes-apart-reflow-off` is the screen with
/// `reflow` off, serialized, and that output.
#[must_use]
pub fn parted_sizes(reflow: bool) -> Screen {
    let n = |v| NonZeroU16::new(v).unwrap_or(NonZeroU16::MIN);
    let mut p = Parser::new(n(PARTED_ROWS), n(PARTED_COLS), 0);
    p.screen_mut().set_reflow(true);
    p.process(b"\x1b[?1049h");
    p.set_size(n(PARTED_ROWS), n(PARTED_ALTERNATE_COLS));
    p.screen_mut().set_reflow(reflow);
    p.screen().clone()
}

/// Output that leaves the alternate screen, clears the tab stops and tabs.
pub const PARTED_SIZES_OUTPUT: &[u8] = b"\x1b[?1049l\x1b[3g\t";

/// A screen with a reflow pending: lines of history and on the screen,
/// rewrapped narrower with reflow on, so that some fall off the history,
/// and serialized before the host takes the reflow.
#[must_use]
pub fn pending_reflow() -> Screen {
    let n = |v| NonZeroU16::new(v).unwrap_or(NonZeroU16::MIN);
    let mut p = Parser::new(n(3), n(8), 4);
    p.screen_mut().set_reflow(true);
    p.process(b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
    p.set_size(n(3), n(2));
    p.screen().clone()
}

/// The `snapshot_load` regression inputs [`pending_reflow_with_line`]
/// makes, by name, with the line each adds, none of which a reflow gives:
/// one past any history (a host following the reflow indexes and adds
/// with it), one out of order, and the first past the bound a loaded
/// reflow keeps to. With a check of the load left out, `check_reflow`
/// fails on the input that check refuses.
#[must_use]
pub fn forged_reflow_lines() -> [(&'static str, usize); 3] {
    let bound = pending_reflow()
        .scrollback_capacity()
        .saturating_add(usize::from(u16::MAX));
    [
        ("forged-reflow-line-past-history", usize::MAX),
        ("forged-reflow-line-out-of-order", 0),
        ("forged-reflow-line-at-bound", bound),
    ]
}

/// [`pending_reflow`] serialized with the line `line` added to the end of
/// its pending reflow's lines ([`forged_reflow_lines`]).
///
/// # Panics
///
/// If the screen has no reflow pending, or postcard does not write it as
/// the one field apart from the same screen with the reflow taken.
#[must_use]
pub fn pending_reflow_with_line(line: usize) -> Vec<u8> {
    let screen = pending_reflow();
    let mut taken = screen.clone();
    let mut reflow = taken.take_reflow().expect("a reflow pending");
    let with = postcard::to_allocvec(&screen).expect("a screen serializes");
    let without = postcard::to_allocvec(&taken).expect("a screen serializes");
    // The two are the same up to the reflow's tag (`Some`, `None`), and
    // after it the same again.
    let at = with
        .iter()
        .zip(&without)
        .take_while(|(a, b)| a == b)
        .count();
    let (head, tail) = (&without[..at], &without[at + 1..]);
    let encode = |reflow: &vt1k::Reflow| {
        let mut bytes = head.to_vec();
        bytes.extend(postcard::to_allocvec(&Some(reflow)).expect("a reflow serializes"));
        bytes.extend_from_slice(tail);
        bytes
    };
    assert_eq!(
        encode(&reflow),
        with,
        "the reflow is not where it was looked for"
    );
    reflow.lines.push(Some(line));
    encode(&reflow)
}

/// The pending reflow of a loaded screen, as [`Screen::take_reflow`]
/// documents it: the lines that fell off first, the new numbers in order,
/// each below the normal screen's history capacity and the tallest screen;
/// and a host counting the lines dropped from none can add the reflow's
/// `dropped` and then each line to it, as tmxr follows a reflow.
fn check_reflow(screen: &Screen) {
    let mut screen = screen.clone();
    let Some(reflow) = screen.take_reflow() else {
        return;
    };
    assert!(reflow.lines.is_sorted(), "a reflow's lines out of order");
    let most = screen
        .normal_screen_scrollback_capacity()
        .saturating_add(usize::from(u16::MAX));
    for &line in reflow.lines.iter().flatten() {
        assert!(line < most, "a reflow's line {line} past {most}");
        assert!(
            reflow.dropped.checked_add(line).is_some(),
            "a reflow's line {line} overflows after {} dropped",
            reflow.dropped
        );
    }
}

/// `screen` through serde (postcard) comes back equal: a screen the
/// parser left is one deserializing loads, whatever led to it.
fn check_reloads(screen: &Screen, after: &str) {
    let bytes = postcard::to_allocvec(screen).expect("a screen serializes");
    let again: Screen =
        postcard::from_bytes(&bytes).unwrap_or_else(|e| panic!("a screen refused {after}: {e}"));
    assert!(again == *screen, "a screen changed through serde {after}");
}

/// Any bytes as a snapshot (postcard) are refused or give a screen that
/// stays inside itself (`check_bounds`) with a pending reflow a host can
/// follow (`check_reflow`), and that serializes to one that loads equal to
/// it (`check_reloads`), and does all three again after more output (the
/// bytes after the snapshot's, with resizes it asks for), resizes, a view
/// scrolled back and the alternate screen shown and left: a loaded screen
/// the parser could not have made can load and be refused only later, which
/// checking after each step catches.
pub fn snapshot_load(data: &[u8]) {
    let Ok((screen, rest)) = postcard::take_from_bytes::<Screen>(data) else {
        return;
    };
    let check = |screen: &Screen, after: &str| {
        check_bounds(screen, false);
        check_reflow(screen);
        check_reloads(screen, after);
    };
    check(&screen, "once loaded");

    let mut p = Parser::from_screen_with_callbacks(screen, Host { one_column: false });
    p.process(rest);
    check(p.screen(), "after more output");
    p.screen_mut().set_scrollback(usize::MAX);
    check(p.screen(), "scrolled back");
    let (rows, cols) = p.screen().size();
    for (rows, cols) in [
        (rows.get().saturating_add(3), cols.get() / 2),
        (rows.get() / 2, cols.get().saturating_add(5)),
    ] {
        let n = |v: u16| NonZeroU16::new(v.clamp(1, 150)).unwrap_or(NonZeroU16::MIN);
        p.set_size(n(rows), n(cols));
        check(p.screen(), "after a resize");
        p.process(b"\x1b[?1049h\x1b[999Btext\r\n\x1b[?1049l\x1b[999Smore\r\n");
        check(p.screen(), "after the alternate screen");
    }
}
