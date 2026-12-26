//! [`Screen`] serialized and deserialized, with the `serde` feature.

use alloc::vec::Vec;

use unicode_width::UnicodeWidthChar as _;

use super::{
    CursorStyle,
    Links,
    MODE_ALTERNATE_SCREEN,
    MODES,
    MouseProtocolMode,
    Screen,
};
use crate::attrs::Attrs;
use crate::grid::{
    Grid,
    Reflow,
};

/// [`Screen`]'s fields as they are serialized, in order; serde's remote
/// derive builds a `Screen` from them, so the two lists cannot drift.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Screen", rename = "Screen")]
struct Fields {
    grid: Grid,
    alternate_grid: Grid,
    attrs: Attrs,
    saved_attrs: Attrs,
    link: u16,
    hyperlinks: Links,
    reflow: bool,
    reflowed: Option<Reflow>,
    modes: u16,
    mouse_protocol_mode: MouseProtocolMode,
    cursor_style: CursorStyle,
    last_char: Option<char>,
    tabs: Vec<bool>,
    alternate_saved: Option<(u16, u16)>,
    alternate_saved_attrs: Attrs,
    alternate_allowed: bool,
}

impl serde::Serialize for Screen {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Fields::serialize(self, serializer)
    }
}

/// Refuses what no screen could hold, as [`Screen`] says.
impl<'de> serde::Deserialize<'de> for Screen {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut screen = Fields::deserialize(deserializer)?;
        screen.check().map_err(serde::de::Error::custom)?;
        screen.grid.restore_view();
        Ok(screen)
    }
}

impl Screen {
    /// It is a screen the parser could have left: each grid as
    /// [`Grid::check`] wants it, the history the normal screen's alone, the
    /// alternate screen's rows there while it shows, the two screens the
    /// same size (but while the alternate screen shows with reflow on,
    /// which resizes the normal screen only once it goes), a pending reflow
    /// one a reflow of the normal screen could have given ([`Reflow::check`]:
    /// a host takes it to move its own line numbers, so each new number is
    /// below the history's capacity plus `u16::MAX`, the tallest screen
    /// ([`Reflow::MOST`]), which still lets one past the lines the screen
    /// holds reach it), a tab stop flag a column, the pen's hyperlink one
    /// it holds, the links as [`Screen::check_links`] wants them, attributes
    /// and modes the program can set, and a last character (for REP) that
    /// takes columns.
    ///
    /// Screens the parser can leave are refused all the same, and make a
    /// host replay instead: the two screens' sizes apart with reflow off,
    /// which turning reflow off while the alternate screen shows after a
    /// resize leads to, whether it still shows or has gone. `alternate_off`
    /// resizes the normal screen only with reflow on, so once the alternate
    /// screen goes the tab stops are not as many as the normal screen's
    /// columns, and a tab or back tab panics
    /// (docs/backlog/alternate-screen-resize.md). Loading the state before
    /// that would let more output reach the panic.
    fn check(&self) -> Result<(), &'static str> {
        self.grid.check()?;
        self.alternate_grid.check()?;
        if !self.grid.has_history() || self.alternate_grid.has_history() {
            return Err("a history is on the wrong screen");
        }
        if let Some(reflow) = &self.reflowed {
            reflow.check(self.grid.history_capacity())?;
        }
        let alternate = self.mode(MODE_ALTERNATE_SCREEN);
        if alternate && !self.alternate_grid.has_rows() {
            return Err("the alternate screen shows with no rows");
        }
        if self.grid.size() != self.alternate_grid.size() && !(alternate && self.reflow) {
            return Err("the screens are not the same size");
        }
        if self.tabs.len() != usize::from(self.alternate_grid.size().cols()) {
            return Err("the tab stops are not as many as the columns");
        }
        if self.link != 0 && self.hyperlinks.get(self.link).is_none() {
            return Err("the pen's hyperlink is not one the screen holds");
        }
        self.check_links()?;
        for attrs in [self.attrs, self.saved_attrs, self.alternate_saved_attrs] {
            attrs.check()?;
        }
        if self.modes & !MODES != 0 {
            return Err("a mode no program can set");
        }
        // As `Terminal::char_width` measures what it writes: a control has
        // no width, anything else unknown takes one column.
        if let Some(c) = self.last_char
            && match c.width() {
                None => u32::from(c) < 256,
                Some(width) => width == 0,
            }
        {
            return Err("the last character takes no columns");
        }
        Ok(())
    }
}

