# An OSC past 1024 bytes arrives cut short

2026-12-23

vte without `std`, as vt1k builds it, keeps the first 1024 bytes of an OSC and
drops the rest, then dispatches what it kept, with nothing to say so. A long
title reaches the callbacks cut. A long copy from a program in a tmxr pane is
lost: of a `52;c;` sequence 1021 base64 characters remain, which tmxr's
`base64_decode` refuses (not a multiple of four), so `program_clipboard`
returns. Found by reading `vte-0.15.0` and tmxr, not run.

The options, with a test that a long copy arrives whole:

- a bigger buffer in vt1k: `vte::Parser`'s `OSC_RAW_BUF_SIZE` parameter, built
  with `new_with_size`;
- tmxr takes OSC 52 out before vt1k sees it, as its `ModeSplitter` does for OSC
  4;
- vte's `std` feature, which removes the size limit on untrusted output and ends
  vt1k's `no_std` build.
