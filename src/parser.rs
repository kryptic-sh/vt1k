//! Feeding a program's output to a [`Screen`].

use alloc::vec::Vec;

use unicode_width::UnicodeWidthChar as _;

use crate::Screen;
use crate::attrs::Attrs;
use crate::capture::RowContents;
use crate::grid::{Pos, Size};
use crate::idle::{Idle, unfinished_char_len};
use crate::screen::{
    MODE_ALTERNATE_SCREEN, MODE_APPLICATION_CURSOR, MODE_APPLICATION_KEYPAD, MODE_BRACKETED_PASTE,
    MODE_CURSOR_BLINK, MODE_CURSOR_VERY_VISIBLE, MODE_FOCUS, MODE_HIDE_CURSOR, MODE_INSERT,
    MODE_MOUSE_SGR, MODE_MOUSE_UTF8, MODE_NO_WRAP, MouseProtocolMode,
};
use crate::{Callbacks, Color, UnderlineStyle};

const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";
/// The selections OSC 52 may name.
const CLIPBOARD_SELECTOR: &[u8] = b"cpqs01234567";

/// A terminal: a [`Screen`] and the escape-sequence parser feeding it,
/// telling `CB` what the screen does not keep.
pub struct Parser<CB: Callbacks = ()> {
    parser: vte::Parser,
    /// The start of a UTF-8 character the last [`Parser::process`] ended
    /// in the middle of, kept back from vte until the next call (see
    /// [`Parser::process`]); `held_len` bytes of it.
    held: [u8; 3],
    held_len: usize,
    /// What vte holds, followed from the bytes it is given.
    idle: Idle,
    terminal: Terminal<CB>,
}

impl Parser {
    /// A screen of `rows` and `cols`, keeping up to `scrollback` rows of
    /// history.
    #[must_use]
    pub fn new(
        rows: core::num::NonZeroU16,
        cols: core::num::NonZeroU16,
        scrollback: usize,
    ) -> Self {
        Self::new_with_callbacks(rows, cols, scrollback, ())
    }

    /// A parser going on from `screen`, as [`Parser::from_screen_with_callbacks`].
    #[must_use]
    pub fn from_screen(screen: Screen) -> Self {
        Self::from_screen_with_callbacks(screen, ())
    }
}

impl Default for Parser {
    /// 24 rows of 80 columns, no history.
    fn default() -> Self {
        const ROWS: core::num::NonZeroU16 = core::num::NonZeroU16::new(24).unwrap();
        const COLS: core::num::NonZeroU16 = core::num::NonZeroU16::new(80).unwrap();
        Self::new(ROWS, COLS, 0)
    }
}

impl<CB: Callbacks> Parser<CB> {
    /// As [`Parser::new`], telling `callbacks`.
    pub fn new_with_callbacks(
        rows: core::num::NonZeroU16,
        cols: core::num::NonZeroU16,
        scrollback: usize,
        callbacks: CB,
    ) -> Self {
        Self::from_screen_with_callbacks(Screen::new(Size { rows, cols }, scrollback), callbacks)
    }

    /// A parser going on from `screen` (a deserialized one, say), telling
    /// `callbacks`. Its escape-sequence parser starts afresh, so output
    /// fed to it reads as it would have read after the output that gave
    /// `screen` only where that output left the parser idle
    /// ([`Parser::is_idle`]).
    pub fn from_screen_with_callbacks(screen: Screen, callbacks: CB) -> Self {
        Self {
            parser: vte::Parser::new(),
            held: [0; 3],
            held_len: 0,
            idle: Idle::default(),
            terminal: Terminal { screen, callbacks },
        }
    }

    /// No escape sequence and no UTF-8 character is open: the output so far
    /// ended where a parser built afresh from the screen
    /// ([`Parser::from_screen_with_callbacks`]) reads what follows as this
    /// one would. vte keeps its state to itself, so it is followed from
    /// the bytes vte is given (a transcription of vte's state machine).
    #[must_use]
    pub const fn is_idle(&self) -> bool {
        self.held_len == 0 && self.idle.is_idle()
    }

