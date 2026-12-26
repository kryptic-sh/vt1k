# Land the parked alternate-screen resize fixes

2026-11-29

Three faults, in 0.2.2 and on `main`:

- `Screen::tab` and `Screen::back_tab` panic once the screens' sizes part. On a
  24x80 parser with `set_reflow(true)`, feed `\x1b[?1049h`, call
  `Parser::set_size(24, 40)` and `set_reflow(false)`, then feed
  `\x1b[?1049l\x1b[3g\t`: the alternate screen goes without resizing the normal
  screen, the tab stops are 40 on an 80-column screen, and `tab` panics ("the
  len is 40 but the index is 40"). `\x1b[?1049l\x1b[3g\x1b[999C\x1b[Z` panics
  the same way in `back_tab`.
- `Parser::ris` builds the new screen at the normal screen's size, so `ESC c`
  after a resize under the alternate screen gives one that no longer matches the
  terminal the host sized.
- Rows the normal screen's history loses in `Screen::alternate_off` never reach
  `Callbacks::on_scroll` (found by tmxr).

Branch `park/alt-screen-fixes` (`a5779f8`, unreviewed) fixes all three and adds
`Screen::pending_reflow`, which tmxr asked for so its snapshot need not clone
the screen. It is slice 0 of the [refactor plan](../plan/refactor.md), and waits
on the owner's answer to [whether it lands now](refactor-plan-decisions.md),
apart from the refactor.

Left:

- Rebase it on `main`. `CHANGELOG.md` conflicts, and so does the `Screen::check`
  comment in `src/screen/snapshot.rs`, which cites this item and which the
  branch rewrites. `docs/backlog.md` is gone, so drop the branch's changes to
  it.
- Run the gate (clippy, fmt, tests with and without `--all-features`, the
  release parity test, the fuzz crate's on Linux) and the mutation checks. A
  scratch script undid each fix: the first three fixes' tests went red then, and
  the lost-rows test needed its expectation corrected, done on the branch and
  not re-run.
- A coder-reviewer loop to a clean review, then merge to `main` and tell tmxr's
  session the sha, which cuts the release itself.
- File the follow-up the branch records: `Screen::check` still refuses the two
  sizes apart while the alternate screen shows with reflow off, though nothing
  known breaks in that state once the branch is in. Loading it waits on the
  snapshot fuzz targets and their replay showing it safe, and on telling tmxr
  first.
