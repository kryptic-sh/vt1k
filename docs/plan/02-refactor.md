# 02: refactor

Status: **planned**, 2026-12-23, asked for by the owner. Slice 1 is approved by
the owner and in progress on `fix/hyperlink-table`. Nothing else is done.

The rules are in [AGENTS.md](../../AGENTS.md). No other code changes until the
owner says so.

## Survey

Measured on 2026-12-23 at `04fcb94`, production / inline-test lines. A slice
measures its row again before it starts.

No file is past the limits (1,500 production or 3,000 test lines), and none is
over 1,000 production lines. These have a second responsibility:

| File              | Prod / tests | Verdict                                                                                         |
| ----------------- | ------------ | ----------------------------------------------------------------------------------------------- |
| `src/parser.rs`   | 811 / 0      | `parser/{perform,text,sgr}.rs`; `Parser` and `Terminal` stay                                    |
| `src/screen.rs`   | 782 / 0      | `screen/{modes,tabs,hyperlinks,view}.rs`; `Screen`, sizing and the alternate screen stay        |
| `src/grid.rs`     | 737 / 126    | `grid/{history,cursor}.rs`, beside `grid/reflow.rs`; rows, resize, erase and scroll stay        |
| `fuzz/src/lib.rs` | 834 / 0      | `{bounds,log,parser,chunking,capture,snapshot,made_inputs}.rs`; `TARGETS` and the cutting stay  |
| `src/cell.rs`     | 353 / 80     | leave: its serialized form is one more `impl` of `Cell`, and `packed.rs` shares its byte checks |

Every file under `src/`, the fuzz crate and `tests/parity.rs` were read in full,
as were the workflows. The other test files were read in part. No other file
needs a split.

## Long functions

| Function                    | Lines | Cut at                                                                  |
| --------------------------- | ----- | ----------------------------------------------------------------------- |
| `Terminal::csi_dispatch`    | 152   | cursor position, DECSTBM, SM / RM, DECSCUSR, TBC: a method each         |
| `tests/parity.rs` `run`     | 144   | feeding both parsers one chunk; comparing the two                       |
| `Grid::reflow`              | 123   | joining rows into lines; laying the lines out; installing the result    |
| `Terminal::sgr`             | 93    | reading an extended colour (38, 48, 58): a colour, a stop, or unhandled |
| `check_reads` (fuzz)        | 91    | rows, `contents`, `contents_between`, lines: a check each               |
| `Terminal::text`            | 75    | writing a character with width; adding a combining one                  |
| `snapshot_roundtrip` (fuzz) | 70    | the run resumed at every idle point                                     |
| `Grid::set_size`            | 65    | taking rows off the top or back from the history                        |

Counted as the lines from `fn` to its closing brace.

## Names

"Users" means a crate that depends on vt1k. Before 1.0 no old name is kept. A
renamed function, type or trait method is a compile error for its callers, so no
old name is silently ignored. The serialized `Screen` is postcard, which writes
no names, so no rename here moves its bytes. The environment variables are the
workflows' own; see "What breaks silently here".

