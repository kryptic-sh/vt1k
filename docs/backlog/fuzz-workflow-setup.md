# Move `fuzz.yml` onto the shared `rust-setup`

2026-12-14

`.github/workflows/fuzz.yml` sets itself up with
`actions-rust-lang/setup-rust-toolchain` (nightly), `Swatinem/rust-cache` and
`taiki-e/install-action`. The move to kryptic-sh/actions covered `ci.yml`, and
this was deferred. kryptic-sh/actions' `rust-setup`, with `toolchain: nightly`
and `working-directory: fuzz`, would replace the first two.
