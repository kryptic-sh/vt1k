# Drop the vte workaround once vte releases the fix

2026-11-28

`Parser::process` works around a
[vte bug](../known-issues.md#vte-0150-loses-bytes-after-a-character-split-across-calls)
by holding back an unfinished character, and the parity test cuts vt100's input
at a character's start, since vt100 has the same bug.

With a vte release that carries the fix, move the `=0.15.0` pin in `Cargo.toml`,
remove the hold-back from `Parser::process`, keep `tests/split_utf8.rs` (it must
still pass), and cut vt100's input anywhere again only if vt100 has the fixed
vte too. Delete the known issue in the same change. vte's unreleased changes
also add `Parser::is_idle`, which may replace the transcription in
`src/idle.rs`. Revisit
[what `docs/design.md` says of `is_idle`](../design.md#parseris_idle-checks-more-than-it-needs)
with it.
