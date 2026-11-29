//! A `Screen` through serde (postcard) and back is the same screen: every
//! cell, the history, cursor, modes and the rest, and it goes on the same
//! when more output follows.

#![cfg(feature = "serde")]

use core::num::NonZeroU16;

use vt1k::{Color, Parser, Screen};

fn n(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v).unwrap()
}

fn reload(screen: &Screen) -> Screen {
    let bytes = postcard::to_allocvec(screen).unwrap();
    postcard::from_bytes(&bytes).unwrap()
}

/// `screen` reloaded is equal to it, and both read the same after the
/// same output.
fn check(screen: &Screen) {
    let reloaded = reload(screen);
    assert_eq!(&reloaded, screen);
    for more in [
        &b"more text\r\n\x1b[2;3Hx\x1b[K"[..],
        b"\x1b[?1049l\x1b[3S\x1bc",
    ] {
        let mut a = Parser::from_screen(screen.clone());
        let mut b = Parser::from_screen(reloaded.clone());
        a.process(more);
        b.process(more);
        assert_eq!(a.screen(), b.screen(), "after {more:?}");
    }
}

fn fed(rows: u16, cols: u16, history: usize, output: &[u8]) -> Screen {
    let mut p = Parser::new(n(rows), n(cols), history);
    p.process(output);
    p.screen().clone()
}

#[test]
fn a_new_screen() {
    check(Parser::default().screen());
}

#[test]
fn colours_and_attributes() {
    let s = fed(
        4,
        20,
        0,
        b"\x1b[1;3;4;5;7;8;9;53mall\x1b[m \x1b[2;4:3;38;5;196;48;2;1;2;3;58;5;4mdim\x1b[21mdouble",
    );
    assert_eq!(s.cell(0, 4).unwrap().fgcolor(), Color::Idx(196));
    check(&s);
}

#[test]
fn wide_and_combining_characters() {
    let s = fed(3, 6, 0, "日本語e\u{301}❤\u{fe0f}😀x\u{fe0f}".as_bytes());
    assert!(s.cell(0, 0).unwrap().is_wide());
    check(&s);
}

#[test]
fn hyperlinks_including_one_cleared() {
    let mut s = fed(
        3,
        20,
        0,
        b"\x1b]8;id=a;http://a\x1b\\one\x1b]8;;\x1b\\ \x1b]8;;http://b;c\x07two",
    );
    assert!(s.cell(0, 0).unwrap().hyperlink_id().is_some());
    check(&s);
    s.clear_hyperlinks();
    check(&s);
}

#[test]
fn the_alternate_screen() {
    let s = fed(
        3,
        10,
        5,
        b"normal\r\nrows\x1b[?1049h\x1b[31malt\x1b[2;2Hscreen",
    );
    assert!(s.alternate_screen());
    check(&s);
    // Shown and left: its rows kept, and the cursor 1049 saved.
    let s = fed(3, 10, 5, b"normal\x1b[?1049hgone\x1b[?1049l");
    assert_eq!(s.alternate_saved(), Some((0, 6)));
    check(&s);
}

#[test]
fn scrollback_full_and_scrolled_back() {
    let mut out = Vec::new();
    for i in 0..40 {
        out.extend_from_slice(format!("\x1b[3{}mline {i}\r\n", i % 8).as_bytes());
    }
    out.extend_from_slice(&[b'w'; 25]);
    let mut s = fed(4, 10, 16, &out);
    assert_eq!(s.scrollback_len(), 16);
    check(&s);
    s.set_scrollback(6);
    check(&s);
    assert_eq!(reload(&s).scrollback(), 6);
}

#[test]
fn modes_tabs_scroll_region_and_saved_cursor() {
    let s = fed(
        6,
        30,
        0,
        b"\x1b[?1h\x1b=\x1b[?25l\x1b[?2004h\x1b[4h\x1b[?7l\x1b[?1004h\x1b[?12h\x1b[34l\
          \x1b[?1002h\x1b[?1005h\x1b[?1006h\x1b[5 q\x1b[2;5r\x1b[?6h\x1b[3g\x1b[4G\x1bH\
          \x1b[2;3H\x1b[1m\x1b7\x1b[m\x1b[Hx",
    );
    assert!(s.bracketed_paste() && s.origin_mode() && !s.autowrap());
    assert_eq!(s.scroll_region(), (1, 4));
    assert_eq!(s.tab_stops().collect::<Vec<_>>(), [3]);
    check(&s);
}

/// The last character, for REP, is kept: `CSI b` after the reload repeats
/// it.
#[test]
fn the_character_rep_repeats() {
    let s = fed(2, 10, 0, b"ab");
    let mut p = Parser::from_screen(reload(&s));
    p.process(b"\x1b[3b");
    assert_eq!(p.screen().contents(), "abbbb");
}

#[test]
fn resized_and_reflowed() {
    let mut s = fed(
        4,
        12,
        10,
        b"a line long enough to wrap\r\nshort\r\n\x1b[1mbold",
    );
    s.set_reflow(true);
    s.set_size(n(3), n(7));
    check(&s);
    // What the reflow did is kept until taken.
    let mut reloaded = reload(&s);
    assert!(reloaded.take_reflow().is_some());
    assert_eq!(reloaded.take_reflow(), None);
    s.set_size(n(5), n(20));
    check(&s);
    // Resized while the alternate screen shows, the normal screen keeps
    // its size until it goes.
    let mut p = Parser::from_screen(s);
    p.process(b"\x1b[?1049hon top");
    p.set_size(n(2), n(4));
    check(p.screen());
}

/// The parser's options, not set by output, are kept too.
#[test]
fn reflow_and_alternate_screen_allowed() {
    let mut s = fed(2, 5, 0, b"x");
    s.set_reflow(true);
    s.set_alternate_allowed(false);
    let mut p = Parser::from_screen(reload(&s));
    p.process(b"\x1b[?1049h");
    assert!(!p.screen().alternate_screen());
    p.set_size(n(2), n(2));
    assert!(p.screen_mut().take_reflow().is_some());
}

/// Bytes that are not a screen are refused, never a panic: none at all,
/// a screen cut short, and one byte of a screen changed (each refused or
/// loaded as some other screen).
#[test]
fn bytes_that_are_not_a_screen_are_refused() {
    assert!(postcard::from_bytes::<Screen>(&[]).is_err());
    let s = fed(3, 6, 4, "x\r\n日\x1b[31my\r\n\r\n\r\nz".as_bytes());
    let bytes = postcard::to_allocvec(&s).unwrap();
    for len in 0..bytes.len() {
        assert!(
            postcard::from_bytes::<Screen>(&bytes[..len]).is_err(),
            "{len}"
        );
    }
    for i in 0..bytes.len() {
        for b in [0, 1, 2, 0x7f, 0x80, 0xff] {
            let mut changed = bytes.clone();
            changed[i] = b;
            if let Ok(screen) = postcard::from_bytes::<Screen>(&changed) {
                Parser::from_screen(screen).process(b"\x1b[999Smore\r\n\x1b[?1049h");
            }
        }
    }
}
