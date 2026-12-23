# Backlog

Open work only, one line per item: its title, linked to its file in this
directory, and its issue number if it has one. The commit that closes an item
deletes its file and its line.

## Waiting on the owner

- [Tighten a loaded reflow's bound, or decline](loaded-reflow-bound.md)
- [Give the refactor its go-ahead and answer its questions](refactor-plan-decisions.md)

## CI and release

- [Move `fuzz.yml` onto the shared `rust-setup`](fuzz-workflow-setup.md)
- [Verify the release through the shared actions](release-verification.md)
- [Scope PR CI runs to the jobs a change needs](scope-pr-ci-jobs.md)

## Screen and parser

- [Land the parked alternate-screen resize fixes](alternate-screen-resize.md)
- [Time the hyperlink sweep before 0.3.0](hyperlink-sweep-time.md)
- [An OSC past 1024 bytes arrives cut short](long-osc-cut.md)
- [Drop the vte workaround once vte releases the fix](vte-split-utf8-workaround.md)
- [Match tmux on wide and combining characters](wide-character-halves.md)