| Old                                    | New                                           | Kind                 | Users see it                               |
| -------------------------------------- | --------------------------------------------- | -------------------- | ------------------------------------------ |
| `Screen::fgcolor`, `bgcolor`           | `fg_color`, `bg_color`                        | functions            | yes                                        |
| `Cell::fgcolor`, `bgcolor`             | `fg_color`, `bg_color`                        | functions            | yes                                        |
| `Screen::hide_cursor`                  | `cursor_hidden`                               | function             | yes: it reads a flag, it hides nothing     |
| `Screen::scrollback`, `set_scrollback` | `scrollback_offset`, `set_scrollback_offset`  | functions            | yes: it is the view's offset, not a length |
| `Screen::alternate_saved`              | `alternate_saved_cursor`                      | function             | yes                                        |
| `UnderlineStyle::sgr`                  | `to_sgr`                                      | function             | yes                                        |
| `CursorStyle::decscusr`                | `to_decscusr`                                 | function             | yes                                        |
| `Callbacks::on_scroll`                 | `row_lost`                                    | trait method         | yes: not every scroll calls it             |
| `capture::RowContents`                 | `LostRow`, exported at the root               | type, module         | yes                                        |
| `Parser::new`'s `scrollback`           | `scrollback_capacity`                         | parameter            | in the docs only                           |
| `Screen`'s field `grid`                | `normal_grid`                                 | field                | no (see below)                             |
| `Screen::grid`, `grid_mut`             | `active_grid`, `active_grid_mut`              | functions            | no                                         |
| `Row::wrap`                            | `set_wrapped`                                 | function             | no                                         |
| `Reflow::MOST`                         | `GRID_SIDE_MAX`                               | constant             | no                                         |
| `CONTENT_BYTES`                        | `CONTENT_MAX_BYTES`                           | constant             | no                                         |
| `ALL` (`attrs.rs`)                     | `ALL_BITS`                                    | constant             | no                                         |
| `BASE64`, `CLIPBOARD_SELECTOR`         | `BASE64_ALPHABET`, `CLIPBOARD_SELECTORS`      | constants            | no                                         |
| `COLOUR_BYTES`, `colour_*`             | `COLOR_BYTES`, `color_*`                      | constant, functions  | no: one spelling in names, as `Color`      |
| `PARSER_HEADER`                        | `PARSER_HEADER_BYTES`                         | constant             | no                                         |
| `ROUNDTRIP_ROWS`, `ROUNDTRIP_COLS`     | `ROUNDTRIP_MAX_ROWS`, `ROUNDTRIP_MAX_COLS`    | constants            | no                                         |
| `SMOKE_SECONDS`, `LONG_SECONDS`        | `VT1K_FUZZ_SMOKE_SECS`, `VT1K_FUZZ_LONG_SECS` | environment variable | maintainers only (`fuzz.yml`)              |
| `SECONDS_TO_RUN`, `TARGET`             | `VT1K_FUZZ_SECS`, `VT1K_FUZZ_TARGET`          | environment variable | maintainers only (`fuzz.yml`)              |
| `TAG`                                  | `VT1K_TAG`                                    | environment variable | maintainers only (`ci.yml`, two steps)     |

`grid` is the normal screen's, while `grid()` is the one in view.
`Terminal::ris` read the field where it meant the function (the bug fixed on the
parked branch).

Test names that do not state a claim:

| Old                                         | New                                                        |
| ------------------------------------------- | ---------------------------------------------------------- |
| `they_survive_the_history`                  | `sgr_attributes_survive_the_history`                       |
| `a_new_screen`                              | `a_new_screen_survives_serialization`                      |
| `colours_and_attributes`                    | `colors_and_attributes_survive_serialization`              |
| `wide_and_combining_characters`             | `wide_and_combining_characters_survive_serialization`      |
| `hyperlinks_including_one_cleared`          | `hyperlinks_survive_serialization_cleared_ones_too`        |
| `the_alternate_screen`                      | `the_alternate_screen_survives_serialization`              |
| `scrollback_full_and_scrolled_back`         | `a_full_history_scrolled_back_survives_serialization`      |
| `modes_tabs_scroll_region_and_saved_cursor` | `modes_tabs_region_and_saved_cursor_survive_serialization` |
| `the_character_rep_repeats`                 | `the_character_rep_repeats_survives_serialization`         |
| `resized_and_reflowed`                      | `a_resized_and_reflowed_screen_survives_serialization`     |
| `reflow_and_alternate_screen_allowed`       | `the_hosts_options_survive_serialization`                  |
| `decstbm_as_tmuxs`                          | `decstbm_behaves_as_tmuxs`                                 |
| `il_and_dl_outside_the_region_as_tmuxs`     | `il_and_dl_outside_the_region_behave_as_tmuxs`             |
| `mouse_modes_as_tmuxs`                      | `mouse_modes_behave_as_tmuxs`                              |
| `the_cursors_shape_and_blinking_as_tmuxs`   | `the_cursors_shape_and_blinking_behave_as_tmuxs`           |

### Who follows a rename

**The parity test** calls vt1k and the original vt100 through one macro, so a
rename cannot be a plain search and replace:

- `describe_cell!` and `describe!` take the method names as arguments:
  `fg_color`, `bg_color`, `cursor_hidden` and `scrollback_offset` for vt1k,
  `fgcolor`, `bgcolor`, `hide_cursor` and `scrollback` for vt100.
- The `set_scrollback` calls on the two copies are renamed on vt1k's side only.
- `callbacks!` is used for vt1k only, so it takes `row_lost` and `LostRow`.
  `impl vt100::Callbacks for OldLog` keeps `on_scroll` and `RowContents`.
- The test compares `Debug` text, so the variant names of `Color`,
  `UnderlineStyle`, `CursorStyle`, `MouseProtocolMode` and
  `MouseProtocolEncoding` stay.

