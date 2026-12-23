# Tighten a loaded reflow's bound, or decline

2026-11-29

A pending reflow in a loaded screen is bounded by the history's capacity alone
([design.md](../design.md#a-loaded-reflow-is-bounded-by-the-capacity-alone)).

- **Tighten:** keep the reflow's grid sizes in `Reflow` and check against them,
  at the cost of a changed serialized form.
- **Decline:** tmxr, which loads serialized screens, refuses any with a pending
  reflow (`Body::load`, "a rewrap not taken"), so it is not exposed. The
  serialized form is already private to each vt1k version (`Screen`'s docs).