    /// Feed `bytes` of output. Output cut anywhere across calls reads as
    /// it would in one call.
    pub fn process(&mut self, bytes: &[u8]) {
        // vte 0.15 carries a character cut off at the end of one call into
        // the next itself, but loses bytes doing so: when the carried bytes
        // and the next call's first few decode as more than one character,
        // it prints only the first and skips the rest (and it prints a C1
        // control completed that way instead of executing it). So the start
        // of a character cut off at the end is held back here and handed to
        // vte with the next call, and vte only ever sees whole characters
        // at its calls' ends.
        //
        // Holding bytes back only delays them, never reorders them, so it
        // is the same in every vte state: in the ground state they would
        // have printed nothing until the character was complete, and inside
        // an escape sequence, CSI, OSC or DCS vte only collects bytes 0x80
        // and up (an OSC's), drops them, or ends a DCS on 0x9C (which vt1k
        // ignores), one byte at a time, so they act the same a call later.
        //
        // vte can still carry one character itself: one cut off just before
        // the held bytes, which the held bytes' first (a lead byte, never a
        // continuation) then make invalid. vte prints a single U+FFFD for it
        // on the next call, as it does when the two arrive together.
        if self.held_len == 0 {
            self.advance(bytes);
        } else {
            let mut joined = Vec::with_capacity(self.held_len + bytes.len());
            joined.extend_from_slice(&self.held[..self.held_len]);
            joined.extend_from_slice(bytes);
            self.held_len = 0;
            self.advance(&joined);
        }
    }

    /// `bytes` to vte, but for a character they end in the middle of,
    /// which is held for the next call.
    fn advance(&mut self, bytes: &[u8]) {
        let cut = bytes.len() - unfinished_char_len(bytes);
        self.idle.advance(&bytes[..cut]);
        self.parser.advance(&mut self.terminal, &bytes[..cut]);
        let tail = &bytes[cut..];
        self.held[..tail.len()].copy_from_slice(tail);
        self.held_len = tail.len();
    }

    /// Resize, telling the callbacks of each row the history loses.
    pub fn set_size(&mut self, rows: core::num::NonZeroU16, cols: core::num::NonZeroU16) {
        let callbacks = core::cell::RefCell::new(&mut self.terminal.callbacks);
        self.terminal.screen.resize(
            Size { rows, cols },
            |row| callbacks.borrow_mut().on_scroll(row, false),
            |row| callbacks.borrow_mut().on_scroll(row, true),
        );
    }

    #[must_use]
    pub const fn screen(&self) -> &Screen {
        &self.terminal.screen
    }

    pub const fn screen_mut(&mut self) -> &mut Screen {
        &mut self.terminal.screen
    }

    pub const fn callbacks(&self) -> &CB {
        &self.terminal.callbacks
    }

    pub const fn callbacks_mut(&mut self) -> &mut CB {
        &mut self.terminal.callbacks
    }

    pub const fn screen_and_callbacks_mut(&mut self) -> (&mut Screen, &mut CB) {
        (&mut self.terminal.screen, &mut self.terminal.callbacks)
    }
}

/// The screen and callbacks together, as the parser drives them.
struct Terminal<CB: Callbacks> {
    screen: Screen,
    callbacks: CB,
}

