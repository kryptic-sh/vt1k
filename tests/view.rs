//! The view scrolled back into the history, and the history's limit.

use core::num::NonZeroU16;

fn n(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v).unwrap()
}

/// A row of history wider than the screen, after a narrowing resize, is
/// shown as wide as the screen, as the screen's own rows are.
#[test]
fn history_wider_than_the_screen_shows_as_wide_as_the_screen() {
    let mut p = vt1k::Parser::new(n(2), n(6), 10);
    p.process("abcd日\r\nx\r\ny".as_bytes());
    p.screen_mut().set_size(n(2), n(3));
    assert_eq!(
        p.screen().line_cells(0).unwrap().len(),
        6,
        "the history keeps the row"
    );
    p.screen_mut().set_scrollback(1);
    let s = p.screen();
    assert!(s.cell(0, 2).is_some());
    assert!(s.cell(0, 3).is_none(), "a cell past the screen's width");
    assert_eq!(s.rows(0, 3).next().unwrap(), "abc");
}

/// The normal screen's history limit reads the same on both screens, where
/// the limit of the screen in view is none on the alternate screen.
#[test]
fn the_normal_screens_history_limit_reads_on_both_screens() {
    let mut p = vt1k::Parser::new(n(2), n(6), 10);
    let s = p.screen();
    assert_eq!(s.scrollback_capacity(), 10);
    assert_eq!(s.normal_screen_scrollback_capacity(), 10);
    p.process(b"\x1b[?1049h");
    let s = p.screen();
    assert!(s.alternate_screen());
    assert_eq!(s.scrollback_capacity(), 0);
    assert_eq!(s.normal_screen_scrollback_capacity(), 10);
}
