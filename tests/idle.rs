//! `Parser::is_idle` against output cut everywhere, and a parser resumed
//! with `Parser::from_screen` at each idle point against one fed straight
//! through.

use core::num::NonZeroU16;

use vt1k::{
    Parser,
    Screen,
};

/// Pieces of output, each idle at its end and nowhere inside: text and
/// every kind of sequence vte reads, the ways each ends (and is aborted),
/// and UTF-8 whole, cut short and invalid.
const PIECES: &[&[u8]] = &[
    b"a",
    "é".as_bytes(),
    "日".as_bytes(),
    "😀".as_bytes(),
    // Invalid bytes and C1 controls in the ground state: each read at once,
    // never the start of a sequence (vte reads 7-bit sequences only).
    b"\xff",
    b"\x9b",
    b"3",
    b"\x90",
    b"\x9c",
    // Characters cut short: what follows makes them invalid.
    b"\xe2\x82A",
    b"\xf0\x9f\x98\x1b[m",
    b"\xe2\x82\xf0\x9f\x98\x80",
    // A surrogate is invalid once its second byte comes.
    b"\xed\xa0",
    b"\x80",
    b"\xc3\x1b7",
    // Escapes.
    b"\x1b7",
    b"\x1b(B",
    b"\x1b \x7f\x0aF",
    b"\x1b\x1b\x1bM",
    b"\x1b\x07\x7f\xc3\xa9Z",
    b"\x1b\x18",
    b"\x1b(\x1a",
    // CSI, with parameters, sub-parameters, intermediates, controls inside,
    // and the ignore state.
    b"\x1b[31;1m",
    b"\x1b[38:2::1:2:3m",
    b"\x1b[?1049h",
    b"\x1b[ q",
    b"\x1b[ 1q",
    b"\x1b[1?m",
    b"\x1b[3\n1\x7fm",
    b"\x1b[\xc3\xa9m",
    b"\x1b[31\x18",
    b"\x1b[ \x1a",
    b"\x1b[1<\x1b[m",
    // OSC, ended by BEL, ST (ESC \), CAN, SUB and a new escape.
    b"\x1b]0;title\x07",
    b"\x1b]2;t\xc3\xa9\x1b\\",
    b"\x1b]8;;http://x\x1b\\",
    b"\x1b]0;x\x18",
    b"\x1b]0;x\x1a",
    b"\x1b]0;x\x9c\x1b[m",
    // DCS through each of its states, BEL not ending it, ended by ST, 0x9C,
    // CAN and SUB.
    b"\x1bPq#0\x07!\x1b\\",
    b"\x1bP1$q m\x1b\\",
    b"\x1bP1;2:3 q\x9c",
    b"\x1bP<1q\x18",
    b"\x1bP1<q\x1b\\",
    b"\x1bP $0q\x1a",
    b"\x1bP\x7f\x0aq\xc3\xa9\x1b\\",
    // SOS, PM and APC: left only by CAN, SUB and ESC.
    b"\x1bXsos\x07\x9c\x1b\\",
    b"\x1b^pm\x1b\\",
    b"\x1b_G\x18",
    b"\x1b_\x1a",
    b"\x1b_\x1b[m",
    b"\r",
    b"\n",
];

/// Every piece once, and where each ends.
fn output() -> (Vec<u8>, Vec<usize>) {
    let mut out = Vec::new();
    let mut ends = vec![0];
    for piece in PIECES {
        out.extend_from_slice(piece);
        ends.push(out.len());
    }
    (out, ends)
}

fn parser() -> Parser {
    Parser::new(NonZeroU16::new(4).unwrap(), NonZeroU16::new(10).unwrap(), 8)
}

/// Output cut anywhere, in one call or two, is idle where a piece ends and
/// nowhere else.
#[test]
fn idle_where_a_piece_ends_and_nowhere_else() {
    let (out, ends) = output();
    for j in 0..=out.len() {
        for i in 0..=j {
            let mut p = parser();
            p.process(&out[..i]);
            p.process(&out[i..j]);
            assert_eq!(
                p.is_idle(),
                ends.contains(&j),
                "{:?} | {:?}, then {:?}",
                String::from_utf8_lossy(&out[..i]),
                String::from_utf8_lossy(&out[i..j]),
                String::from_utf8_lossy(&out[j..])
            );
        }
    }
}

#[test]
fn idle_byte_by_byte_where_a_piece_ends() {
    let (out, ends) = output();
    let mut p = parser();
    assert!(p.is_idle());
    for (i, b) in out.iter().enumerate() {
        p.process(&[*b]);
        assert_eq!(p.is_idle(), ends.contains(&(i + 1)), "after byte {i}");
    }
}

/// `screen` and the rest of the output fed to a parser built from it.
fn resume(screen: Screen, rest: &[u8]) -> Screen {
    let mut p = Parser::from_screen(screen);
    assert!(p.is_idle());
    p.process(rest);
    p.screen().clone()
}

/// Output cut anywhere, at each idle point the screen taken and a parser
/// resumed from it, fed the rest: the same screen as one fed it all in one
/// call. Cut where the parser is not idle, a resumed parser goes wrong.
#[test]
fn resumed_where_idle_the_screen_is_the_same() {
    let (out, _) = output();
    let mut whole = parser();
    whole.process(&out);
    let mut wrong = 0;
    for i in 0..=out.len() {
        let mut p = parser();
        p.process(&out[..i]);
        let resumed = resume(p.screen().clone(), &out[i..]);
        if p.is_idle() {
            assert_eq!(&resumed, whole.screen(), "resumed at {i}");
        } else if resumed != *whole.screen() {
            wrong += 1;
        }
    }
    // Most points inside a sequence show; text cut short only holds back
    // a byte the next piece makes invalid anyway.
    assert!(wrong > out.len() / 2, "only {wrong} wrong resumes");
}

/// Callbacks go on with the parser built from a screen.
#[test]
fn a_resumed_parser_tells_its_callbacks() {
    #[derive(Default)]
    struct Bells(usize);
    impl vt1k::Callbacks for Bells {
        fn audible_bell(&mut self, _: &mut Screen) {
            self.0 += 1;
        }
    }
    let mut p = Parser::from_screen_with_callbacks(parser().screen().clone(), Bells(1));
    p.process(b"\x07");
    assert_eq!(p.callbacks().0, 2);
}

/// As [`resumed_where_idle_the_screen_is_the_same`], the screen through
/// serde (postcard) between.
#[cfg(feature = "serde")]
#[test]
fn resumed_from_a_snapshot_where_idle_the_screen_is_the_same() {
    let (out, ends) = output();
    let mut whole = parser();
    whole.process(&out);
    for &i in &ends {
        let mut p = parser();
        p.process(&out[..i]);
        assert!(p.is_idle());
        let bytes = postcard::to_allocvec(p.screen()).unwrap();
        let screen: Screen = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(resume(screen, &out[i..]), *whole.screen(), "resumed at {i}");
    }
}
