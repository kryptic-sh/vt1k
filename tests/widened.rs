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

/// What a screen `rows` by `cols` shows after `text`: each row's cells, a
/// wide one as `W`, its second half as `-`, the cursor last.
fn shown(rows: u16, cols: u16, text: &str) -> (Vec<String>, (u16, u16)) {
    let mut p = vt1k::Parser::new(n(rows), n(cols), 0);
    p.process(text.as_bytes());
    let s = p.screen();
    let rows = (0..rows)
        .map(|r| {
            (0..cols)
                .map(|c| {
                    let cell = s.cell(r, c).unwrap();
                    if cell.is_wide() {
                        format!("W{}", cell.contents())
                    } else if cell.is_wide_continuation() {
                        "-".to_owned()
                    } else if cell.has_contents() {
                        cell.contents().to_owned()
                    } else {
                        ".".to_owned()
                    }
                })
                .collect()
        })
        .collect();
    (rows, s.cursor_position())
}

/// Widened in the last column, a character stays there one column wide
/// and what follows wraps, as tmux 3.8's (checked in a pane of the same
/// size); widened where it fits, it takes two columns.
#[test]
fn widened_in_the_last_column_stays_there_as_tmux() {
    let heart = "\u{2764}\u{fe0f}";
    assert_eq!(
        shown(3, 2, &format!("a{heart}b")),
        (vec![format!("a{heart}"), "b.".into(), "..".into()], (1, 1))
    );
    // The bottom row of the screen: the wrap scrolls.
    assert_eq!(
        shown(1, 2, &format!("a{heart}b")),
        (vec!["b.".into()], (0, 1))
    );
    assert_eq!(
        shown(3, 3, &format!("a{heart}b")),
        (
            vec![format!("aW{heart}-"), "b..".into(), "...".into()],
            (1, 1)
        )
    );
    assert_eq!(
        shown(3, 4, &format!("a{heart}b")),
        (
            vec![format!("aW{heart}-b"), "....".into(), "....".into()],
            (0, 4)
        )
    );
}