**The fuzz crate** is its own workspace. The root gate does not compile it, so a
rename that passes there can still break it: `reads`, `check_bounds`,
`check_reads`, `Log`, `Host` and `Lost` use renamed names.

**tmxr** takes `vt1k = "0.2.2"` from crates.io, so nothing breaking reaches it
until it raises the requirement (slice 1 is the exception; see the release
order). Then it follows:

| Change                         | In tmxr                                                                                                                                             |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `fg_color`, `bg_color`         | `backend.rs`, `copy/model.rs`, the compat oracle's `driver.rs`, two e2e files                                                                       |
| `cursor_hidden`                | `render.rs`, `vars.rs`, `emulator.rs`, `sync.rs`                                                                                                    |
| `scrollback_offset` and setter | `copy/model.rs`, `emulator.rs`, its snapshot tests                                                                                                  |
| `alternate_saved_cursor`       | `emulator.rs` (its own wrapper may keep its name)                                                                                                   |
| `to_sgr`, `to_decscusr`        | `emulator.rs`, `sync.rs`, `backend.rs`                                                                                                              |
| `row_lost`, `LostRow`          | `impl Callbacks for Hooks` in `emulator.rs`                                                                                                         |
| `HyperlinkId` (slice 15)       | `sync.rs` (`Frame::links`, `Frame::check`, `Shown::hyperlink`), `copy/mod.rs` (`view_link`, `cursor_link`), `copy/model.rs`, `render.rs`, `vars.rs` |

tmxr's own `hide_cursor` methods (on its frame and backend types) are not vt1k's
and keep their names.

**Other siblings.** `gpur` (`cell.fgcolor`, `bgcolor`, `screen.hide_cursor` in
tests) and `hjkl` (`fgcolor` in its PTY harness) take `vt1k = "0.1"` as a
dev-dependency. They follow only when they move to the release with these names.

## Rust idiom

- **A magic number for a mode.** `Screen::alternate_on` and `alternate_off` take
  `mode: u16` and test `mode == 1049`. It becomes a two-variant enum
  (`AlternateSwitch::{Plain, SavingCursor}`), chosen in `Terminal::dec_mode`.
- **A sentinel.** `Screen::link` and `Cell::link` are `u16` with 0 for none, and
  `Cell::hyperlink_id` hands out a bare `NonZeroU16`. They become
  `Option<HyperlinkId>`, with the bytes unchanged (slice 15 says how).
- **Public items without docs:** 25. `Parser`'s `screen`, `screen_mut`,
  `callbacks`, `callbacks_mut`, `screen_and_callbacks_mut`; `Screen`'s
  `alternate_screen`, `application_keypad`, `application_cursor`, `hide_cursor`,
  `bracketed_paste`, `mouse_protocol_mode`, `cursor_style`; `Cell`'s `fgcolor`,
  `bgcolor`, `bold`, `dim`, `italic`, `underline_style`, `inverse`; and six
  `CursorStyle` variants. Counted by reading. `-W missing_docs` should confirm
  it, and `#![warn(missing_docs)]` keeps it.
- **No `Debug`:** `Parser` and `RowContents`, both public. `Parser` cannot
  derive it, as `vte::Parser` has none: it is written by hand, ending in
  `finish_non_exhaustive`.
- **Lints not adopted:** `fuzz/Cargo.toml` has no `[lints.clippy]`
  (`grep -c lints fuzz/Cargo.toml` prints 0). It takes the root's table.
- **Two dead arms.** `csi_dispatch`'s `(None, _)` and `(Some(b'?'), _)` do what
  its final arm does (with no first intermediate there is no second). Delete
  them. `(Some(b' '), _)` differs and stays.

No `allow`, no untyped public error (refusals reach users through serde's
error), and no `unwrap` on output or on a serialized screen were found in
`src/`. The index in `Screen::tab` and `back_tab` that output can push past the
end is fixed on the parked branch.

## Slices, in build order

The two fixes and the safety nets first, then moves, cuts, renames and idiom.

A move slice is proven by the old and new lines compared by script (only `mod`,
`use`, module docs, `impl` headers, visibility and the references the move makes
wrong may differ), the script first shown to catch a planted change; and by the
same test names before and after. It must not break the public paths, which are
re-exported, or the serialized bytes. One commit per new module.

**Fixes and safety nets**

