# Known issues

Faults in software we depend on that we cannot fix here. Work of ours that
follows from one is a [backlog](backlog/README.md) item.

## vte 0.15.0 loses bytes after a character split across calls

- **Affects:** vte 0.14.1 and 0.15.0 (older ones not checked), on every
  platform.
- **Looks like:** a character missing from the screen when output is cut inside
  a UTF-8 character: `[0x88, 0xCC]`, then `[0x81, b'e', 0x83]`, loses the `e`.
  Valid text loses characters too: `[0xC5]`, then `[0xBA, b'd', 0xC5, 0xBA]`
  ("źdź"), loses the `d`. A C1 control split the same way is printed instead of
  executed.
- **Cause:** when a carried character is completed and the bytes copied with it
  decode as more than one character before an invalid or unfinished one,
  `advance_partial_utf8` prints only the first and returns
  `valid_bytes - old_bytes` as consumed, which skips the rest. Both of its print
  paths also call `print` for a C1 control, which the ground state executes.
  `tests/split_utf8.rs` checks that vt1k reads split characters and C1 controls
  correctly. vt100 has the same bug.
- **Avoid it:** hand vte whole characters only. `Parser::process` holds back an
  unfinished one.
- **Upstream:** fixed by
  [alacritty/vte#174](https://github.com/alacritty/vte/pull/174), merged
  2026-11-28 and not released: the newest tag is v0.15.0 (checked 2026-12-27).
- **Delete when** vt1k uses a vte release with the fix
  ([backlog](backlog/vte-split-utf8-workaround.md)).
