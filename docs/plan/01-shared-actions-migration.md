# 01: move CI and the release onto kryptic-sh/actions

Part of the org's migration (wave 3, in kryptic-sh/actions'
`docs/plan/06-migration.md`).

- `.github/workflows/ci.yml` uses the shared `rust-setup`, `cargo-deny`,
  `cargo-audit`, `machete`, `github-release`, `crates-publish` and `ci-verdict`
  actions at one commit, with its version in a comment; Dependabot's
  `github-actions` ecosystem bumps it.
- Release: `preflight` (tag against the manifest, a `github-release` dry run),
  `github-release`, `publish-crates` in the `release` environment, all gated on
  every check and on a `v*` ref. `rehearse-release` dry-runs both on main.
- Done when a tag has gone out through it and the crate is on crates.io; what is
  left until then is in `docs/backlog.md`.
