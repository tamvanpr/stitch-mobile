//! Stitch plan: input ordering, width normalization, gap, background
//! (FR-05, FR-06), and output naming (FR-10).

use serde::{Deserialize, Serialize};

use crate::natsort;

/// Output mode (FR-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputMode {
    /// Only the full strip.
    Strip,
    /// Only the slices produced by the split.
    #[default]
    Slices,
    /// Both the strip and the slices.
    Both,
}

/// Output file format (FR-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Jpeg,
    WebP,
    Png,
}

impl OutputFormat {
    /// File extension without the leading dot.
    pub fn ext(self) -> &'static str {
        match self {
            OutputFormat::Jpeg => "jpg",
            OutputFormat::WebP => "webp",
            OutputFormat::Png => "png",
        }
    }

    /// Maximum dimension per side in pixels (PRD §8).
    pub fn max_dim(self) -> u32 {
        match self {
            OutputFormat::Jpeg => 65_535,
            OutputFormat::WebP => 16_383,
            OutputFormat::Png => 65_535,
        }
    }
}

/// A single image input.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Input {
    /// Absolute or cache-relative path to the image file.
    pub path: String,
    /// Natural-sort rank assigned at import time (FR-04).
    #[serde(default)]
    pub order: usize,
}

/// Stitch plan (FR-05/06 + output naming).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    /// Inputs in display order.
    pub inputs: Vec<Input>,
    /// Target output width in px (FR-05).
    pub width: u32,
    /// Vertical gap between images in px, 0–200 (FR-06).
    #[serde(default = "default_gap")]
    pub gap: u32,
    /// Background color as `#RRGGBB`, applied to the gap (FR-06).
    #[serde(default = "default_bg")]
    pub background: String,
    /// Output mode (FR-10).
    #[serde(default)]
    pub output_mode: OutputMode,
    /// Output format (FR-10).
    #[serde(default)]
    pub format: OutputFormat,
    /// 1–100 for JPEG/WebP; ignored for PNG (FR-10).
    #[serde(default = "default_quality")]
    pub quality: u8,
    /// Maximum height of one slice in px (default preset: 10.000).
    #[serde(default = "default_max_slice_h")]
    pub max_slice_h: u32,
    /// Manual cut positions in full-resolution strip coordinates (FR-09).
    /// When empty, slices are placed evenly at `max_slice_h`.
    #[serde(default)]
    pub cuts: Vec<u32>,
    /// File name prefix for outputs (`prefix_001.ext`).
    #[serde(default)]
    pub prefix: String,
}

fn default_gap() -> u32 {
    0
}
fn default_bg() -> String {
    "#000000".to_string()
}
fn default_quality() -> u8 {
    90
}
fn default_max_slice_h() -> u32 {
    10_000
}

impl Plan {
    /// New plan from a directory of image files, natural-sorted (FR-04).
    pub fn new_from_files(paths: &[String], width: u32) -> Self {
        let mut names: Vec<String> = paths.iter().map(|p| p.clone()).collect();
        natsort::natural_sort(&mut names);
        Self {
            inputs: names
                .into_iter()
                .enumerate()
                .map(|(i, p)| Input { path: p, order: i })
                .collect(),
            width,
            gap: default_gap(),
            background: default_bg(),
            output_mode: OutputMode::Both,
            format: OutputFormat::Jpeg,
            quality: default_quality(),
            max_slice_h: default_max_slice_h(),
            cuts: Vec::new(),
            prefix: "strip".to_string(),
        }
    }

    /// Output file names in order (FR-10, zero-padded).
    pub fn output_names(&self, n_slices: usize) -> Vec<String> {
        let ext = self.format.ext();
        let pad = 3usize.max(format!("{n_slices}").len());
        let mut out = Vec::new();
        if matches!(self.output_mode, OutputMode::Strip | OutputMode::Both) {
            out.push(format!("{}_000.{ext}", self.prefix));
        }
        if matches!(self.output_mode, OutputMode::Slices | OutputMode::Both) {
            for i in 1..=n_slices {
                out.push(format!("{}_{i:0pad$}.{ext}", self.prefix));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_natural_sorts_inputs() {
        let p = Plan::new_from_files(
            &[
                "c/img10.jpg".to_string(),
                "c/img2.jpg".to_string(),
                "c/img1.jpg".to_string(),
            ],
            800,
        );
        assert_eq!(
            p.inputs.iter().map(|i| i.path.clone()).collect::<Vec<_>>(),
            vec!["c/img1.jpg", "c/img2.jpg", "c/img10.jpg"]
        );
        assert_eq!(p.inputs[0].order, 0);
    }

    #[test]
    fn output_names_zero_padded() {
        let mut p = Plan::new_from_files(&[], 800);
        p.prefix = "ep1".into();
        p.format = OutputFormat::WebP;
        p.output_mode = OutputMode::Slices;
        let names = p.output_names(42);
        assert_eq!(names[0], "ep1_001.webp");
        assert_eq!(names[41], "ep1_042.webp");
        assert_eq!(names.len(), 42);
    }

    #[test]
    fn format_caps() {
        assert_eq!(OutputFormat::Jpeg.max_dim(), 65_535);
        assert_eq!(OutputFormat::WebP.max_dim(), 16_383);
        assert_eq!(OutputFormat::Png.max_dim(), 65_535);
    }

    #[test]
    fn plan_roundtrip_serialization() {
        let mut p = Plan::new_from_files(&["a/1.jpg".to_string(), "a/2.jpg".to_string()], 940);
        p.gap = 12;
        p.background = "#FFFFFF".into();
        p.quality = 85;
        p.output_mode = OutputMode::Slices;
        p.format = OutputFormat::Png;
        let s = serde_json::to_string(&p).unwrap();
        let p2: Plan = serde_json::from_str(&s).unwrap();
        assert_eq!(p2.gap, 12);
        assert_eq!(p2.background, "#FFFFFF");
        assert_eq!(p2.quality, 85);
        assert_eq!(p2.format, OutputFormat::Png);
        assert_eq!(p2.inputs.len(), 2);
    }
}
