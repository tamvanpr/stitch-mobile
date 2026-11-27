# Stitch Mobile

Offline Android app for stitching comic pages into a single long vertical
webtoon-style strip, and smart-splitting it back into safe upload-ready
slices (no cuts through panels, text, or faces).

- **Input**: ZIP/CBZ, folder (SAF), or bulk multi-image picker
- **Output**: full strip and/or slices, JPEG/WebP/PNG, to folder or ZIP
- **Engine**: Rust (stitching, safe-cut detection, encoding) via JNI
- **UI**: Kotlin + Jetpack Compose, Material 3, dark default, ID/EN

## Architecture

| Crate / Module | Purpose |
|---|---|
| `rust/stitch-core` | Pure engine: natural sort, zip guards, safe-cut, render. Host-testable. |
| `rust/stitch-jni` | Thin JNI boundary (`libstitch_jni.so`), control-plane JSON. |
| `app/` | Single-activity Compose app (import → editor → split preview → export). |

## CI

All builds & tests run on GitHub Actions (`ci.yml`); no local Android SDK is
required.

| Job | What it does |
|---|---|
| `rust-test` | `cargo test -p stitch-core` (synthetic fixtures). |
| `build-apk` | NDK + cargo-ndk → `jniLibs`, then Gradle `testDebugUnitTest` + `assembleDebug`. |

Artifacts: `stitch-mobile-debug.apk` (direct download on the run page).

## Milestones

See `docs/PRD.md` §12. M0 = this commit (skeleton + CI green + JNI hello-world).
