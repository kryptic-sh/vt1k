//! Writes the seeds of the `snapshot_roundtrip` and `snapshot_load`
//! targets from the `parser` target's seeds, a `snapshot_load` seed with a
//! reflow pending ([`vt1k_fuzz::pending_reflow`]), and the `snapshot_load`
//! regression inputs made rather than found ([`vt1k_fuzz::parted_sizes`],
//! [`vt1k_fuzz::pending_reflow_with_line`]):
//!
//! ```sh
//! cargo run --manifest-path fuzz/Cargo.toml --example snapshot_seeds
//! ```
//!
//! The `snapshot_load` seeds are serialized screens, so they go stale with
//! the serialized form; the replay test fails when one no longer loads,
//! and this makes them again.

use std::num::NonZeroU16;
use std::path::Path;

/// The header bytes the `parser` target's seeds start with.
const PARSER_HEADER: usize = 11;

/// What every snapshot_load seed has after the screen: output to go on
/// with, a resize asked for, and the alternate screen.
const MORE_OUTPUT: &[u8] = b"\x1b[31mmore\r\n\x1b[8;3;7t\x1b[?1049h";

/// Every kind of sequence vte reads, and UTF-8 cut short, as
/// `tests/idle.rs` has them.
const EVERY_SEQUENCE: &[&[u8]] = &[
    b"a\xc3\xa9\xe6\x97\xa5\xff\x9b3\x90\x9c\xe2\x82A\xf0\x9f\x98\x1b[m",
    b"\xe2\x82\xf0\x9f\x98\x80\xed\xa0\x80\xc3\x1b7\x1b(B\x1b \x7f\x0aF\x1b\x1b\x1bM",
    b"\x1b[31;1m\x1b[38:2::1:2:3m\x1b[ 1q\x1b[1?m\x1b[3\n1\x7fm\x1b[31\x18\x1b[1<\x1b[m",
    b"\x1b]0;title\x07\x1b]2;t\xc3\xa9\x1b\\\x1b]0;x\x18\x1b]0;x\x9c\x1b[m",
    b"\x1bPq#0\x07!\x1b\\\x1bP1;2:3 q\x9c\x1bP1<q\x1b\\\x1bP $0q\x1a",
    b"\x1bXsos\x07\x9c\x1b\\\x1b^pm\x1b\\\x1b_G\x18\x1b_\x1b[mz",
];

fn main() {
    let fuzz = Path::new(env!("CARGO_MANIFEST_DIR"));
    let roundtrip = fuzz.join("seeds/snapshot_roundtrip");
    let load = fuzz.join("seeds/snapshot_load");
    std::fs::create_dir_all(&roundtrip).unwrap();
    std::fs::create_dir_all(&load).unwrap();
    let n = |v| NonZeroU16::new(v).unwrap();

    let mut names: Vec<_> = std::fs::read_dir(fuzz.join("seeds/parser"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    for (k, name) in names.iter().enumerate() {
        let output = &std::fs::read(fuzz.join("seeds/parser").join(name)).unwrap()[PARSER_HEADER..];

        // 6 rows of 12, with history; reflow and a scrolled-back view by
        // turns; a first call of 7 bytes; resized to 5 rows of 8 after 40
        // more.
        let options = 2 | u8::from(k % 2 == 1) | if k % 3 == 0 { 8 } else { 0 };
        let mut seed = vec![5, 11, options, 7, 40, 0x47];
        seed.extend_from_slice(output);
        std::fs::write(roundtrip.join(name), seed).unwrap();

        let mut p = vt1k::Parser::new(n(5), n(12), 6);
        p.screen_mut().set_reflow(k % 2 == 1);
        p.process(output);
        if k % 3 == 0 {
            p.screen_mut().set_scrollback(2);
        }
        let mut seed = postcard::to_allocvec(p.screen()).unwrap();
        seed.extend_from_slice(MORE_OUTPUT);
        std::fs::write(load.join(name), seed).unwrap();
    }

    let mut seed = postcard::to_allocvec(&vt1k_fuzz::pending_reflow()).unwrap();
    seed.extend_from_slice(MORE_OUTPUT);
    std::fs::write(load.join("reflow_pending"), seed).unwrap();

    for (name, line) in vt1k_fuzz::forged_reflow_lines() {
        std::fs::write(
            fuzz.join("regressions/snapshot_load").join(name),
            vt1k_fuzz::pending_reflow_with_line(line),
        )
        .unwrap();
    }

    let mut input = postcard::to_allocvec(&vt1k_fuzz::parted_sizes(false)).unwrap();
    input.extend_from_slice(vt1k_fuzz::PARTED_SIZES_OUTPUT);
    std::fs::write(
        fuzz.join("regressions/snapshot_load/alternate-sizes-apart-reflow-off"),
        input,
    )
    .unwrap();

    let mut seed = vec![3, 9, 2, 0, 90, 0x35];
    seed.extend(EVERY_SEQUENCE.iter().copied().flatten());
    std::fs::write(roundtrip.join("every_sequence"), &seed).unwrap();
    seed[2] = 1 | 2 | 8;
    seed[3] = 40;
    std::fs::write(roundtrip.join("every_sequence_first_call"), &seed).unwrap();
}
