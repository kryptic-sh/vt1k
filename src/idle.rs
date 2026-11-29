//! Whether vte is idle: in its ground state, holding no part of a UTF-8
//! character.
//!
//! vte 0.15 keeps its state private, so this follows the bytes vte is
//! given with a transcription of its state machine, `vte-0.15.0/src/lib.rs`
//! (`Parser::advance`, `advance_ground`, `advance_partial_utf8` and the
//! `advance_*` / `anywhere` state transitions), taken only as far as
//! telling the ground state from the others. vte's actions (printing,
//! collecting parameters, dispatching) are left out: none of them changes
//! its state. The states it collapses are told apart below. A change of
//! vte version needs this read against the new source again; the
//! `snapshot_roundtrip` fuzz target checks it against vte's own behaviour.

use core::str;

/// vte's states, those which leave for the same states on the same bytes
/// taken as one: its four CSI states (each ends in the ground state on a
/// final byte, 0x40 to 0x7E, and on nothing else but CAN, SUB and ESC), and
/// `DcsIgnore` with `SosPmApcString` (both left only through `anywhere`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum State {
    #[default]
    Ground,
    Escape,
    EscapeIntermediate,
    Csi,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsPassthrough,
    OscString,
    /// `DcsIgnore` and `SosPmApcString`.
    Ignore,
}

/// vte's state as far as it decides idleness: which [`State`], and the
/// start of a UTF-8 character it keeps from the end of one
/// `vte::Parser::advance` call to the next (its `partial_utf8`).
#[derive(Clone, Debug, Default)]
pub struct Idle {
    state: State,
    partial: [u8; 4],
    partial_len: usize,
}

impl Idle {
    /// vte is in its ground state and holds no partial character: a fresh
    /// `vte::Parser` would read whatever comes next the same.
    pub const fn is_idle(&self) -> bool {
        matches!(self.state, State::Ground) && self.partial_len == 0
    }

    /// Follow `bytes`, given to vte in one `advance` call, as vte's
    /// `Parser::advance` does.
    pub fn advance(&mut self, bytes: &[u8]) {
        let mut i = 0;
        if self.partial_len != 0 {
            i += self.advance_partial_utf8(bytes);
        }
        while i < bytes.len() {
            if self.state == State::Ground {
                i += self.advance_ground(&bytes[i..]);
            } else {
                self.state = next(self.state, bytes[i]);
                i += 1;
            }
        }
    }

    /// vte's `advance_ground`, repeated until the ground state ends or the
    /// bytes do: the ground state leaves only at an ESC (which vte finds
    /// before decoding anything), and what vte decodes before it, valid or
    /// not, changes no state. Bytes with no ESC in them leave vte holding
    /// the character they end in the middle of, if any: decoding resumes
    /// after each invalid sequence, which never takes in a lead byte, so
    /// the last lead byte starts a character of its own.
    fn advance_ground(&mut self, bytes: &[u8]) -> usize {
        if let Some(esc) = bytes.iter().position(|&b| b == 0x1b) {
            self.state = State::Escape;
            return esc + 1;
        }
        let tail = &bytes[bytes.len() - unfinished_char_len(bytes)..];
        // vte adds to what it held; it never holds anything here, as a
        // held character is finished or dropped at the start of a call.
        let at = self.partial_len.min(self.partial.len());
        let n = tail.len().min(self.partial.len() - at);
        self.partial[at..at + n].copy_from_slice(&tail[..n]);
        self.partial_len += tail.len();
        bytes.len()
    }

    /// vte's `advance_partial_utf8`: how many of `bytes` it takes to finish
    /// the character it holds (none, when the next byte cannot continue it
    /// and it is dropped as invalid; it may take more than that character,
    /// as vte does when bytes after it are invalid).
    fn advance_partial_utf8(&mut self, bytes: &[u8]) -> usize {
        let old = self.partial_len.min(self.partial.len());
        let to_copy = bytes.len().min(self.partial.len() - old);
        self.partial[old..old + to_copy].copy_from_slice(&bytes[..to_copy]);
        self.partial_len = old + to_copy;
        match str::from_utf8(&self.partial[..self.partial_len]) {
            Ok(parsed) => {
                self.partial_len = 0;
                parsed
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8)
                    .saturating_sub(old)
            }
            Err(err) if err.valid_up_to() > 0 => {
                self.partial_len = 0;
                err.valid_up_to().saturating_sub(old)
            }
            Err(err) => match err.error_len() {
                Some(invalid) => {
                    self.partial_len = 0;
                    invalid.saturating_sub(old)
                }
                None => to_copy,
            },
        }
    }
}