/// Each invariant [`Screen::check`] holds, broken in a screen that is
/// otherwise real, and refused on the way back in; those of the types under
/// it are broken in their own modules' tests, whose fields only they can
/// reach.
#[cfg(test)]
mod tests {
    use core::num::NonZeroU16;

    use super::{
        MODE_ALTERNATE_SCREEN,
        Reflow,
        Screen,
    };
    use crate::Parser;
    use crate::grid::Size;

    /// A screen with history and the alternate screen shown once.
    fn screen() -> Screen {
        let n = |v| NonZeroU16::new(v).unwrap();
        let mut p = Parser::new(n(3), n(8), 4);
        p.process(b"\x1b[31;1mred\x1b[m\r\none\r\ntwo\r\nthree\r\n");
        p.process(b"\x1b[?1049h\x1b[?1049l");
        p.screen().clone()
    }

    fn reload(screen: &Screen) -> Result<Screen, postcard::Error> {
        postcard::from_bytes(&postcard::to_allocvec(screen).unwrap())
    }

    /// How a screen is broken, and the refusal that names it.
    type Break = (fn(&mut Screen), &'static str);

    /// The screen as it is loads, so each refusal below is its one change.
    #[test]
    fn the_screen_unbroken_loads() {
        let s = screen();
        assert!(s.scrollback_len() > 0 && s.alternate_grid.has_rows());
        assert_eq!(s.check(), Ok(()));
        assert_eq!(reload(&s).unwrap(), s);
    }

    #[test]
    fn a_broken_screen_is_refused() {
        let attrs = "attributes no SGR gives";
        let breaks: &[Break] = &[
            // One of a grid's own, to show they are checked.
            (|s| s.grid.col_inc(9), "a cursor is outside its grid"),
            (
                |s| s.alternate_grid = s.grid.clone(),
                "a history is on the wrong screen",
            ),
            (
                |s| {
                    s.alternate_grid = crate::grid::Grid::new(s.grid.size(), None);
                    s.set_mode(MODE_ALTERNATE_SCREEN);
                },
                "the alternate screen shows with no rows",
            ),
            (
                |s| {
                    let rows = NonZeroU16::new(2).unwrap();
                    let cols = s.grid.size().cols;
                    s.alternate_grid.set_size(Size { rows, cols }, |_| {});
                },
                "the screens are not the same size",
            ),
            (
                |s| s.tabs.push(false),
                "the tab stops are not as many as the columns",
            ),
            (
                |s| s.link = 1,
                "the pen's hyperlink is not one the screen holds",
            ),
            (|s| s.attrs.mode = 1 << 15, attrs),
            (|s| s.saved_attrs.mode = 1 << 15, attrs),
            (|s| s.alternate_saved_attrs.mode = 1 << 15, attrs),
            (|s| s.modes = 1 << 15, "a mode no program can set"),
            (
                |s| s.last_char = Some('\u{301}'),
                "the last character takes no columns",
            ),
            (
                |s| s.last_char = Some('\u{85}'),
                "the last character takes no columns",
            ),
        ];
        for (i, (break_it, why)) in breaks.iter().enumerate() {
            let mut s = screen();
            break_it(&mut s);
            assert_eq!(s.check(), Err(*why), "break {i}");
            assert!(reload(&s).is_err(), "break {i} loaded");
        }
    }

    /// An alternate screen never shown (the program may not switch to it)
    /// keeps its rowless grid as a new one through output and resizes, and
    /// loads; with its cursor moved off the top left, as no parser moves it,
    /// it is refused at once: loaded, a resize to fewer rows would leave the
    /// cursor past them, and the screen refused only from then on (as tmxr's
    /// fuzzer found it, from 4x9 to 7x4 to 2x14).
    #[test]
    fn an_alternate_screen_never_shown_loads_only_as_a_new_one() {
        let n = |v| NonZeroU16::new(v).unwrap();
        let mut p = Parser::new(n(4), n(9), 4);
        p.screen_mut().set_alternate_allowed(false);
        p.process(b"one\r\ntwo\r\n\x1b[?1049h\x1b[3;5Hthree\x1b[?1049l");
        for (rows, cols) in [(7, 4), (2, 14)] {
            p.set_size(n(rows), n(cols));
            p.process(b"\x1b[?1049h\x1b[999Btext\r\n\x1b[?1049l\x1b[999Smore\r\n");
            let s = p.screen();
            assert!(!s.alternate_grid.has_rows());
            assert_eq!(reload(s).unwrap(), *s, "{rows}x{cols}");
        }

        let mut s = Parser::new(n(4), n(9), 4).screen().clone();
        s.set_alternate_allowed(false);
        s.alternate_grid
            .put_pos(crate::grid::Pos { row: 2, col: 0 });
        assert_eq!(s.check(), Err("a grid without rows is not as a new one"));
        assert!(reload(&s).is_err());
    }

    /// The screens' sizes differ, resized with reflow on while the
    /// alternate screen shows: they load while it shows with reflow on, and
    /// are refused once reflow is off, while it still shows and once it has
    /// gone, as leaving it then makes a tab panic.
    #[test]
    fn screens_of_two_sizes_load_only_while_the_alternate_screen_shows_with_reflow() {
        let mut s = screen();
        s.set_reflow(true);
        s.alternate_on(1049);
        s.set_size(NonZeroU16::new(2).unwrap(), NonZeroU16::new(5).unwrap());
        assert_ne!(s.grid.size(), s.alternate_grid.size());
        assert_eq!(reload(&s).unwrap(), s);
        s.set_reflow(false);
        assert_eq!(s.check(), Err("the screens are not the same size"));
        assert!(reload(&s).is_err());
        s.alternate_off(1049);
        assert!(!s.alternate_screen());
        assert_eq!(s.check(), Err("the screens are not the same size"));
    }

    /// A screen with a reflow pending that dropped lines off its history:
    /// its lines made taller by narrowing.
    fn reflowed() -> Screen {
        let mut s = screen();
        s.set_reflow(true);
        s.set_size(NonZeroU16::new(3).unwrap(), NonZeroU16::new(2).unwrap());
        s
    }

    /// The pending reflow of `s`, to break.
    fn reflow(s: &mut Screen) -> &mut Reflow {
        s.reflowed.as_mut().unwrap()
    }

    /// The last line's new number in `s`'s pending reflow.
    fn last(s: &Screen) -> usize {
        s.reflowed.as_ref().unwrap().lines.last().unwrap().unwrap()
    }

    /// Real pending reflows load as they are: one that dropped lines, one
    /// that did not, the last of several resizes (each replaces it), one
    /// made as the alternate screen went, and one the grid has moved on
    /// from (output, a resize to another height, the history cleared).
    #[test]
    fn a_pending_reflow_loads() {
        let n = |v| NonZeroU16::new(v).unwrap();
        let s = reflowed();
        assert!(s.reflowed.as_ref().is_some_and(|r| r.dropped > 0));
        let mut cases = alloc::vec![s];

        let mut s = screen();
        s.set_reflow(true);
        s.set_size(n(3), n(20));
        assert!(s.reflowed.as_ref().is_some_and(|r| r.dropped == 0));
        cases.push(s);

        let mut s = reflowed();
        s.set_size(n(3), n(9));
        s.set_size(n(3), n(1));
        cases.push(s);

        let mut s = screen();
        s.set_reflow(true);
        s.alternate_on(1049);
        s.set_size(n(3), n(3));
        assert!(s.reflowed.is_none());
        s.alternate_off(1049);
        assert!(s.reflowed.is_some());
        cases.push(s);

        let mut p = Parser::from_screen(reflowed());
        p.process(b"more\r\nand more\r\n");
        p.set_size(n(1), n(2));
        let mut s = p.screen().clone();
        s.clear_scrollback();
        cases.push(s);

        for (i, s) in cases.iter().enumerate() {
            assert!(s.reflowed.is_some(), "case {i} has no reflow");
            assert_eq!(s.check(), Ok(()), "case {i}");
            assert_eq!(&reload(s).unwrap(), s, "case {i}");
        }
    }

    /// Each reflow from every width to every other, of no history and of
    /// some, over lines long, empty, wide and short, loads.
    #[test]
    fn every_small_reflow_loads() {
        let n = |v| NonZeroU16::new(v).unwrap();
        let output = "a long line of text that wraps\r\n\r\n日本語の行\r\nx\r\n\x1b[1mbold";
        let mut loaded = 0;
        for history in [0, 3, 40] {
            for from in 1..=12 {
                for to in 1..=12 {
                    let mut p = Parser::new(n(4), n(from), history);
                    p.screen_mut().set_reflow(true);
                    p.process(output.as_bytes());
                    p.set_size(n(3), n(to));
                    let s = p.screen();
                    assert_eq!(s.reflowed.is_some(), from != to);
                    assert_eq!(s.check(), Ok(()), "{history} rows, {from} to {to}");
                    loaded += 1;
                }
            }
        }
        assert_eq!(loaded, 3 * 12 * 12);
    }

    #[test]
    fn a_broken_pending_reflow_is_refused() {
        let first = "a pending reflow does not start at the first line";
        let order = "a pending reflow's lines are out of order";
        let past = "a pending reflow maps a line past a grid's lines";
        let rows = "a pending reflow made more rows than its lines fill";
        let breaks: &[Break] = &[
            (
                |s| reflow(s).lines.clear(),
                "a pending reflow maps no lines",
            ),
            (
                |s| {
                    let lines = s.grid.history_capacity() + Reflow::MOST + 1;
                    let last = Some(last(s));
                    reflow(s).lines.resize(lines, last);
                },
                "a pending reflow maps more lines than a grid holds",
            ),
            (|s| reflow(s).dropped = 0, first),
            (|s| reflow(s).lines[0] = Some(0), first),
            (|s| reflow(s).lines.push(None), order),
            (
                |s| {
                    let last = last(s);
                    reflow(s).lines.push(Some(last - 1));
                },
                order,
            ),
            // The forged line that made tmxr panic.
            (|s| reflow(s).lines.push(Some(usize::MAX)), past),
            (
                |s| {
                    let line = s.grid.history_capacity() + Reflow::MOST;
                    reflow(s).lines.push(Some(line));
                },
                past,
            ),
            (|s| reflow(s).dropped = usize::MAX, rows),
            (
                |s| {
                    let last = last(s);
                    let r = reflow(s);
                    r.dropped = r.lines.len() * Reflow::MOST - last;
                },
                rows,
            ),
        ];
        for (i, (break_it, why)) in breaks.iter().enumerate() {
            let mut s = reflowed();
            break_it(&mut s);
            assert_eq!(s.check(), Err(*why), "break {i}");
            assert!(reload(&s).is_err(), "break {i} loaded");
        }
    }

    /// The bounds that break a pending reflow, one short of breaking it,
    /// load: each is the bound itself and not one tighter.
    #[test]
    fn a_pending_reflow_at_its_bounds_loads() {
        let limits: &[fn(&mut Screen)] = &[
            |s| {
                let lines = s.grid.history_capacity() + Reflow::MOST;
                let last = Some(last(s));
                reflow(s).lines.resize(lines, last);
            },
            |s| {
                let line = s.grid.history_capacity() + Reflow::MOST - 1;
                reflow(s).lines.push(Some(line));
            },
            |s| {
                let last = last(s);
                let r = reflow(s);
                r.dropped = r.lines.len() * Reflow::MOST - last - 1;
            },
        ];
        for (i, limit) in limits.iter().enumerate() {
            let mut s = reflowed();
            limit(&mut s);
            assert_eq!(s.check(), Ok(()), "limit {i}");
            assert_eq!(reload(&s).unwrap(), s, "limit {i}");
        }
    }
}
