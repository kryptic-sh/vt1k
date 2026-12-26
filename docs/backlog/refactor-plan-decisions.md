# Give the refactor its go-ahead and answer its questions

2026-12-23

The [refactor plan](../plan/refactor.md) allows no other code change until the
owner says so. Waiting on the owner:

- whether to land slice 0 now, apart from the refactor. It
  [fixes](alternate-screen-resize.md) a panic, a wrong size after `ESC c` and
  lost history rows; tmxr keeps reflow on, so it can hit the last two, not the
  panic;
- the go-ahead to start the refactor;
- whether to rename what came from vt100;
- whether the fixes go out first, as 0.3.0, which the plan's release order
  assumes, or with the renames;
- whether to add public `Size` and `Position` types.

The options for the last three are under
[Decisions for the owner](../plan/refactor.md#decisions-for-the-owner).