impl<CB: Callbacks> Terminal<CB> {
    /// What a row lost off the top tells the callbacks: the screen's own
    /// rows count as the alternate screen's while it shows.
    fn on_row(alternate: bool, callbacks: &mut CB) -> impl FnMut(RowContents<'_>) + '_ {
        move |row| callbacks.on_scroll(row, alternate)
    }

    fn alternate(&self) -> bool {
        self.screen.mode(MODE_ALTERNATE_SCREEN)
    }

    /// How many columns `c` takes, or `None` where it is not drawn: a
    /// control character, one wider than the screen, or a combining one
    /// with nothing before it.
    fn char_width(&self, c: char) -> Option<u16> {
        let pos = self.screen.grid().pos();
        let cols = self.screen.grid().size().cols();
        let width = match c.width() {
            None if u32::from(c) < 256 => return None,
            width => width.unwrap_or(1),
        };
        // Triple width (U+17D8) is drawn as double.
        let width = u16::try_from(width.min(2)).unwrap_or(2);
        if width > cols || (width == 0 && pos.col == 0) {
            return None;
        }
        Some(width)
    }

    /// Whether a character `width` wide written past the row's end marks
    /// the row as wrapping: only when its last column holds something, as
    /// tmux decides.
    fn should_wrap(&self, width: u16) -> bool {
        let pos = self.screen.grid().pos();
        let cols = self.screen.grid().size().cols();
        pos.col + width > cols
            && self
                .screen
                .grid()
                .drawing_cell(Pos {
                    row: pos.row,
                    col: cols - 1,
                })
                .is_some_and(|c| c.has_contents() || c.is_wide_continuation())
    }

    fn text(&mut self, c: char) {
        let pos = self.screen.grid().pos();
        let attrs = self.screen.attrs;
        let Some(width) = self.char_width(c) else {
            return;
        };
        let mut base;
        let was_wide;
        if width > 0 {
            let cols = self.screen.grid().size().cols();
            let autowrap = self.screen.autowrap();
            // Without autowrap a wide character that does not fit is left
            // out, as tmux's screen_write_cell.
            if !autowrap && width > 1 && (pos.col != cols && pos.col + width > cols) {
                return;
            }
            if self.screen.mode(MODE_INSERT) {
                let col = pos.col;
                if let Some(row) = self.screen.grid_mut().drawing_row_mut(pos.row) {
                    row.insert(col, width);
                }
            }
            if autowrap {
                let wrap = self.should_wrap(width);
                let on_row = Self::on_row(self.alternate(), &mut self.callbacks);
                self.screen.grid_mut().col_wrap(width, wrap, on_row);
            } else if pos.col + width > cols {
                return;
            }
            base = self.screen.grid().pos();
            was_wide = self.cell(base).is_wide();
            let link = self.screen.link;
            if let Some(cell) = self.cell_mut(base) {
                cell.set(c, attrs);
                cell.set_link(link);
            }
            self.screen.last_char = Some(c);
            if autowrap {
                self.screen.grid_mut().col_inc(width);
            } else {
                // The cursor sticks at the last column (`col_set` keeps it
                // on the row), as tmux's.
                self.screen.grid_mut().col_set(base.col + width);
            }
        } else {
            // A character combining with the one before the cursor (the
            // last one, where a widened character left the cursor past it).
            let cols = self.screen.grid().size().cols();
            base = Pos {
                row: pos.row,
                col: (pos.col - 1).min(cols - 1),
            };
            if base.col > 0 && self.cell(base).is_wide_continuation() {
                base.col -= 1;
            }
            was_wide = self.cell(base).is_wide();
            if let Some(cell) = self.cell_mut(base) {
                cell.append(c);
            }
            if !was_wide && self.cell(base).is_wide() {
                if base.col + 1 < cols {
                    // It takes the next column too: the cursor goes past it.
                    self.screen.grid_mut().col_inc(1);
                } else if let Some(cell) = self.cell_mut(base) {
                    // In the last column, with no room for a second half, it
                    // stays there one column wide and what follows wraps, as
                    // tmux 3.8's (vt100 moves it to the next row, which on a
                    // screen's bottom row left half a character).
                    cell.set_wide(false);
                }
            }
        }
        let is_wide = self.cell(base).is_wide();
        self.text_cleanup(base, was_wide, is_wide);
    }

    /// After a character went into `base`, the wide characters around it it
    /// broke cleared, and a new wide one's second half marked.
    fn text_cleanup(&mut self, base: Pos, was_wide: bool, is_wide: bool) {
        let cols = self.screen.grid().size().cols();
        let attrs = self.screen.attrs;
        let link = self.screen.link;
        if base.col > 0
            && let Some(prev) = self.cell_mut(Pos {
                row: base.row,
                col: base.col - 1,
            })
            && prev.is_wide()
        {
            let a = *prev.attrs();
            prev.clear(a);
        }
        let next = Pos {
            row: base.row,
            col: base.col + 1,
        };
        if was_wide
            && !is_wide
            && let Some(cell) = self.cell_mut(next)
        {
            cell.set(' ', attrs);
        }
        if !was_wide
            && is_wide
            && let Some(cell) = self.cell_mut(next)
        {
            let next_was_wide = cell.is_wide();
            cell.clear(Attrs::new());
            cell.set_wide_continuation(true);
            cell.set_link(link);
            if next_was_wide {
                if let Some(cell) = self.cell_mut(Pos {
                    row: base.row,
                    col: base.col + 2,
                }) {
                    cell.clear(attrs);
                }
                if base.col + 2 == cols - 1
                    && let Some(row) = self.screen.grid_mut().drawing_row_mut(base.row)
                {
                    row.wrap(false);
                }
            }
        }
    }

    /// The cell at `pos`, a blank one off the grid (see [`Self::cell_mut`]).
    fn cell(&self, pos: Pos) -> &crate::Cell {
        self.screen.grid().drawing_cell(pos).unwrap_or(&BLANK)
    }

    /// The cell at `pos`. Off the grid only where a character widened by
    /// what combined with it no longer fits its row (vt100 panics there);
    /// what would have gone there is then left out.
    fn cell_mut(&mut self, pos: Pos) -> Option<&mut crate::Cell> {
        self.screen.grid_mut().drawing_cell_mut(pos)
    }

    fn lf(&mut self) {
        let on_row = Self::on_row(self.alternate(), &mut self.callbacks);
        self.screen.grid_mut().row_inc_scroll(1, on_row);
    }

    /// A full reset (`ESC c`): a new screen, which keeps the cursor's
    /// shape (not its blinking) and the cursor 1049 saved, as tmux's, and
    /// what the host set of it (reflow, whether the alternate screen may be
    /// used). It takes the size of the screen in view, the one the host
    /// last set: while the alternate screen shows after a resize with
    /// reflow on, the normal screen still has its old size.
    fn ris(&mut self) {
        let size = self.screen.grid().size();
        let history = self.screen.grid.history_capacity();
        let old = core::mem::replace(&mut self.screen, Screen::new(size, history));
        self.screen.cursor_style = old.cursor_style;
        self.screen.alternate_saved = old.alternate_saved;
        self.screen.set_reflow(old.reflow());
        self.screen.set_alternate_allowed(old.alternate_allowed());
    }

    /// REP as tmux's: the character printed just before, `count` more
    /// times, no more than the columns left of the cursor's row.
    fn rep(&mut self, count: u16) {
        if let Some(c) = self.screen.last_char {
            let left = self
                .screen
                .grid()
                .size()
                .cols
                .get()
                .saturating_sub(self.screen.grid().pos().col);
            for _ in 0..count.min(left) {
                self.text(c);
            }
        }
    }

    fn ed(&mut self, mode: u16) -> bool {
        let attrs = self.screen.attrs;
        match mode {
            0 => self.screen.grid_mut().erase_all_forward(attrs),
            1 => self.screen.grid_mut().erase_all_backward(attrs),
            2 => self.screen.grid_mut().erase_all(attrs),
            3 => {
                let on_row = Self::on_row(self.alternate(), &mut self.callbacks);
                self.screen.grid_mut().erase_all_history(on_row);
            }
            _ => return false,
        }
        true
    }

    fn el(&mut self, mode: u16) -> bool {
        let attrs = self.screen.attrs;
        match mode {
            0 => self.screen.grid_mut().erase_row_forward(attrs),
            1 => self.screen.grid_mut().erase_row_backward(attrs),
            2 => self.screen.grid_mut().erase_row(attrs),
            _ => return false,
        }
        true
    }

    /// `CSI ? … h` / `l`: each parameter set or reset, the callbacks told of
    /// each one not handled (with the whole sequence).
    fn dec_mode(&mut self, params: &vte::Params, set: bool, unhandled: &mut impl FnMut(&mut Self)) {
        for param in params {
            let screen = &mut self.screen;
            match (param, set) {
                ([7], true) => screen.clear_mode(MODE_NO_WRAP),
                ([7], false) => screen.set_mode(MODE_NO_WRAP),
                ([1], true) => screen.set_mode(MODE_APPLICATION_CURSOR),
                ([1], false) => screen.clear_mode(MODE_APPLICATION_CURSOR),
                ([6], on) => screen.grid_mut().set_origin_mode(on),
                // X10 mouse mode, which tmux does not take.
                ([9], _) => {}
                ([12], true) => screen.set_mode(MODE_CURSOR_BLINK),
                ([12], false) => screen.clear_mode(MODE_CURSOR_BLINK),
                ([25], true) => screen.clear_mode(MODE_HIDE_CURSOR),
                ([25], false) => screen.set_mode(MODE_HIDE_CURSOR),
                ([mode @ (47 | 1047 | 1049)], true) => screen.alternate_on(*mode),
                ([mode @ (47 | 1047 | 1049)], false) => {
                    screen.alternate_off(*mode, Self::on_row(false, &mut self.callbacks));
                }
                // The mouse modes as tmux's input_csi_dispatch_sm_private /
                // _rm_private: setting 1001 is not taken, and resetting any of
                // 1000 to 1003 stops whichever is set.
                ([1000], true) => screen.mouse_protocol_mode = MouseProtocolMode::PressRelease,
                ([1001], true) => {}
                ([1002], true) => screen.mouse_protocol_mode = MouseProtocolMode::ButtonMotion,
                ([1003], true) => screen.mouse_protocol_mode = MouseProtocolMode::AnyMotion,
                ([1000..=1003], false) => screen.mouse_protocol_mode = MouseProtocolMode::None,
                ([1004], true) => screen.set_mode(MODE_FOCUS),
                ([1004], false) => screen.clear_mode(MODE_FOCUS),
                ([1005], true) => screen.set_mode(MODE_MOUSE_UTF8),
                ([1005], false) => screen.clear_mode(MODE_MOUSE_UTF8),
                ([1006], true) => screen.set_mode(MODE_MOUSE_SGR),
                ([1006], false) => screen.clear_mode(MODE_MOUSE_SGR),
                ([2004], true) => screen.set_mode(MODE_BRACKETED_PASTE),
                ([2004], false) => screen.clear_mode(MODE_BRACKETED_PASTE),
                _ => unhandled(self),
            }
        }
    }

    /// `CSI … m`, as vt100 reads it: a parameter not understood is told
    /// to the callbacks (with the whole sequence) and the rest still apply;
    /// a colour too large for a byte, or one's parameters cut short, ends
    /// the sequence there.
    fn sgr(&mut self, params: &vte::Params, unhandled: &mut impl FnMut(&mut Self)) {
        if params.is_empty() {
            self.screen.attrs = Attrs::new();
            return;
        }
        let byte = |n: u16| u8::try_from(n).ok();
        let mut iter = params.iter();
        while let Some(param) = iter.next() {
            let attrs = &mut self.screen.attrs;
            match param {
                [0] => *attrs = Attrs::new(),
                [1] => attrs.set_bold(),
                [2] => attrs.set_dim(),
                [3] => attrs.set_italic(true),
                [4] => attrs.set_underline_style(UnderlineStyle::Single),
                // 4:0 stops the underline, 4:1 to 4:5 choose its style.
                [4, style] => {
                    if let Some(style) = UnderlineStyle::from_sgr(*style) {
                        attrs.set_underline_style(style);
                    }
                }
                [5 | 6] => attrs.set_blink(true),
                [7] => attrs.set_inverse(true),
                [8] => attrs.set_hidden(true),
                [9] => attrs.set_strikethrough(true),
                [21] => attrs.set_underline_style(UnderlineStyle::Double),
                [22] => attrs.set_normal_intensity(),
                [23] => attrs.set_italic(false),
                [24] => attrs.set_underline_style(UnderlineStyle::None),
                [25] => attrs.set_blink(false),
                [27] => attrs.set_inverse(false),
                [28] => attrs.set_hidden(false),
                [29] => attrs.set_strikethrough(false),
                [53] => attrs.set_overline(true),
                [55] => attrs.set_overline(false),
                [n @ 30..=37] => attrs.fg = Color::Idx((n - 30) as u8),
                [39] => attrs.fg = Color::Default,
                [n @ 40..=47] => attrs.bg = Color::Idx((n - 40) as u8),
                [49] => attrs.bg = Color::Default,
                [59] => attrs.ul = Color::Default,
                [n @ 90..=97] => attrs.fg = Color::Idx((n - 82) as u8),
                [n @ 100..=107] => attrs.bg = Color::Idx((n - 92) as u8),
                [which @ (38 | 48 | 58), rest @ ..] => {
                    let colour = match rest {
                        // The colon forms, with or without the colour space.
                        [2, r, g, b] | [2, _, r, g, b] => match (byte(*r), byte(*g), byte(*b)) {
                            (Some(r), Some(g), Some(b)) => Color::Rgb(r, g, b),
                            _ => return,
                        },
                        [5, i] => match byte(*i) {
                            Some(i) => Color::Idx(i),
                            None => return,
                        },
                        // The semicolon form: the rest in the parameters
                        // after it.
                        [] => {
                            let kind = iter.next();
                            let mut next = || match iter.next() {
                                Some(&[n]) => byte(n),
                                _ => None,
                            };
                            match kind {
                                Some(&[2]) => match (next(), next(), next()) {
                                    (Some(r), Some(g), Some(b)) => Color::Rgb(r, g, b),
                                    _ => return,
                                },
                                Some(&[5]) => match next() {
                                    Some(i) => Color::Idx(i),
                                    None => return,
                                },
                                None => return,
                                Some(_) => {
                                    unhandled(self);
                                    return;
                                }
                            }
                        }
                        _ => {
                            unhandled(self);
                            continue;
                        }
                    };
                    let attrs = &mut self.screen.attrs;
                    match which {
                        38 => attrs.fg = colour,
                        48 => attrs.bg = colour,
                        _ => attrs.ul = colour,
                    }
                }
                _ => unhandled(self),
            }
        }
    }
}

static BLANK: crate::Cell = crate::Cell::new();

impl<CB: Callbacks> vte::Perform for Terminal<CB> {
    fn print(&mut self, c: char) {
        if c == '\u{fffd}' || ('\u{80}'..'\u{a0}').contains(&c) {
            self.callbacks.unhandled_char(&mut self.screen, c);
        } else {
            self.text(c);
        }
    }

