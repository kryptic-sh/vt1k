# Backlog

What is not done yet, and why.

- **OSC colours stay in tmxr**: OSC 4 / 104 (palette entries) and OSC 10 / 11 /
  12 queries are split out by `tmxr_term::modes::ModeSplitter`, as is the DCS
  passthrough (`dcs.rs`). vte without `std` keeps 16 of an OSC's parameters, so
  an OSC 4 setting more than about seven entries would reach vt1k cut short;
  taking them in would need a vte with `std` (an unbounded OSC buffer) or vt1k
  reading OSCs itself.
- **A screen's own rows are full cells** (`Cell`'s size is asserted in
  `cell.rs`): fine for a screen's worth, and what lets `Screen::cell` hand out a
  reference. Only the history is packed.
- **Kept from vt100 where it panics instead**: a character widened by what
  combines with it (U+FE0F) at the end of a one-column row, then a combining
  character, or `CSI @` with the cursor past the row's end, panic in vt100; vt1k
  leaves out what would go off the row. The parity test ends a session there
  once vt1k has gone through it.
- **Not kept from vt100 on purpose**: scrolling vt100's view widens the rows of
  history it shows, which clears their wrap flags, so merely viewing the history
  changed a later reflow. vt1k's view is a separate unpacked copy. The parity
  test scrolls copies of both screens for that reason.
- **Where vt1k keeps more than vt100, the parity test looks away**: autowrap
  (`CSI ? 7`) is left out of its modes; SGR codes only vt1k keeps are not fed
  directly, and a session ends where vt100 is handed one all the same (a partial
  colour leaves one over: 555 of 3000 release-build sessions on 2026-10-24), as
  from there the two differ on purpose. Insert mode, HTS, TBC, REP, SCP, RCP,
  DECSTBM and DECSCUSR are never fed, nor the DEC modes for the alternate
  screen, the mouse, focus reports and the cursor's blinking, and HT only from a
  row's start; vt100's reflow is set again after each step, as its full reset
  turns it off. These are checked against tmux instead, in tmxr's oracle.
- **Not checked**: the formatted and diff writers vt100 has
  (`contents_formatted`, `state_diff`, …) are left out, as neither tmxr nor hjkl
  uses them.
- **Drop the vte 0.15.0 `advance_partial_utf8` workaround once vte releases a
  fix.** Already reported upstream (alacritty/vte#173, open; checked 2026-11-28)
  and fixed by the maintainer in alacritty/vte#174 (open, not merged or released
  then), so we did not report it again. When a character carried from one
  `advance` call is completed by the next and the bytes copied with it decode as
  more than one character before an invalid byte (`valid_bytes > 0` in its `Err`
  arm), it prints only the first and returns `valid_bytes - old_bytes` as
  consumed, dropping the rest (`[0x88, 0xCC]` then `[0x81, b'e', 0x83]` loses
  the `e`); and both of its print paths print a C1 control as a character where
  the ground state executes it. vt1k works around both in `Parser::process` (an
  unfinished character is held back), and the parity test cuts vt100's input at
  a character's start, since vt100 has the same bug. With a vte release carrying
  the fix, remove the hold-back from `Parser::process`, keep
  `tests/split_utf8.rs` (it must still pass), and cut vt100's input anywhere
  again only if vt100 has the fixed vte too.
