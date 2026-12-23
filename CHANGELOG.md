# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Breaking

- **A hyperlink's number (`Cell::hyperlink_id`) is good only until the screen's
  next output.** A screen holds at most 4096 links and gives the numbers of
  those it forgets to new ones, so a number kept across output may name another
  link now. Resolve it with `Screen::hyperlink` at once and keep the
  `Hyperlink`. Rows given to `Callbacks::on_scroll` cannot follow that: no
  `Screen` comes with them, and a number may be reused before `Parser::process`
  returns, so their links cannot be looked up reliably.
- **`Screen::clear_hyperlinks` takes the number from every cell**, of both
  screens and the history: `Cell::hyperlink_id` gives `None` there, where it
  gave a number naming no link.
- **Deserializing a `Screen` (the `serde` feature) refuses a cell naming a
  hyperlink it does not hold, a link held twice, and more than 4096 links.**
  0.2.2 wrote the first after `clear_hyperlinks` and the last after many links,
  so it has screens this refuses: keep a serialized screen's version beside it,
  as `VERSION` says. The serialized form is unchanged.

### Fixed

- **A program printing many distinct OSC 8 links no longer grows the screen
  without bound or stalls the parser.** Every link was kept for good and found
  by a linear search. When a screen's 4096 are taken, a quarter of them are
  freed: those no cell uses, then those used longest ago, whose cells are links
  no longer. A link whose text is not UTF-8 no longer keeps spare room. One
  whose parameters and address pass 2048 bytes is not kept and its text is not
  linked, which takes a build with vte's `std` feature to happen.

### Changed

- **CI and the release run on the shared actions of kryptic-sh/actions**
  (`rust-checks`, `rust-setup`, `github-release`, `crates-publish`,
  `ci-verdict`). The tag-against-version check now runs in a `preflight` job
  before anything publishes, together with a dry run of the GitHub Release. The
  release's notes are the changelog's section for the tag, not generated notes.
  After publishing, the release confirms the version is listed on crates.io.
  Every push to main rehearses the release in dry run. A `cargo-audit` check is
  added.

## [0.2.2] - 2026-11-29

### Fixed

- **Deserializing a `Screen` (the `serde` feature) refuses an alternate screen
  never shown whose grid is not as a new one**: no rows, but its cursor, saved
  cursor, scroll region or origin mode moved. The parser never moves them before
  the alternate screen first shows. A resize of such a grid resets its scroll
  region and keeps its saved cursor on it, but leaves its cursor's row (and the
  origin flags) where they are, so a screen with that cursor on a lower row
  loaded and then, resized to fewer rows than the cursor's, serialized into one
  deserializing refused ("a cursor is outside its grid"). It is now refused at
  load: "a grid without rows is not as a new one".

## [0.2.1] - 2026-11-29

### Added

- **`Screen::normal_screen_scrollback_capacity`**: the most rows of history the
  normal screen keeps, whichever screen shows. `Screen::scrollback_capacity`
  reads the screen in view, so while the alternate screen shows it gives 0 and a
  host could not check its own copy of the limit against a loaded screen.

### Fixed

- **Deserializing a `Screen` (the `serde` feature) checks its pending reflow**,
  the `Reflow` that `Screen::take_reflow` hands out, which it let through
  unchecked. It now refuses one that maps no lines or more than a full history
  and the tallest screen held, whose first line is not on new line 0 (or dropped
  when `dropped` is not 0), whose `lines` are out of order (a dropped line after
  a kept one, or new numbers going down), that names a new line past a full
  history and the tallest screen, or whose `dropped` and last line add up to
  more rows than its lines' cells could fill. A forged snapshot could carry a
  line such as `Some(usize::MAX)`, which a host following the reflow indexes and
  adds with, and panics. The reflow is checked against the history's capacity,
  not against the grid as it is now: output and resizes after it change the grid
  and not the reflow.

## [0.2.0] - 2026-11-29

### Added

