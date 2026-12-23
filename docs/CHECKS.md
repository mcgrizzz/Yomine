# Checks

```bash
node scripts/check.mjs           # everything; about 10 seconds once built
node scripts/check.mjs ui repo   # only some parts: engine, app, ui, repo
```

It needs what a build needs, plus Python 3, Clippy and nightly rustfmt (`rustup toolchain install
nightly -c rustfmt`). The first run downloads the UniDic dictionary into the app's data folder, or
into `YOMINE_DATA_DIR` if that is set. CI runs the same command, one part per job, and also runs
actionlint. Nothing here starts the app, builds an installer or talks to a real Anki.

To try a change in the real app, on throwaway data: [Testing the app](TESTING_THE_APP.md).
To see if a change to the text engine helps: [Scorecard](SCORECARD.md).

## What fails, and what to do

| Check | Catches | Fix |
| --- | --- | --- |
| UI and Rust agree (`tests/contract.test.ts`) | A command, argument, event, field or plugin permission that only one side has | Change the other side. If a UI type and its Rust struct have different names, add the pair to `RUST_NAME` |
| Saved files (`tests/fixtures/saved`) | Settings, ignore lists, batches or databases from a release that no longer load | Give the new field a serde default, or add the column in a `version <` step of `db::open` |
| Rust files in use | A `.rs` file no `mod` line names, whose tests never run | Add the `mod` line, or delete the file |
| ESLint | A promise nobody awaits, so its failure is lost | `await` it, or write `void` if it handles its own errors |
| Clippy | Likely bugs only: the `correctness` and `suspicious` groups, `dbg!` and `todo!` | Fix the code |
| Planted mistakes (`tests/planted.rs`, `src-tauri/ui/tests/planted`) | A setting that stopped catching mistakes | Restore the setting. Don't delete the mistake |

Switch a rule off for one line only, with the reason beside it. An exception that is no longer
needed fails.

## Upkeep

When a release changes what is saved, add a folder for it to `tests/fixtures/saved`, written by that
release with made-up data. Keep the older ones.

## Decisions

- **CI runs on every pull request**, whatever its base branch. It only ran for `main`, so stacked
  pull requests had no checks.
- **`Cargo.lock` is committed**, so a fresh clone builds the versions that were tested. CI doesn't
  pass `--locked`, because a release's version bump doesn't touch the lockfile.
- **No style lints.** Clippy's defaults had about 44 style findings and one likely bug.
- **No types generated from Rust.** Comparing names catches the same mistakes without a build step or
  a dependency. It doesn't compare field types, or the variants of enums.
- **No coverage target.** A test is added where a mistake would be costly and easy to miss.