- **A wide character without its second half: needs the owner's call.** Found by
  the parser fuzz target's bounds check, which therefore checks a wide
  character's second half only outside the last column and not once the screen
  was one column wide. (One widened by U+FE0F in the last column now stays one
  column wide, as tmux's, so it no longer leaves half a character.) Verified
  with probes on the tree (2026-11-28), not against tmux:
  - A wide character rewrapped into one column keeps only its first half, and
    rewrapped wider again it still has none (`a日b` at 4 columns, then 1, then
    4: the history row is `a`, `日` with no continuation cell). Giving it back
    in `Grid::reflow` (a continuation after a line's trailing wide cell) was
    tried and moves the cursor where vt100's reflow does not (parity seeds 103
    and 110), so it was left out. Whether a wide character in one column is kept
    (vt100, vt1k's reflow and view) or cleared (`Row::set_truncated` on a
    narrowing resize) is the question.
  - Without autowrap, a combining character after one written into the last
    column combines with the cell before it (`CSI ? 7 l`, `abc❤`, U+FE0F on 2x4
    shows `abc\u{fe0f}❤`), since the cursor stays on the last column. Whether
    tmux does the same is unverified.
- **Fuzzing coverage**: each target ran 120 seconds or less locally
  (2026-11-28); the nightly CI run is the long one. The fuzz crate's
  `Cargo.lock` is not committed (the repository ignores lockfiles), so its CI
  job runs without `--locked`, unlike tmxr's.

## Scope PR CI runs to the jobs a change needs (asked by the owner, 2026-11-28)

A pull request runs every CI job, whatever files it touches. Run only the jobs
whose inputs changed, judged from the PR's changed files. Not started.

- **What exists:** pull requests run `ci.yml` in full; no workflow filters by
  path.
- **How, without a new dependency:** a first job lists the PR's changed files
  against its base (`git diff --name-only`) and maps them to the jobs that need
  them, and the other jobs read its outputs in their `if:`. Changes to
  `.github/`, the lockfile or the toolchain pin select everything; in a Cargo
  workspace a changed crate selects its reverse dependencies too. A path-filter
  action such as `dorny/paths-filter` would be a new dependency, which is the
  owner's call.
- **Keep:** pushes to the default branch, tags and scheduled runs still run
  everything. A skipped job says why in the run summary rather than passing
  silently, and since a job skipped by `if:` reports as skipped, required checks
  and any release job's `needs` must tolerate it; one summary job to require is
  the usual answer.

## CI

- **The release through the shared actions is unverified until the next tag.**
  (2026-12-14.) `.github/workflows/ci.yml` now runs `github-release` and
  `crates-publish` from kryptic-sh/actions; only their dry runs (the
  `rehearse-release` job on main) have been exercised. Check the next cut's
  `github-release`, `publish-crates` and `tag-release-status` jobs, and that the
  crate is on crates.io.
- **`CARGO_REGISTRY_TOKEN` moves to the `release` environment.** It is an org
  secret today. The owner sets it as a `release` environment secret on this
  repository (the environment and its `v*` tag policy are created separately),
  then the org secret can go. `publish-crates` is the only job that reads it.
- **`fuzz.yml` stays on its own setup steps** (`setup-rust-toolchain` on
  nightly, `rust-cache`, `install-action`): the migration covered `ci.yml`, and
  the fuzz runs were left as they were. Moving them onto `rust-setup` is
  deferred.

## Screen

- **Parked: alternate-screen resize fixes on branch `park/alt-screen-fixes`**
  (2026-11-29, a5779f8, unreviewed). It fixes the two entries below (`tab` /
  `back_tab` panicking once the screens' sizes part; `Parser::ris` taking the
  normal screen's size), passes the lost-rows callback through
  `Screen::alternate_off` (rows the normal screen's history lost there never
  reached `Callbacks::on_scroll`, found by tmxr), and adds
  `Screen::pending_reflow` (asked for by tmxr, so its snapshot need not clone
  the screen). Left: run the gate (clippy, fmt, tests with and without
  `--all-features`, the release parity test, the fuzz crate's on Linux) and the
  mutation checks (a scratch script undid each fix; the first three fixes' tests
  went red then, and the lost-rows test needed its expectation corrected, done
  on the branch, not yet re-run); a coder-reviewer loop to a clean review; then
  merge to main and tell tmxr's session the sha, which cuts the release itself.
  Before changing `src/screen/snapshot.rs` or the serialized form further, tell
  tmxr: its golden snapshot test pins vt1k's body bytes.
- **`Screen::tab` and `Screen::back_tab` panic once the screens' sizes part.**
  (2026-11-29, reproduced on `main`.) A parser 24x80, `set_reflow(true)`, feed
  `\x1b[?1049h`, `Parser::set_size(24, 40)`, `set_reflow(false)`, then feed
  `\x1b[?1049l\x1b[3g\t`: the alternate screen goes without resizing the normal
  screen (reflow is off by then), the tab stops are 40 (the alternate screen's
  width) on an 80-column screen, and `tab` panics at `self.tabs[c]`, "the len is
  40 but the index is 40". `\x1b[?1049l\x1b[3g\x1b[999C\x1b[Z` panics the same
  way in `back_tab` (index 78). A serialized screen in that state is refused
  ("the screens are not the same size"), so a host replays instead. A fix would
  resize the normal screen on the way back whatever reflow is now, or keep the
  tab stops as wide as the widest screen.
- **`Parser::ris` builds the new screen at the normal screen's size.**
  (2026-11-29, reproduced on `main`.) While the alternate screen shows at
  another size (reflow on, resized while it showed), `ESC c` gives a screen of
  the normal screen's old size: 24x80 after a resize to 10x40, so the screen no
  longer matches the terminal the host sized. It would take the alternate
  screen's size while it shows (the size the host last set).
- **What a deserialized screen's check lets stand.** (2026-11-29.) Considered
  and not refused, as the parser leaves them: a wide first half with no second
  half after it (a screen once one column wide keeps one mid-row, and
  `Row::clear_wide` then clears the cell after it); a first half whose text
  combining characters made narrow (the wide flag is only worked out again on
  U+FE0F). Refusing either would refuse real screens.
- **`Parser::is_idle`'s check of vte's partial character cannot fail through
  `Parser`.** (2026-11-29.) vte keeps part of a character at a call's end only
  when the parser holds back the next character's first byte, so `held_len == 0`
  already implies it. It is kept so the tracker follows vte whole, not leaning
  on the parser; only `idle.rs`'s own tests, which drive the tracker without the
  parser's holding back, can show it wrong.
- **A deserialized screen's pending reflow is checked against the history's
  capacity only.** (2026-11-29.) `Reflow::check` refuses what no reflow gives
  (lines out of order, none, or past a full history and the tallest screen, more
  rows dropped than the lines could fill), but `Screen::reflowed` is replaced on
  each reflow and kept through output, height-only resizes and
  `clear_scrollback`, so nothing in the grid as it is now bounds it, and the old
  and new widths are not kept. So a forged line can still reach as far as the
  capacity plus `u16::MAX`, and a long forged `lines` widens the bound on
  `dropped`: a host should still not allocate by a reflow's numbers unchecked.
  Keeping the reflow's grid sizes in `Reflow` would tighten it, at the cost of a
  change to the serialized form.
- **The fuzz crate's docs warn** (2026-11-29):
  `cargo doc --manifest-path fuzz/Cargo.toml --no-deps` reports `parser` linking
  to the private `check_bounds` and `capture` to the private `check_reads`; CI
  does not build those docs.
- **A program can grow the hyperlink table without end.** (2026-12-23, read in
  `Screen::set_hyperlink`, not reproduced or measured.) Each distinct OSC 8 link
  is pushed onto `Screen::hyperlinks` and found again with a linear
  `position()`. A link takes under ten bytes of output and costs a slot of two
  strings and a copy of its address, so memory grows several times faster than
  the output, and the search is quadratic, so the parser stalls first. Past
  `u16::MAX` links the text is written unlinked, but each new link is still
  pushed. Stopping the pushes there would not be enough: the search would still
  run over that many for every link. The fix (approved 2026-12-23): a cap of
  4096; when full, a sweep frees a quarter of the table, unused slots first,
  then the links last used furthest back, zeroing them in their cells; slots are
  reused, so `clear_hyperlinks` zeroes the cells too; a sorted index, not
  serialized, for the search; the serialized bytes stay. Reuse must also be safe
  on load: `Screen::check` refuses a longer table, duplicate links and a cell
  that names an empty or missing slot; zeroing a link in a history row repacks
  it (equal runs merged, trailing blanks dropped), or vt1k refuses its own
  snapshot. tmxr's copy mode keeps bare link numbers (`CopyMode::lines`, looked
  up in `render.rs`, `mouse_hyperlink` and `copy_cursor_hyperlink`), so it must
  copy the links in before any vt1k release with this. vte's `no_std` build cuts
  one OSC at its `MAX_OSC_RAW`; a build that turns on vte's `std` has no such
  cut. `clear_hyperlinks` leaves the entries as `None`. vt100's code is the
  same. In progress on `fix/hyperlink-table` as slice 1 of
  [plan 02](plan/02-refactor.md).