- **An optional `serde` feature, off by default: `Screen` serializes and
  deserializes**, all of it (both grids, the history and its packed rows, the
  cursor and the saved cursor, the pen, hyperlinks, modes, tab stops, the last
  character for REP, the reflow and alternate-screen options), as do the public
  types it holds (`Cell`, `Color`, `Hyperlink`, `CursorStyle`,
  `MouseProtocolMode`, `Reflow`). Deserializing refuses, with an error, a screen
  whose grids are not as the parser keeps them (a cursor or scroll region off
  its grid, rows of the wrong count or width, a history over its limit, a row of
  history that does not unpack), whose cells hold what the screen never writes
  (wide flags as it never sets them, a second half with no first, attributes or
  modes no program sets), or whose parts disagree (the two screens' sizes, tab
  stops, the pen's hyperlink); `Screen`'s documentation lists the rest, and what
  it lets stand. The serialized form is this version's own and carries no
  version.
- **`vt1k::VERSION`**, the crate's version, for a host to key a serialized
  screen on: one loads only into the version that wrote it.
- **`Parser::from_screen` and `Parser::from_screen_with_callbacks`** build a
  parser going on from a screen, a deserialized one say, with a fresh
  escape-sequence parser.
- **`Parser::is_idle`**: no escape sequence and no UTF-8 character is open, so a
  parser built from the screen at that point reads the rest of the output as
  this one would. vte keeps its state private, so the parser follows it with a
  transcription of vte 0.15.0's state machine.
- **`Screen` implements `PartialEq` and `Eq`**, comparing its bookkeeping as
  well as what it shows, so screens that show the same can compare unequal.

### Changed

- **vte is pinned to 0.15.0** (it was `0.15`): the idle tracker transcribes that
  version's state machine.
- **A `Cell`'s `Debug` shows its text**, not its whole byte buffer, whose bytes
  past the text equal cells may differ in.

## [0.1.1] - 2026-11-28

### Changed

- **A character widened by what combines with it (U+FE0F) in the last column
  stays there, one column wide, and what follows wraps**, as tmux 3.8 does. It
  moved to the next row's start, as vt100's does, which on the scroll region's
  bottom row left a wide cell with no second half (or, on a one-row screen, the
  character only in the history), and on a screen one column wide put the cursor
  past the screen's width. Widened where it fits, it takes two columns as
  before.

### Fixed

- **Output cut across `Parser::process` calls in the middle of a UTF-8 character
  reads as one call reads it.** vte 0.15 carries such a character into the next
  call itself, and there dropped the characters after it when an invalid byte
  followed soon after (`\xcc` then `\x81e\x83` lost the `e`), and printed a C1
  control completed that way (`\xc2` then `\x85`) as a character instead of
  executing it, so REP after it repeated the character before. The parser now
  holds an unfinished character back until the next call.
- **`Screen::contents_between` no longer panics on a start column past the
  screen's width** (with the end on a later row): the start row then gives
  nothing, as any other range past the screen does.
- **The view scrolled back shows the history as wide as the screen.** After a
  narrowing resize without reflow, a row of history wider than the screen was
  shown whole, so `Screen::cell` gave cells past the screen's last column; they
  are cut off now (the history itself still keeps them, `Screen::line_cells`).

## [0.1.0] - 2026-10-26

### Added

- **The screen**: `Parser` reads a program's output (with vte) into a `Screen`
  of cells, history, cursor and modes, telling `Callbacks` of what it does not
  keep. Its API and behaviour follow vt100 0.18 with the kryptic-sh fork's
  additions (OSC 8 hyperlinks, underline styles and colours, lines read by
  number, the normal screen under the alternate one, reflow on a width change),
  checked against it by a differential test.
- **History rows packed small**: a row that scrolls into the history is kept as
  its text, a byte a cell and runs of attributes, instead of full cells;
  `Screen::line_cells` unpacks one when asked.
- **Blink, hidden, strikethrough and overline kept**, which vt100 ignored: SGR 5
  or 6, 8, 9 and 53 set them and 25, 28, 29 and 55 reset them, as tmux's
  input_csi_dispatch_sgr (`Cell::blink`, `hidden`, `strikethrough`, `overline`).
  A cell takes two bytes more for them.
- **The alternate screen, mouse modes, scroll region and cursor as tmux keeps
  them**: 47, 1047 and 1049 each switch to a cleared alternate screen with the
  cursor where it was (1049 saving it for the way back,
  `Screen::alternate_saved`), and a host can turn the switches off
  (`Screen::set_alternate_allowed`); mode 9 is not taken, resetting any of 1000
  to 1003 stops whichever is set, and 1005 and 1006 are kept apart
  (`Screen::mouse_utf8`); one scroll region serves both screens, DECSTBM ignores
  a region of fewer than two rows, and IL / DL outside it move the rows from the
  cursor down; DECSCUSR's shape survives a full reset and an odd one blinks
  (`Screen::cursor_blinking`, mode 12), focus reports (1004) and a very visible
  cursor (`CSI 34 l`) are modes. `CursorStyle::decscusr` gives a style's number.
  A full reset keeps reflow and the host's settings.
- **REP, SCP and RCP made as tmux makes them**: REP (`CSI b`) repeats only a
  character with nothing after it, and no further than the row's end; SCP and
  RCP (`CSI s`, `CSI u`) save and restore the cursor as `ESC 7` and `ESC 8`.
- **Tab stops kept as tmux keeps them**, where vt100's were fixed every 8
  columns: HTS (`ESC H`) sets one, TBC (`CSI g`, 0 or 3) clears one or all, CBT
  (`CSI Z`) goes back, and HT past the last column leaves the cursor there, as
  tmux's. A new width or a full reset brings back the defaults.
  `Screen::tab_stops` lists them and `Screen::reset_tab_stops` puts the defaults
  back.
- **Insert mode and autowrap kept**, which vt100 ignored: in insert mode
  (`CSI 4 h`, `Screen::insert_mode`) text pushes the rest of its row right;
  without autowrap (`CSI ? 7 l`, `Screen::autowrap`) text stops at the last
  column, overwriting it, and a wide character that does not fit is left out, as
  tmux's screen_write_cell.

[Unreleased]: https://github.com/kryptic-sh/vt1k/compare/v0.2.2...HEAD
[0.2.2]: https://github.com/kryptic-sh/vt1k/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/kryptic-sh/vt1k/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/kryptic-sh/vt1k/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/kryptic-sh/vt1k/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/kryptic-sh/vt1k/releases/tag/v0.1.0
