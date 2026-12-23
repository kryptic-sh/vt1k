# Match tmux on wide and combining characters

2026-11-28

vt1k follows vt100, and tmux where they differ. Two places differ from tmux, as
read from its source (master, `f1cad95`) and not yet compared with a running
tmux:

- A wide character rewrapped into one column keeps only its first half, and
  rewrapped wider again it still has none (`a日b` at 4 columns, then 1, then 4:
  the history row is `a`, `日` with no continuation cell). vt100 does the same.
  tmux's `grid_reflow_split` and `grid_reflow_join` copy every cell, padding
  included, so it keeps the character and has its second half again when
  widened. Give the half back in `Grid::reflow`. This was tried (a continuation
  after a line's trailing wide cell) and moves the cursor where vt100's reflow
  does not (parity seeds 103 and 110), so the parity test has to look away
  there. A first half left mid-row also makes `Row::clear_wide` clear the cell
  after it.
- With autowrap off (`CSI ? 7 l`), a combining character after one written into
  the last column joins the cell before it, in vt1k as in tmux, whose
  `screen_write_combine` takes the cell left of the cursor. For `abc❤` then
  U+FE0F on 2x4, vt1k shows `abc\u{fe0f}❤`; tmux, with
  `variation-selector-always-wide` on as by default, then makes that `c` two
  columns wide over the `❤`. vt1k widens only what `unicode-width` calls wide
  (`Cell::push_char`), with or without autowrap. Compare with a running tmux,
  then widen before U+FE0F as tmux does, or record why not.

The view cuts a wide character too, at any width: a history row wider than the
screen is cut in the view's copy (`Grid::refresh_view`, `Row::cut`), leaving a
first half in the last column. That stays: the history row keeps the character
whole, as tmux's grid does, and vt100's view shows it cut.

The `parser` fuzz target found the first, so its `check_bounds` looks for a
second half only outside the last column, and not once the screen was one column
wide.
