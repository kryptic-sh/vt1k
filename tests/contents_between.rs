//! `Screen::contents_between` over any range.

use core::num::NonZeroU16;

/// A start column past the screen's width reads nothing of the start row,
/// where it panicked.
#[test]
fn a_start_column_past_the_width_reads_nothing_of_its_row() {
    let mut p = vt1k::Parser::new(NonZeroU16::new(3).unwrap(), NonZeroU16::new(5).unwrap(), 0);
    p.process(b"abc\r\ndef\r\nghi");
    let s = p.screen();
    assert_eq!(s.contents_between(0, 9, 1, 2), "\nde");
    assert_eq!(s.contents_between(0, u16::MAX, 2, 1), "\ndef\ng");
    assert_eq!(
        s.contents_between(0, 5, 1, 2),
        s.contents_between(0, 9, 1, 2)
    );
}