0. **Land `park/alt-screen-fixes`** (`a5779f8`, unreviewed). Finish what
   [the backlog](../backlog.md) lists for it: gate, mutation checks, review. A
   trial merge on 2026-12-23 conflicts only in `CHANGELOG.md` and
   `docs/backlog.md`. The same slice corrects the fuzz crate's words that the
   fix makes wrong: `parted_sizes` and `PARTED_SIZES_OUTPUT` in
   `fuzz/src/lib.rs` and `alternate_sizes_apart_reflow_off` in
   `fuzz/tests/replay.rs` still say the output panics.
1. **Cap the hyperlink table** at 4096 (approved 2026-12-23).
   `Screen::set_hyperlink` pushes every distinct link and finds it with a linear
   `position()`, so output can grow memory without end, and the quadratic search
   stalls the parser first.
   - When the table is full, a sweep frees a quarter of it: unused slots first,
     then the links last used furthest back, zeroing them in their cells. A new
     link always works, and the oldest lines lose theirs.
   - Slots are reused, so `clear_hyperlinks` zeroes the cells too.
   - Zeroing a link in a history row repacks the row (equal runs merged,
     trailing blanks dropped), or vt1k refuses its own snapshot.
   - The search goes through a sorted index that is not serialized. The
     serialized bytes stay.
   - `Screen::check` also refuses a table longer than the cap, duplicate links,
     and a cell that names an empty or missing slot.
   - `Cell::hyperlink_id`'s docs say the id is valid only until the next output.
   - Proof, each seen to fail first: a link past the cap still works and the
     oldest cell has lost its link; after `clear_hyperlinks` a new link does not
     show on an old cell; a screen reloads equal after a sweep and after
     `clear_hyperlinks`; a parser resumed before a sweep matches an unbroken
     run; a forged table (too long, a duplicate) and a forged cell (an empty
     slot, a missing one) are refused.
   - Must not break: the pen's link stays one the table holds, and the parity
     test. `Row::insert` inside a linked wide character leaves a blank cell that
     keeps its link. Clearing it changes `Row::used`, while vt100 still counts
     the cell. So a parity session ends at `clear_hyperlinks` when such a cell
     exists, and a vt1k-only test covers the case.

   It goes out with slice 0 in one patch release, after tmxr's change (see the
   release order below).

2. **Safety nets**, a commit each.
   - Pin the serialized bytes. tmxr's golden file holds vt1k's version, so every
     release turns it red and it is written again, and its pane has no
     hyperlink, held frame, mouse mode or cursor shape. A unit test in
     `screen/snapshot.rs` compares several screens with committed bytes
     (`VT1K_WRITE_GOLDEN=1` writes them). Between them they hold every variant
     of `Color`, `CursorStyle` and `MouseProtocolMode`, a live and a cleared
     link and a pending reflow. It is a unit test because no output sets
     `MouseProtocolMode::Press`. Proof: swapping two fields in `Fields`, or two
     variants of `Color`, turns it red. AGENTS.md's line on the bytes names this
     test.
   - Check doc links in CI: `doc: 'true'` and `doc-rustdocflags: '-D warnings'`
     on the Linux job's pinned `rust-checks` action, and fix what it reports.

**Moves**

3. **`src/parser.rs`:** `sgr` to `parser/sgr.rs`; `char_width`, `should_wrap`,
   `text`, `text_cleanup`, `cell`, `cell_mut`, `rep` and `BLANK` to
   `parser/text.rs`; `impl vte::Perform`, `lf`, `ris`, `ed`, `el`, `dec_mode`,
   `first`, `BASE64` and `CLIPBOARD_SELECTOR` to `parser/perform.rs`. `Parser`,
   `Terminal`, `on_row` and `alternate` stay. Must not break: the parity and
   split-UTF-8 tests.
4. **`src/screen.rs`:**
   - `screen/modes.rs`: the mode constants, `MouseProtocolMode`,
     `MouseProtocolEncoding`, `CursorStyle` and `cursor_style`, the mode flags'
     readers (`origin_mode` among them), `set_mode`, `clear_mode`, `mode`.
   - `screen/tabs.rs`: `TAB_WIDTH`, `default_tabs` and the tab methods.
   - `screen/hyperlinks.rs`: `Hyperlink`, its methods, the cap, the sweep and
     the index.
   - `screen/view.rs`: `set_scrollback`, `scrollback`, `scrollback_len`,
     `scrollback_capacity`, `normal_screen_scrollback_capacity`,
     `clear_scrollback`, `contents`, `rows`, `contents_between`, `cell`, the
     line and normal-screen readers and `row_wrapped`.

   Must not break: `screen/snapshot.rs`'s `super::` imports.

