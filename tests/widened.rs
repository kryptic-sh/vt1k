//! A character widened by what combines with it (U+FE0F).

use core::num::NonZeroU16;

fn n(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v).unwrap()
}

/// Widened on a screen one column wide, it leaves the cursor at the
/// screen's width (where the next character wraps), not past it.
#[test]
fn widened_in_one_column_leaves_the_cursor_on_the_screen() {
    for rows in [1, 3] {
        let mut p = vt1k::Parser::new(n(rows), n(1), 0);
        p.process("\u{2764}\u{fe0f}".as_bytes());
        let (row, col) = p.screen().cursor_position();
        assert!(row < rows && col <= 1, "{rows} rows: cursor {row},{col}");
        p.process(b"x");
        let (row, col) = p.screen().cursor_position();
        assert!(
            row < rows && col <= 1,
            "{rows} rows, then x: cursor {row},{col}"
        );
    }
}
