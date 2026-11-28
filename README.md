# Stitch Mobile

Offline Android app for stitching comic pages into a long vertical webtoon
strip, then splitting it at safe boundaries (never through panels, text or
faces).

- **Input**: bulk images, SAF folder (recursive), ZIP/CBZ with zip-slip/zip-bomb guards
- **Editor**: natural sort, reorder, remove, reverse
- **Split**: automatic safe-cut analysis + interactive cut preview (drag, lock, add, remove)
- **Output**: strip / slices / both, JPEG/WebP/PNG, quality control, to SAF folder or ZIP
- **Engine**: Rust (`stitch-core` + `stitch-jni`) via JNI/NDK; control-plane JSON only
- **UI**: Kotlin + Jetpack Compose, Material 3, dark default, ID/EN, persisted settings
- **Offline**: no `INTERNET` permission; minSdk 26, targetSdk 36

## Architecture

| Crate / module | Purpose |
|---|---|
| `rust/stitch-core` | Pure engine: natsort, ZIP guards, probe, plan, safe-cut analyze, render, zip extraction. Host-testable. |
| `rust/stitch-jni` | JNI boundary: probe + async job registry (start/poll/cancel) with `catch_unwind`. |
| `app/src/main/java/com/stitch/app/data` | SAF staging, settings/session state, crash logger. Export jobs run as coroutines with progress + cancel (no foreground service). |
| `app/src/main/java/com/stitch/app/ui` | Compose screens: Home → Editor → Export → Preview, Settings. |

## JNI contract

```
nativeProbe(inputsJson: String): String
nativeStartJob(kind: "stitch"|"analyze"|"unzip", paramsJson: String): Long
nativePollJob(id: Long): String  // {state, progress, result?, error?}
nativeCancelJob(id: Long): Boolean
```

Pixels never cross JNI; all arguments/results are control-plane JSON.

## CI

All builds and tests run on GitHub Actions — no local Android SDK or Rust
toolchain is required.

| Job | What it does |
|---|---|
| `rust-test` | `cargo fmt --check`, `cargo test -p stitch-core --release`, `cargo build --release` (39 core tests). |
| `build-apk` | SDK/NDK 28.2.13676358 → cargo-ndk arm64 + arm32 → `./gradlew :app:testDebugUnitTest :app:assembleDebug`. |
| `release.yml` | Manual only (`workflow_dispatch` with required `version` input) → signed release APK uploaded to GitHub Release. |

Debug APK artifact: `stitch-mobile-debug` on each green CI run.

**Release policy (permanent):** agents are forbidden to create tags, push
tags, or publish GitHub releases. Only the repository owner may start a
release, manually from Actions with a `version` input. Daily builds produce
the `stitch-mobile-debug` artifact via `ci.yml`; that build/test flow is not
changed by release work.

## App icon and splash

The final scissors logo is committed at `assets/logo-src.png`. Every CI and
release build runs `scripts/make-icons.sh` (ImageMagick, installed by the
workflow) to regenerate adaptive foreground/monochrome layers, legacy launcher
icons and the matching splash. The adaptive background and splash background
color are the app teal `#0F766E`; the transparent logo is kept as-is. This is a
personal app; there are no Play Store artifacts.

To change the logo, overwrite `assets/logo-src.*` with the new artwork (the
script detects PNG/JPEG/WebP by magic bytes) and push. No generated icon files
need to be committed.

## Release prerequisites

`release.yml` requires four repository **Actions secrets**:

- `KEYSTORE_BASE64` — base64 of the release `.jks`
- `KEYSTORE_PASSWORD`
- `KEY_ALIAS`
- `KEY_PASSWORD`

Without them the job fails early with an explicit message.

## Defaults (per PRD)

- Slice max height: **10,000 px** (presets 1280 / 4000 / 8000 / 10000 + custom); no width preset and no width normalization — strip width follows the widest input, narrower pages are centered over the background
- Safe-cut sensitivity: **Low** (stddev ≤ 3, edge ≤ 2)
- Formats: JPEG / WebP / PNG; HEIC and BMP are out of v1 scope