/// The state vte goes to from `state` (not the ground state) on `byte`:
/// its `change_state`.
const fn next(state: State, byte: u8) -> State {
    match state {
        State::Ground => State::Ground,
        State::Escape => match byte {
            0x20..=0x2f => State::EscapeIntermediate,
            0x50 => State::DcsEntry,
            0x58 | 0x5e | 0x5f => State::Ignore,
            0x5b => State::Csi,
            0x5d => State::OscString,
            0x30..=0x7e | 0x18 | 0x1a => State::Ground,
            // C0 controls are executed, ESC starts again, DEL and bytes
            // from 0x80 are ignored.
            _ => State::Escape,
        },
        State::EscapeIntermediate => match byte {
            0x30..=0x7e => State::Ground,
            0x00..=0x17 | 0x19 | 0x1c..=0x2f | 0x7f => State::EscapeIntermediate,
            _ => anywhere(state, byte),
        },
        State::Csi => match byte {
            0x40..=0x7e => State::Ground,
            _ => anywhere(state, byte),
        },
        // In each DCS state before the final byte, C0 controls and DEL are
        // ignored, a final byte (0x40 to 0x7E) hooks into the passthrough,
        // and the rest as below.
        State::DcsEntry => match byte {
            0x20..=0x2f => State::DcsIntermediate,
            0x30..=0x3f => State::DcsParam,
            0x40..=0x7e => State::DcsPassthrough,
            _ => anywhere(state, byte),
        },
        State::DcsParam => match byte {
            0x20..=0x2f => State::DcsIntermediate,
            0x3c..=0x3f => State::Ignore,
            0x40..=0x7e => State::DcsPassthrough,
            _ => anywhere(state, byte),
        },
        State::DcsIntermediate => match byte {
            0x30..=0x3f => State::Ignore,
            0x40..=0x7e => State::DcsPassthrough,
            _ => anywhere(state, byte),
        },
        State::DcsPassthrough => match byte {
            0x18 | 0x1a | 0x9c => State::Ground,
            0x1b => State::Escape,
            _ => State::DcsPassthrough,
        },
        State::OscString => match byte {
            0x07 | 0x18 | 0x1a => State::Ground,
            0x1b => State::Escape,
            _ => State::OscString,
        },
        State::Ignore => anywhere(state, byte),
    }
}

/// vte's `anywhere`: CAN and SUB end any sequence, ESC starts one, and
/// every other byte leaves `state` as it is.
const fn anywhere(state: State, byte: u8) -> State {
    match byte {
        0x18 | 0x1a => State::Ground,
        0x1b => State::Escape,
        _ => state,
    }
}

/// How many bytes at the end of `bytes` start a UTF-8 character without
/// finishing it. A character is at most four bytes, so an unfinished one
/// is at most three, beginning with the last byte that is not a
/// continuation byte.
pub fn unfinished_char_len(bytes: &[u8]) -> usize {
    let window = &bytes[bytes.len().saturating_sub(3)..];
    let Some(start) = window.iter().rposition(|&b| b & 0xc0 != 0x80) else {
        return 0;
    };
    let tail = &window[start..];
    match str::from_utf8(tail) {
        Err(e) if e.valid_up_to() == 0 && e.error_len().is_none() => tail.len(),
        _ => 0,
    }
}

