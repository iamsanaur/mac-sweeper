# Contributing to AURORA

Thanks for helping! Bug reports, new cleanup rules and fixes are all welcome.

## Quick start

```sh
scripts/build-core.sh                      # Rust engine + Swift bindings
(cd core && cargo test --workspace)        # engine tests
(cd Packages/AuroraKit && swift test)      # Swift ↔ Rust tests
(cd App && xcodegen) && open App/Aurora.xcodeproj
```

You need Xcode 16+, Rust (rustup) and XcodeGen. See [docs/BUILDING.md](docs/BUILDING.md).

## Good first contributions

- **A new cleanup rule** for a tool AURORA doesn't know yet, such as a package manager, IDE or SDK cache. Rules live in `core/crates/aurora-core/src/rules.rs` (global caches) and `devclean.rs` (project build folders). Each rule needs a plain-English explanation and a test.
- **Better explanations** in `explain.rs`.
- **UI polish** in `App/Aurora/Features/`.

## Ground rules

AURORA moves people's files, so safety comes before features:

1. **Never weaken the safety policy** (`safety.rs`) without a test and a clear reason. New protected locations are always welcome.
2. **Nothing permanent.** All removals go through the `Trasher` (macOS's Move to Trash).
3. **Never preselect anything a user might want.** Only regenerable caches and logs may be Green.
4. **Never test cleanup against real user files.** Tests build their own trees in a temp directory with a fake `Layout`.
5. **No network calls, no telemetry.**

## Pull requests

- Keep each PR focused, with a short explanation of *why*.
- `cargo test`, `swift test` and the app build must pass (CI runs all three on macOS).
- If you add a rule, show an example of what it finds, e.g. the output of `cargo run -p aurora-cli -- scan`.

By contributing you agree that your contribution is licensed under the [MIT License](LICENSE).
