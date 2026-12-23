# Drop the vte workaround once vte releases the fix

2026-11-28

vte 0.15.0's `advance_partial_utf8` loses bytes. When a character carried from
one `advance` call is completed by the next and the bytes copied with it decode
as more than one character before an invalid byte (`valid_bytes > 0` in its
`Err` arm), it prints only the first and returns `valid_bytes - old_bytes` as
consumed, dropping the rest (`[0x88, 0xCC]` then `[0x81, b'e', 0x83]` loses the
`e`). Both of its print paths also print a C1 control as a character where the
ground state executes it. `Parser::process` works around both by holding back an
unfinished character, and the parity test cuts vt100's input at a character's
start, since vt100 has the same bug.

alacritty/vte#174 fixes it, merged 2026-11-28 and not released: the newest tag
is v0.15.0 (checked 2026-12-23).

With a release that carries it, move the `=0.15.0` pin in `Cargo.toml`, remove
the hold-back from `Parser::process`, keep `tests/split_utf8.rs` (it must still
pass), and cut vt100's input anywhere again only if vt100 has the fixed vte too.
vte's unreleased changes also add `Parser::is_idle`, which may replace the
transcription in `src/idle.rs`. Revisit
[what `docs/design.md` says of `is_idle`](../design.md#parseris_idle-checks-more-than-it-needs)
with it.
