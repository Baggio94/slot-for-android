# Working on slot. for Android

Read [ARCHITECTURE.md](ARCHITECTURE.md) first: it says where things are.

## What you need

- Rust, at the version pinned in `rust-toolchain.toml`.
- [Task](https://taskfile.dev) to run the tasks below. You can also copy their commands from `taskfile.yml`.
- To build the app itself:
  - the Android NDK and `cargo-ndk`;
  - JDK 17 and Gradle 8.7;
  - Android SDK 35 (the app needs Android 11, SDK 30, or newer).

## Tests

Most of the app runs and is tested on a Linux desktop, with no handheld:

```sh
task test                      # every Rust test
task test:one FILTER=ra_sync   # the runtime tests whose name matches
task test:tools                # the Python tools' tests
task fmt:check                 # formatting
```

The runtime and game session tests (`--features runtime-tests`) open a real GL ES context through EGL. Without a GPU, set `LIBGL_ALWAYS_SOFTWARE=1`. They take a few minutes.

A test that names a bug says what the player saw. When you fix a bug, add the test that would have caught it.

## Building the app

```sh
task apk
```

This builds the cores that are missing and the native library, then a debug APK. Release APKs are signed only in CI.

Install over the existing app with `adb install -r`. Uninstalling first deletes the player's settings and saves.

## CI

| Workflow | When | What |
|---|---|---|
| `checks.yml` | Pull requests, or by hand | The Rust tests on Linux, the Android ARM64 build of the native library, and the Kotlin build and tests. It builds no APK. |
| `production.yml` | A push to `main`, `beta/**` or `release/**` | The cores, the signed ARM64 APK, and the tests. On `main` only, it can publish a release (below). |
| `home-art.yml` | By hand | Builds the home console label art set and uploads it. |

To run Checks on a branch:

```sh
gh workflow run checks.yml --ref <branch>
```

A new run on the same branch cancels the one in progress.

## Versions, betas and releases

The version is set in `android/app/build.gradle.kts`: `versionName` (for example `3.4.0-beta1`) and `versionCode`, which goes up by one for each build that leaves the repository.

- **Beta.** Pushing a `beta/<version>` branch builds a signed APK in `production.yml`, which testers install from the run's artifacts.
- **Release.** A release is published only by a merge into `main` whose commit title is `release: slot. for Android vX.Y.Z`, where `X.Y.Z` is the `versionName`. That creates the tag `vX.Y.Z` and the asset `slot-for-android-X.Y.Z-arm64.apk`.
  - The app's updater looks only at these `v` releases.
  - `CHANGELOG.md` and `RELEASE-NOTES.md` are written before the merge, and the maintainer approves them.

## Cores

Each core is built from its upstream source by `scripts/build-*-android.sh`, with the changes in `cores/<core>/` and `scripts/patch-*.py`. CI keeps the built cores in a cache. A core's patch has its own reason in its file. Read it before you change a patch.

Nothing in the repository may contain a game, a BIOS, or a PICO-8 file: the player supplies those.

## Tools

`tools/` holds what the app does not ship:

- `slot-relay`: the Internet Multiplayer relay.
- `home-art`: the label art set.
- `emulation-lab` and `retroarch-parity`: capture tools.
- `n64-textures`: the tests of `scripts/pack-n64-textures.py`, which prepares an
  N64 HD texture pack for slot.'s downloads.
- `slot-bench.sh`: frame times on a handheld.
- Each other tool is described in its own folder.
