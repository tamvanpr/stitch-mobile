//! stitch-core: pure stitching engine for Stitch Mobile.
//!
//! M0 modules (growing toward M1):
//! - `natsort`  — natural sort of file stems (FR-04).
//! - `zipguard` — zip-slip + zip-bomb guards for ZIP/CBZ import (FR-03).
//! - `fixtures` — deterministic synthetic test fixtures.

pub mod fixtures;
pub mod natsort;
pub mod zipguard;
