# Scope PR CI runs to the jobs a change needs

2026-11-28

Asked by the owner. A pull request runs every check job of `ci.yml`, whatever
files it touches. Run only the jobs whose inputs changed, judged from the PR's
changed files. Not started. `fuzz.yml` does not run on pull requests.

- **How, without a new dependency:** a first job lists the PR's changed files
  against its base (`git diff --name-only`) and maps them to jobs, and `linux`,
  `windows`, `macos`, `fuzz-replay` and `package` read its outputs in their
  `if:`. A change under `.github/` or to `Cargo.toml` selects everything. No
  lockfile is tracked, no toolchain is pinned, and there is one crate (the fuzz
  crate depends on it by path), so no dependency graph is needed. A path-filter
  action such as `dorny/paths-filter` would be a new dependency, which is the
  owner's call.
- **The verdict:** `ci-verdict` already takes `allow-skipped`; add the jobs a
  scope can skip to that list. The scope job goes in its `needs` and not in the
  list, or a failed scope job would skip everything and pass.
- **Keep:** pushes to `main`, tags and manual runs still run everything, and a
  skipped job says why in the run summary rather than passing silently.