    fn execute(&mut self, b: u8) {
        // REP repeats only a character with nothing after it, as tmux's
        // INPUT_LAST, which every control, escape, CSI and string clears.
        self.screen.last_char = None;
        match b {
            7 => self.callbacks.audible_bell(&mut self.screen),
            8 => self.screen.grid_mut().col_dec(1),
            9 => self.screen.tab(),
            10..=12 => self.lf(),
            13 => self.screen.grid_mut().col_set(0),
            // Shift in and out: character sets are not kept, but they are
            // not errors either.
            14 | 15 => {}
            _ => self.callbacks.unhandled_control(&mut self.screen, b),
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, b: u8) {
        self.screen.last_char = None;
        if let Some(&i) = intermediates.first() {
            self.callbacks.unhandled_escape(
                &mut self.screen,
                Some(i),
                intermediates.get(1).copied(),
                b,
            );
            return;
        }
        match b {
            b'7' => self.screen.save_cursor(),
            b'8' => self.screen.restore_cursor(),
            b'=' => self.screen.set_mode(MODE_APPLICATION_KEYPAD),
            b'>' => self.screen.clear_mode(MODE_APPLICATION_KEYPAD),
            b'M' => self.screen.grid_mut().row_dec_scroll(1),
            b'c' => self.ris(),
            b'H' => self.screen.set_tab(true),
            b'g' => self.callbacks.visual_bell(&mut self.screen),
            _ => self
                .callbacks
                .unhandled_escape(&mut self.screen, None, None, b),
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, intermediates: &[u8], _ignore: bool, c: char) {
        // Every CSI forgets the last character; REP uses it first.
        let last = self.screen.last_char.take();
        let all: Vec<&[u16]> = params.iter().collect();
        let i1 = intermediates.first().copied();
        let i2 = intermediates.get(1).copied();
        let mut unhandled = |t: &mut Self| {
            t.callbacks.unhandled_csi(&mut t.screen, i1, i2, &all, c);
        };
        let one = |default: u16| first(params, 0).filter(|&n| n != 0).unwrap_or(default);
        match (i1, c) {
            // A parameter that is not a plain number ignores these, as tmux's
            // input_get.
            (None, 'r' | 'L' | 'M') | (Some(b' '), 'q') if params.iter().any(|p| p.len() > 1) => {}
            (None, '@') => self.screen.grid_mut().insert_cells(one(1)),
            (None, 'A') => self.screen.grid_mut().row_dec_clamp(one(1)),
            (None, 'B') => self.screen.grid_mut().row_inc_clamp(one(1)),
            (None, 'C') => self.screen.grid_mut().col_inc_clamp(one(1)),
            (None, 'D') => self.screen.grid_mut().col_dec(one(1)),
            (None, 'E') => {
                let grid = self.screen.grid_mut();
                grid.col_set(0);
                grid.row_inc_clamp(one(1));
            }
            (None, 'F') => {
                let grid = self.screen.grid_mut();
                grid.col_set(0);
                grid.row_dec_clamp(one(1));
            }
            (None, 'G' | '`') => self.screen.grid_mut().col_set(one(1) - 1),
            // A count that is not a plain number is ignored, as tmux's
            // input_get.
            (None, 'Z') => {
                if params.iter().all(|p| p.len() == 1) {
                    self.screen.back_tab(one(1));
                }
            }
            // TBC: tmux clears the stop at the cursor (0) or all (3).
            (None, 'g') => match first(params, 0).unwrap_or(0) {
                0 => self.screen.set_tab(false),
                3 => self.screen.clear_tabs(),
                _ => unhandled(self),
            },
            (None, 'H' | 'f') => {
                let row = first(params, 0).filter(|&n| n != 0).unwrap_or(1);
                let col = first(params, 1).filter(|&n| n != 0).unwrap_or(1);
                self.screen.grid_mut().set_pos(Pos {
                    row: row - 1,
                    col: col - 1,
                });
            }
            (None | Some(b'?'), 'J') => {
                if !self.ed(one(0)) {
                    unhandled(self);
                }
            }
            (None | Some(b'?'), 'K') => {
                if !self.el(one(0)) {
                    unhandled(self);
                }
            }
            (None, 'L') => self.screen.grid_mut().insert_lines(one(1)),
            (None, 'M') => self.screen.grid_mut().delete_lines(one(1)),
            (None, 'P') => self.screen.grid_mut().delete_cells(one(1)),
            (None, 'S') => {
                let on_row = Self::on_row(self.alternate(), &mut self.callbacks);
                self.screen.grid_mut().scroll_up(one(1), on_row);
            }
            (None, 'T') => self.screen.grid_mut().scroll_down(one(1)),
            (None, 'X') => {
                let attrs = self.screen.attrs;
                self.screen.grid_mut().erase_cells(one(1), attrs);
            }
            // A count that is not a plain number is ignored, as tmux's
            // input_get.
            (None, 'b') => {
                if params.iter().all(|p| p.len() == 1) {
                    self.screen.last_char = last;
                    self.rep(one(1));
                    self.screen.last_char = None;
                }
            }
            // SCP and RCP, as tmux's: the cursor and attributes saved and
            // restored as `ESC 7` and `ESC 8` do.
            (None, 's') => self.screen.save_cursor(),
            (None, 'u') => self.screen.restore_cursor(),
            (None, 'd') => self.screen.grid_mut().row_set(one(1) - 1),
            (None, 'm') => self.sgr(params, &mut unhandled),
            (None, 'r') => {
                let rows = self.screen.grid().size().rows();
                let top = first(params, 0).filter(|&n| n != 0).unwrap_or(1);
                let bottom = first(params, 1).filter(|&n| n != 0).unwrap_or(rows);
                self.screen
                    .grid_mut()
                    .set_scroll_region(top - 1, bottom - 1);
            }
            (None, 't') if first(params, 0) == Some(8) => {
                let (rows, cols) = self.screen.size();
                let rows = first(params, 1).unwrap_or_else(|| rows.get());
                let cols = first(params, 2).unwrap_or_else(|| cols.get());
                self.callbacks.resize(&mut self.screen, (rows, cols));
            }
            // SM / RM: insert mode the only one kept; the callbacks are told
            // of each other parameter.
            (None, 'h' | 'l') => {
                for param in params {
                    let mode = match param {
                        [4] => MODE_INSERT,
                        // 34 reset makes the cursor very visible, as tmux's.
                        [34] => MODE_CURSOR_VERY_VISIBLE,
                        _ => {
                            unhandled(self);
                            continue;
                        }
                    };
                    if (c == 'h') == (mode == MODE_INSERT) {
                        self.screen.set_mode(mode);
                    } else {
                        self.screen.clear_mode(mode);
                    }
                }
            }
            (Some(b'?'), 'h') => self.dec_mode(params, true, &mut unhandled),
            (Some(b'?'), 'l') => self.dec_mode(params, false, &mut unhandled),
            // DECSCUSR: the shape, and an odd one blinks, as tmux's.
            (Some(b' '), 'q') => match crate::screen::CursorStyle::from_decscusr(one(0)) {
                Some(style) => {
                    self.screen.cursor_style = style;
                    if one(0) % 2 == 1 {
                        self.screen.set_mode(MODE_CURSOR_BLINK);
                    } else {
                        self.screen.clear_mode(MODE_CURSOR_BLINK);
                    }
                }
                None => unhandled(self),
            },
            // Any other `SP` final is told without its intermediates.
            (Some(b' '), _) => {
                self.callbacks
                    .unhandled_csi(&mut self.screen, None, None, &all, c);
            }
            (None, _) => {
                self.callbacks
                    .unhandled_csi(&mut self.screen, None, None, &all, c);
            }
            (Some(b'?'), _) => {
                self.callbacks
                    .unhandled_csi(&mut self.screen, Some(b'?'), i2, &all, c);
            }
            _ => unhandled(self),
        }
    }

    fn hook(&mut self, _params: &vte::Params, _intermediates: &[u8], _ignore: bool, _action: char) {
        self.screen.last_char = None;
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        self.screen.last_char = None;
        match params {
            [b"0", s] => {
                self.callbacks.set_window_icon_name(&mut self.screen, s);
                self.callbacks.set_window_title(&mut self.screen, s);
            }
            [b"1", s] => self.callbacks.set_window_icon_name(&mut self.screen, s),
            [b"2", s] => self.callbacks.set_window_title(&mut self.screen, s),
            // The URI may hold `;`, which splits it into parameters here.
            [b"8", link, uri @ ..] if !uri.is_empty() => {
                let uri = uri.join(&b';');
                self.screen.set_hyperlink(link, &uri);
            }
            [b"52", ty, data] if ty.iter().all(|c| CLIPBOARD_SELECTOR.contains(c)) => {
                if *data == b"?" {
                    self.callbacks.paste_from_clipboard(&mut self.screen, ty);
                } else if data.iter().all(|c| BASE64.contains(c)) {
                    self.callbacks.copy_to_clipboard(&mut self.screen, ty, data);
                } else {
                    self.callbacks.unhandled_osc(&mut self.screen, params);
                }
            }
            _ => self.callbacks.unhandled_osc(&mut self.screen, params),
        }
    }
}

/// Parameter `i`'s first value, if given.
fn first(params: &vte::Params, i: usize) -> Option<u16> {
    params.iter().nth(i).and_then(|p| p.first().copied())
}
