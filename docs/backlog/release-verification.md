# Verify the release through the shared actions

2026-12-14

`.github/workflows/ci.yml` publishes through kryptic-sh/actions'
`github-release` and `crates-publish`, and only their dry runs have run: v0.2.2
predates them. The `rehearse-release` job last ran, green, on `bb871a2`. The
push CI runs on `main` for the three commits after it, up to `952bc55`, were
cancelled (their Fuzz runs passed, but for `04fcb94`'s), so `main`'s HEAD has no
green CI run there: the same commit passed a dispatched run on its branch, which
skips the rehearsal (checked 2026-12-23).

1. Set `CARGO_REGISTRY_TOKEN` in the `release` environment, as the owner decided
   for the publish secrets. The owner holds the value:
   `gh secret set CARGO_REGISTRY_TOKEN --env release -R kryptic-sh/vt1k`. The
   environment and its `v*` tag policy exist, but it holds no secret (checked
   2026-12-23), so `publish-crates`, the only job that reads it, gets the org
   secret. Other repositories use that one, so removing it is tracked in
   kryptic-sh/actions' backlog.
2. On the next tag, check the `github-release`, `publish-crates` and
   `tag-release-status` jobs, and that the version is on crates.io.
