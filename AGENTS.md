# Notes for anyone changing this repository

These rules apply to people and to coding tools alike. Start with `docs/ARCHITECTURE.md` (where things are) and `docs/DEVELOPING.md` (how to build, test and release).

## Never change

Changing any of these would make a different app, or lose players' data:

- The app id `fyi.slot.konkr`, the Kotlin package `fyi.slot.konkr`, and the JNI names `Java_fyi_slot_konkr_*`.
- The names of the files on the handheld, for example `slot-konkr-settings.json`, `konkr-favorites.json` and `konkr-recents.json`.
- The signing key, and the `KONKR` model code on the sticker (`slot-ui/src/sticker.rs`).

## Commits and branches

- One commit per topic, with a title that says what changed for the player or the code.
- Commit messages, code, comments and docs are in English.
- Work on a branch and push the branch. Never push or merge to `main` yourself.
- Don't add tool attribution anywhere: commits, branch names, files, changelogs or release notes. That means no `Co-Authored-By` trailer, no session links and no "generated with" lines.
- Run `task test` and `task fmt:check` before pushing. The Android build must have no warnings.

## Releases

- Never publish a release or merge into `main` without the maintainer's explicit approval.
- The maintainer approves the release notes first.
- A beta branch (`beta/<version>`) is pushed only when the maintainer asks for it.

## What never goes in the repository

- Secrets and keys. They live in the repository's GitHub secrets.
- Games, BIOS files, and PICO-8 or Lexaloffle files.

## How the code is laid out

- The Rust engine is `Engine` (`crates/slot-android/src/runtime.rs`). Its methods are split by subject into `runtime/*.rs`, as `impl Engine` blocks.
- The game session `GameSession` (`game.rs`) is split the same way into `game/`.
- Keep that split: add a method to the file for its subject, or start a new file for a new subject.
- `MainActivity.kt` keeps the lifecycle. Each subject has a `Main<Subject>.kt` file of extension functions.
- A new JNI function needs both sides: a Kotlin `external fun` and a Rust `Java_fyi_slot_konkr_…` export. The bridge test fails when one side is missing.
- Colours that change with the theme go in the theme files (`crates/slot-ui/themes/`, see `docs/THEMES.md`), not in the code. Every theme must cover every shelf and console.
- Tests sit next to the code they test. Name a test after what the player sees.
