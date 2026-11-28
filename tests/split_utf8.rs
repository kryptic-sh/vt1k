//! Output cut across `process` calls in the middle of a UTF-8 character
//! reads as it does in one call.

use core::num::NonZeroU16;

fn parser() -> vt1k::Parser {
    vt1k::Parser::new(NonZeroU16::new(5).unwrap(), NonZeroU16::new(10).unwrap(), 0)
}

fn contents(pieces: &[&[u8]]) -> (String, (u16, u16)) {
    let mut p = parser();
    for piece in pieces {
        p.process(piece);
    }
    (p.screen().contents(), p.screen().cursor_position())
}

/// vte 0.15 loses what follows a partial character completed by the next
/// call when an invalid byte comes soon after it: here the `e`.
#[test]
fn a_character_completed_by_the_next_call_keeps_what_follows() {
    let whole = contents(&[b"\x88\xcc\x81e\x83"]);
    assert_eq!(contents(&[b"\x88\xcc", b"\x81e\x83"]), whole);
    assert!(whole.0.contains('e'), "{whole:?}");
}

/// A C1 control split across calls is still a control (which leaves REP
/// nothing to repeat), not a character.
#[test]
fn a_c1_control_split_across_calls_is_still_a_control() {
    let whole = contents(&[b"a\xc2\x85\x1b[b"]);
    assert_eq!(contents(&[b"a\xc2", b"\x85\x1b[b"]), whole);
}

/// Every way of cutting these into three pieces reads as one call does.
#[test]
fn any_cut_reads_as_one_call() {
    let inputs: &[&[u8]] = &[
        "héllo wörld 日本語 😀".as_bytes(),
        b"\xe2\x82\xe2\x82\xac\xf0\x9f\x98",
        b"a\xcc\x81\xc2\x85b\x1b[2b\xc3",
        b"\xf0\x9f\x1b[1mx\xe6\x97\xa5\xed\xa0\x80z",
        b"\x1b]0;t\xc3\xa9\x07\xe2\x82\xac",
        b"x\xcc\x81e\x83\xc2\x85\x1b[b",
    ];
    for input in inputs {
        let whole = contents(&[input]);
        for i in 0..=input.len() {
            for j in i..=input.len() {
                let cut = contents(&[&input[..i], &input[i..j], &input[j..]]);
                assert_eq!(cut, whole, "{input:?} cut at {i} and {j}");
            }
        }
    }
}
