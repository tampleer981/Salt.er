# Development

## Prerequisites

- [Rust](https://rustup.rs); `rust-toolchain.toml` selects the version.
- On Windows, the C++ build tools of Visual Studio (linker and Windows SDK).
- The .NET SDK, only to build the installer: the Velopack command line needs it.

`salter-core`, `salter-ui` and their tests build and run on any system.

## Build and test

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

On Windows, start the app from the sources. It has no main window; the flyout
opens above the tray and the icon may be in the overflow.

```powershell
cargo run -p salter-app
```

With the `mock` feature the app shows generated wallpapers and needs no
connection:

```powershell
cargo run -p salter-app --features mock
```

The app also cross-compiles from Linux with MinGW and runs in Wine, without the
acrylic, which is handy for a quick look at a layout:

```shell
cargo build -p salter-app --features mock --target x86_64-pc-windows-gnu
```

The release files (installer, update feed, portable ZIP and checksums) go to
`artifacts/releases/<arch>`:

```powershell
cargo xtask pack --version 0.1.0-local --arch x64
```

## Debugging

- Logs are in `%LOCALAPPDATA%\Salt.er\logs`, or in `data\logs` of a portable
  copy. Start there for any failure.
- To keep a development build away from your own settings, put an empty
  `portable.txt` next to the executable; it then uses the `data` folder there.
- Delete `settings.json` to reset the settings.
- The API key is the Credential Manager entry `Salt.er/wallhaven-api-key`.
- Update checks are off for builds that Setup did not install.
- A second launch only opens the flyout of the running copy. Exit it from the
  tray menu before starting a new build.
- `SALTER_FORCE_ACRYLIC=1` shows the acrylic even on machines without a
  graphics card or with transparency turned off.

## Tests

| Where | What |
| --- | --- |
| `salter-core` | Queries, the client's limits and retries, settings files, downloads, and the state of every screen |
| `salter-ui/src/tests.rs` | Drives the whole flyout with clicks, keys, touch and screen reader actions, against fake services |
| `cargo xtask screenshots` | Uses the real app on a real Windows desktop |
| `cargo xtask upgrade` | Installs a release, updates it to this build and uninstalls it |

`cargo xtask screenshots` is the crash test of the UI. It turns the Windows
animation effects on, starts a portable copy per theme, finds every control
through UI Automation, uses it with real mouse and keyboard input, and checks
that it did its job. It fails if the app ends, logs an error, or writes anything
outside its own folder. CI runs it on x64 and ARM64 for every push.

**It takes over the desktop it runs on** and changes the wallpaper, resolution
and animation settings, so do not run it on a machine you are working on.

## Documentation screenshots

The images in `docs/assets/screenshots` are real captures from that same run,
not mockups. The `Screenshots` workflow commits them to the branch when the UI
changes; review them before merging.

## Conventions

- `rustfmt` and Clippy decide the style; warnings are errors in CI.
- Logic goes into `salter-core` or `salter-ui`, with tests; `salter-app` stays
  thin and holds all `unsafe` code.
- User-visible text is English and lives in `salter-core/src/strings.rs`.
- Every control has a name; screen readers and the UI test depend on it.
- The look follows [design.md](design.md).
- Commits follow [Conventional Commits](https://www.conventionalcommits.org/).
- Record architectural decisions as ADRs in [adr](adr/README.md).

See [CONTRIBUTING.md](../CONTRIBUTING.md) for the pull request process.
