# Design and known limits

## OSC colours stay in tmxr

vt1k keeps no palette or default colours. tmxr takes OSC 4, OSC 104 and the OSC
10, 11 and 12 queries out of a pane's output before vt1k sees it
(`tmxr_term::modes::ModeSplitter`), as it does DCS strings (`dcs.rs`). vte keeps
16 of an OSC's parameters, and without `std`, as vt1k builds it, the first 1024
bytes of an OSC, so an OSC 4 setting more than seven entries would reach vt1k
cut short. Taking a whole OSC 4 in would need vt1k to read OSCs itself. The
1024-byte cut reaches [every other OSC too](backlog/long-osc-cut.md), titles and
OSC 52 among them.

## A screen's own rows are full cells

`Screen::cell` hands out a reference, which is why the screen's rows hold full
`Cell`s.

## vt100's writers are left out

vt1k has none of vt100's formatted and diff writers (`contents_formatted`,
`state_diff` and the rest), as neither tmxr nor hjkl uses them.

## What the parity test does not feed

The comments in `tests/parity.rs` say what it leaves out and why. Insert mode
(`CSI 4 h`), HTS (`ESC H`), CBT (`CSI Z`) and `CSI 34 h` / `l`, which they do
not name, are never fed either. tmxr's compat oracle
(`crates/tmxr-compat-oracle`) compares those with tmux, and tab stops, autowrap,
REP, SCP and RCP, DECSTBM, DECSCUSR, cursor blinking, the alternate screen and
the mouse modes too.

## A loaded reflow is bounded by the capacity alone

`Reflow::check` says why the grid as loaded cannot bound a pending reflow. So a
forged line number can reach the history's capacity plus `u16::MAX`, and a long
forged `lines` widens the bound on `dropped`: a host should not allocate by a
reflow's numbers unchecked.

## `Parser::is_idle` checks more than it needs

vte keeps part of a character at a call's end only when the parser holds back
the next character's first byte, so `held_len == 0` already implies that vte
holds none, and the tracker's check of it cannot fail through `Parser`. It is
kept so that `idle.rs` follows vte whole rather than leaning on the parser. Only
that module's own tests, which drive the tracker without the holding back, can
show it wrong.
