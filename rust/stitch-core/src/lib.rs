//! stitch-core: pure stitching engine for Stitch Mobile.
//!
//! M1 modules:
//! - `natsort`  — natural sort of file stems (FR-04).
//! - `zipguard` — zip-slip + zip-bomb guards for ZIP/CBZ import (FR-03).
//! - `analyze`  — safe-cut detection (FR-08, PRD §7).
//! - `plan`     — stitch plan (width/gap/background/output naming).
//! - `probe`    — fast header probe (dimensions without full decode).
//! - `render`   — stitch + slice render (FR-07, FR-10).
//! - `fixtures` — deterministic synthetic test fixtures.

pub mod analyze;
pub mod fixtures;
pub mod natsort;
pub mod plan;
pub mod probe;
pub mod render;
pub mod zipextract;
pub mod zipguard;
