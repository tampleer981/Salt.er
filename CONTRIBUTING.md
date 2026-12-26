# Contributing to Salt.er

Thanks for taking the time. Salt.er is deliberately small, so the best
contributions are focused bug fixes and well-scoped improvements. Please follow
the [Code of Conduct](CODE_OF_CONDUCT.md).

## Prerequisites

- [Rust](https://rustup.rs). `rust-toolchain.toml` selects the version.
- On Windows, the Visual Studio C++ build tools. The app runs on Windows 10
  2004 or later; `salter-core`, `salter-ui` and their tests build anywhere.

## Build and test

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

On Windows, run the app. The `mock` feature shows generated wallpapers without
a connection:

```powershell
cargo run -p salter-app
cargo run -p salter-app --features mock
```

To build the release files locally (installer, update feed, portable ZIP and
`SHA256SUMS.txt` in `artifacts/releases/<arch>`), which also needs the .NET SDK
for the Velopack command line:

```powershell
cargo xtask pack --version 0.1.0-local --arch x64
```

CI does all of this for every push, and then uses the packaged app on real
Windows machines. See [docs/development.md](docs/development.md).

## Proposing changes

- Bug fixes: open a pull request, linking the issue if there is one.
- Anything larger, or anything touching the non-goals in the README: open an
  issue first and wait for agreement before writing code.
- Architectural decisions are recorded as ADRs in `docs/adr`. A change that
  alters the architecture should add or supersede one.

## Branches and commits

- Branch from `main` and keep pull requests to one logical change.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/):
  `feat:`, `fix:`, `docs:`, `build:`, `ci:`, `test:`, `refactor:`, `chore:`.
  Use the imperative mood and explain why, not only what.
- Rebase on `main` rather than merging it into your branch.

## Code style

`rustfmt` and Clippy decide the style, and warnings are errors in CI. Public
items need a documentation comment. User-facing text is English and lives in
`crates/salter-core/src/strings.rs`.

## Pull request checklist

- [ ] Tests cover the change and `cargo test --workspace` passes.
- [ ] `cargo clippy` and `cargo fmt --all --check` pass.
- [ ] `CHANGELOG.md` has an entry under `Unreleased` for user-visible changes.
- [ ] Documentation is updated where behavior changed.
- [ ] UI changes include a screenshot.