/// [`Idle`] against vte itself, without the parser's holding back of
/// characters: vte fed output in calls cut anywhere, and wherever `Idle`
/// says idle, what vte does with the rest is what a fresh vte does with it.
#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    use super::Idle;

    /// Everything vte does, written down.
    #[derive(Default)]
    struct Actions(Vec<String>);

    impl vte::Perform for Actions {
        fn print(&mut self, c: char) {
            self.0.push(format!("print {c:?}"));
        }

        fn execute(&mut self, b: u8) {
            self.0.push(format!("execute {b}"));
        }

        fn hook(&mut self, params: &vte::Params, i: &[u8], ignore: bool, c: char) {
            self.0.push(format!("hook {params:?} {i:?} {ignore} {c:?}"));
        }

        fn put(&mut self, b: u8) {
            self.0.push(format!("put {b}"));
        }

        fn unhook(&mut self) {
            self.0.push("unhook".into());
        }

        fn osc_dispatch(&mut self, params: &[&[u8]], bell: bool) {
            self.0.push(format!("osc {params:?} {bell}"));
        }

        fn csi_dispatch(&mut self, params: &vte::Params, i: &[u8], ignore: bool, c: char) {
            self.0.push(format!("csi {params:?} {i:?} {ignore} {c:?}"));
        }

        fn esc_dispatch(&mut self, i: &[u8], ignore: bool, b: u8) {
            self.0.push(format!("esc {i:?} {ignore} {b}"));
        }
    }

    /// What vte does with `calls`, one `advance` each.
    fn actions(calls: &[&[u8]]) -> Vec<String> {
        let mut parser = vte::Parser::new();
        let mut actions = Actions::default();
        for call in calls {
            parser.advance(&mut actions, call);
        }
        actions.0
    }

    /// Text and sequences of every kind, and UTF-8 cut short, invalid and
    /// completed by bytes vte then skips.
    const OUTPUT: &[u8] = b"a\xc3\xa9\xe6\x97\xa5\xff\x9b3\x90\x9c\xe2\x82A\xf0\x9f\x98\x1b[m\
        \xe2\x82\xf0\x9f\x98\x80\xed\xa0\x80\xc3\x1b7\x1b(B\x1b \x7f\x0aF\x1b\x1b\x1bM\
        \xc3\xa9\xff\xcc\x81e\x83\xc3\xa9\x1b[m\xe2\x82\xac\x1b]0;x\x07\
        \x1b[31;1m\x1b[38:2::1:2:3m\x1b[ 1q\x1b[1?m\x1b[3\n1\x7fm\x1b[31\x18\x1b[1<\x1b[m\
        \x1b]0;title\x07\x1b]2;t\xc3\xa9\x1b\\\x1b]0;x\x18\x1b]0;x\x9c\x1b[m\
        \x1bPq#0\x07!\x1b\\\x1bP1;2:3 q\x9c\x1bP1<q\x1b\\\x1bP $0q\x1a\
        \x1bXsos\x07\x9c\x1b\\\x1b^pm\x1b\\\x1b_G\x18\x1b_\x1b[mz";

    /// Cut into three calls anywhere: wherever `Idle` says idle after the
    /// second, a fresh vte takes the rest as this one does. It says idle at
    /// some points and not at others, so the check is not empty either way.
    #[test]
    fn idle_where_a_fresh_vte_reads_the_rest_the_same() {
        let whole = actions(&[OUTPUT]);
        let (mut idle_points, mut busy_points) = (0, 0);
        for j in 0..=OUTPUT.len() {
            for i in 0..=j {
                let (a, b, rest) = (&OUTPUT[..i], &OUTPUT[i..j], &OUTPUT[j..]);
                let mut idle = Idle::default();
                idle.advance(a);
                idle.advance(b);
                if idle.is_idle() {
                    idle_points += 1;
                    let mut resumed = actions(&[a, b]);
                    resumed.extend(actions(&[rest]));
                    let straight = actions(&[a, b, rest]);
                    assert_eq!(resumed, straight, "cut at {i} and {j}");
                } else {
                    busy_points += 1;
                }
            }
        }
        assert!(idle_points > 0 && busy_points > 0);
        assert!(!whole.is_empty());
    }

    /// vte keeps a character cut off at the end of a call, so a call ending
    /// in the middle of one is not idle, and one finishing it is.
    #[test]
    fn a_character_cut_off_at_a_call_end_is_not_idle() {
        let mut idle = Idle::default();
        idle.advance(b"a\xe2\x82");
        assert!(!idle.is_idle());
        idle.advance(b"\xac");
        assert!(idle.is_idle());
        // Made invalid by the next call's first byte, it is dropped.
        idle.advance(b"\xf0");
        assert!(!idle.is_idle());
        idle.advance(b"x");
        assert!(idle.is_idle());
    }
}