5. **`src/grid.rs`:** `History` and the view and line readers to
   `grid/history.rs`; `Pos` and the cursor's moves to `grid/cursor.rs`.
   `reflow.rs` and `grid`'s tests read `History`'s fields, which become
   `pub(super)`.
6. **`fuzz/src/lib.rs`:**
   - stays: `Target`, `TARGETS`, `chunks`, `size`;
   - `bounds.rs`: `check_bounds`, `Host`;
   - `log.rs`: `Log`;
   - `parser.rs`: `parser`;
   - `chunking.rs`: `Seen`, `reads`, `feed`, `chunking`;
   - `capture.rs`: `Lost`, `used`, `has_full_reset`, `text_of`, `check_reads`,
     `capture`;
   - `snapshot.rs`: the `ROUNDTRIP_*` items, `snapshot_roundtrip`,
     `check_reflow`, `check_reloads`, `snapshot_load`;
   - `made_inputs.rs`: the `PARTED_*` items, `parted_sizes`, `pending_reflow`,
     `forged_reflow_lines`, `pending_reflow_with_line`.

   Everything public is re-exported from the root (`fuzz_targets/`,
   `tests/replay.rs` and the example use it). Must not break: the `TARGETS`
   names. AGENTS.md's "the fuzz targets (`fuzz/src/lib.rs`)" becomes
   `fuzz/src/`.

**Cuts.** Each is proven by putting the pieces back and comparing with the old
function, and by the tests. One commit per function.

7. `csi_dispatch`, `sgr` and `text`. The two dead arms go first, in their own
   commit.
8. `Grid::reflow` and `Grid::set_size`. The parity test compares reflow with
   vt100, at 3000 cases.
9. `check_reads`, `snapshot_roundtrip` and `tests/parity.rs` `run`. Proof for
   `run`: a planted difference still fails it.

**Renames.** One commit per name; each public one adds its `Breaking` entry.
Proven by the tests, the bytes test, and `git grep` for the old name.

10. The private names, constants and test names, `Screen`'s `grid`, `grid()` and
    `grid_mut()` among them. `Fields` follows `grid`, or it does not compile.
11. The public names: `fg_color` / `bg_color`, `cursor_hidden`,
    `scrollback_offset`, `alternate_saved_cursor`, `to_sgr`, `to_decscusr`,
    `row_lost`, `LostRow`. The parity macros change with the first of them, and
    slice 9's planted difference is shown to fail it again after the last.
12. The workflows' variables, and `exclude = ["/AGENTS.md"]` in `Cargo.toml`,
    which has neither `exclude` nor `include`. Proof: `cargo package --list` no
    longer names it; a `workflow_dispatch` run of `fuzz.yml`; and the duration
    of the next push run, since only a push takes the smoke branch and a missed
    `SMOKE_SECONDS` falls through to the long one.

**Idiom**

13. `fuzz/Cargo.toml`'s lints and what they find, the missing docs,
    `#![warn(missing_docs)]`, and `Debug` for `RowContents` (by then `LostRow`)
    and, by hand, for `Parser`.
14. `AlternateSwitch`. Private.
15. `HyperlinkId`. Breaking. No byte moves:
    - `Fields` is serde's remote derive, so `Fields::link` takes
      `#[serde(with = "link_as_u16")]`, an adapter that writes 0 for none.
      Without it an `Option` would be written, which is other bytes.
    - `CellData` and `PackedRow` keep their `u16` and convert.
    - `HyperlinkId` serializes as its number and derives `Ord`, and converts to
      and from `NonZeroU16` in public: tmxr's `Frame::links` is
      `Vec<(NonZeroU16, Hyperlink)>`, and `Frame::check` collects the ids in a
      set.

## What breaks silently here

- **tmxr's copy mode** keeps bare link numbers (`CopyMode::lines`). Once slice 1
  reuses slots, a number kept there can open another address, with no error.
- **The serialized bytes.** A reordered or retyped field still compiles and
  round-trips. Only slice 2's test catches it.
- **The fuzz inputs.** `fuzz/seeds/snapshot_load/` are serialized screens, and
  two regressions in `fuzz/regressions/snapshot_load/` are not remade by
  `snapshot_seeds`. Their checks in `replay.rs` rely on the byte layout.
- **The fuzz crate**, which the root gate does not build.
- **Fuzz target names.** `TARGETS`, `fuzz_targets/`, the two input directories,
  `replay.rs`'s reasons and `fuzz.yml`'s corpus cache keys use them. No slice
  renames one: a renamed target silently starts with an empty corpus.
- **A workflow's `env.` name.** `fuzz.yml` picks `env.SMOKE_SECONDS` on a push
  and `env.LONG_SECONDS` otherwise. A missed `SMOKE_SECONDS` is empty, so a push
  run takes the long duration and still passes.
- **CI's test filters:** only `--test parity`. That file keeps its name.
- **Doc links.** CI runs no `cargo doc` until slice 2. Links in `README.md` and
  in the fuzz crate stay unchecked after it.
- **Docs that name files or symbols:** AGENTS.md's project section,
  `docs/backlog.md` (`cell.rs`, `idle.rs`, `Grid::reflow`, `Parser::process`),
  the module docs in `lib.rs`, and "above" and "below" in moved comments.
- No `include_str!`, `include_bytes!`, `#[path]`, `module_path!` or `file!` is
  in the tree today. Slice 2 adds `include_bytes!`, relative to its file.

## Checks

Each slice runs the commands in AGENTS.md's project section, plus
`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` for the doc
links. Only CI proves the Windows and macOS legs. No code is gated by OS, so
they are not expected to differ.

## Order against other plans and branches

- **`park/alt-screen-fixes`** changes `src/parser.rs`, `src/screen.rs` and
  `src/screen/snapshot.rs`, so it lands first (slice 0). If the owner drops it
  instead, `Screen::tab`'s panic stays in the backlog and the work starts at
  slice 1.
- **Plan 01** waits for a tag and touches no file here. The patch release of
  slices 0 and 1 would also close it.
- **The backlog's "Scope PR CI runs"** edits `ci.yml` and `fuzz.yml`: after
  slice 12.
- **Dependabot's `actions/cache` pull request** edits other lines of `fuzz.yml`:
  either order.
- **Releases, in order:**
  1. tmxr's copy mode copies the links in with its lines. It keeps bare link
     numbers in `CopyMode::lines`, looked up in `render.rs`, `mouse_hyperlink`
     and `copy_cursor_hyperlink`. This lands before any vt1k release with slice
     1: a patch release reaches tmxr through a dependency update.
  2. A patch release with slices 0 and 1. If tmxr is not ready, slice 0 can be
     released alone, cut before slice 1 lands.
  3. The breaking slices (11 and 15) together, as one minor release after
     slice 15. Tell tmxr before it, with the table above.

## Left alone

- `attrs.rs`, `callbacks.rs`, `capture.rs`, `color.rs`, `idle.rs`, `packed.rs`,
  `row.rs`: one responsibility each.
- Names from vt100, tmux or a protocol that read well: `rows`, `contents`,
  `ris`, `rep`, `sgr`, `resize`, `audible_bell`, and `from_sgr` /
  `from_decscusr`, whose names say which number they read, as a `TryFrom<u16>`
  would not.
- `Screen::modes` as a `u16` of bits: it is private, and only named constants
  reach it.
- The fuzz target `capture`, for the corpus reason above.
- `main` in `fuzz/examples/snapshot_seeds.rs` (62 lines): a script run by hand.
  CI compiles it and never runs it, so a cut has no automatic proof.

## Decisions for the owner

1. **Rename what came from vt100?** `Screen` and `Cell` share 45 methods by name
   with the kryptic-sh fork (31 and 14), and 34 with upstream vt100 0.18 (23 and
   11), which is the number for people moving from it. 7 of them change in
   either count (`fgcolor` and `bgcolor` on both; `hide_cursor`, `scrollback`
   and `set_scrollback` on `Screen`), plus `Callbacks::on_scroll` and
   `RowContents`, which upstream vt100 has too. All are compile errors for a
   caller. (a) Rename: clearer names; the parity test needs per-crate names, and
   tmxr, gpur and hjkl follow. (b) Keep vt100's names: the macro stays shared
   and no sibling changes. Recommended: (a), while 1.0 is not out.
2. **Release the fixes (slices 0 and 1) before the renames?** (a) Yes: tmxr gets
   them with no rename to follow, only the copy-mode change. (b) With the
   renames: one release, but tmxr waits. Recommended: (a).
3. **Public `Size` and `Position` types** for `Parser::new(rows, cols, …)`,
   `set_size`, `size`, `cursor_position` and `scroll_region`? (a) Add them: rows
   and columns cannot be swapped. (b) Keep the pairs: every caller and the
   parity test stay as they are. Recommended: (b).
