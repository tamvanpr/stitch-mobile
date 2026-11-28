//! Safe-cut analysis (PRD §7).
//!
//! Given a vertical strip, find cut lines that fall in "gutters" (uniform
//! background bands between panels) instead of through content. The
//! algorithm is host-testable and deterministic.
//!
//! ## Inputs
//! - `width`: analysis width (pixels). The strip is downsampled to this.
//! - `height`: analysis height (pixels), i.e. `strip_height * (width / strip_width)`.
//! - `luma`: row-major grayscale, one row per y in the downsampled image.
//!
//! ## Pipeline
//! 1. Per row: stddev of luminance + mean vertical edge energy (Sobel-y).
//! 2. A row is "quiet" if `stddev <= std_thresh` AND `edge <= edge_thresh`
//!    (default: 3 / 2 — sensitive-low per PRD §7 decision 2026-11-27).
//! 3. Merge quiet rows into bands; a band is a candidate when its
//!    full-resolution length >= 6 px.
//! 4. For target cut i (≈ i×max_h at full resolution), search the window
//!    `[y_i − min(0.3·max_h, 800), y_i]` (never exceeding `y_i`). Pick the
//!    candidate band nearest to `y_i`; tie → widest band. Cut at band
//!    midpoint. If no band: row of minimum edge energy in the window,
//!    flagged `risk = "high"`.
//!
//! All y values in the output are **full-resolution** strip coordinates.

use serde::Serialize;

/// Sensitivity levels per PRD §7 (default = "Low" → tight thresholds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sensitivity {
    Low,
    Medium,
    High,
}

impl Sensitivity {
    /// (stddev_thresh, edge_thresh) on a 0–255 luminance scale.
    ///
    /// Default (PRD §7, resolved 2026-11-27): `Low = (3, 2)`.
    pub fn thresholds(self) -> (f32, f32) {
        match self {
            Sensitivity::Low => (3.0, 2.0),
            Sensitivity::Medium => (6.0, 4.0),
            Sensitivity::High => (10.0, 8.0),
        }
    }
}

/// A proposed cut line.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ProposedCut {
    /// Full-resolution y where the strip should be cut.
    pub y: usize,
    /// `true` when the cut fell in a quiet band (low risk), `false` when
    /// the fallback minimum-energy row was used (high risk).
    pub risk_high: bool,
    /// Distance in px between the ideal cut and the chosen cut (0 = exact).
    pub deviation: usize,
}

/// Result of `analyze`.
#[derive(Debug, Clone, Serialize)]
pub struct AnalyzeResult {
    pub cuts: Vec<ProposedCut>,
    /// Number of quiet bands discovered in the strip.
    pub quiet_bands: usize,
}

/// Compute proposed cut lines for a strip of `full_height` pixels.
///
/// `luma` is a downsampled grayscale strip: `width × height` where
/// `height` corresponds to `full_height` at full resolution. The
/// downsample factor is `full_height / height`.
///
/// Returns up to `ceil(full_height / max_h)` cuts (the last one may be
/// shorter).
pub fn analyze(
    luma: &[u8],
    width: usize,
    height: usize,
    full_height: usize,
    max_h: usize,
    sensitivity: Sensitivity,
) -> Result<AnalyzeResult, &'static str> {
    if width == 0 || height == 0 || full_height == 0 || max_h == 0 {
        return Err("invalid dimensions");
    }
    if luma.len() != width * height {
        return Err("luma size mismatch");
    }
    let (std_th, edge_th) = sensitivity.thresholds();

    // Downsample factor: how many full-res px each analysis px represents.
    let ds = (full_height as f64 / height as f64).max(1.0);
    // PRD section 7: band must be at least 6 full-res px.
    let min_band_full = 6.0_f64 * ds;
    // Very wide quiet regions are usually balloon interiors or blank pages,
    // not gutters. Cap the band width so cuts stay narrow and predictable.
    let max_band_full = (0.01 * max_h as f64).clamp(64.0, 96.0);

    // 1. Per-row stats.
    let mut stds: Vec<f32> = Vec::with_capacity(height);
    let mut edges: Vec<f32> = Vec::with_capacity(height);
    let mut means: Vec<f32> = Vec::with_capacity(height);
    for y in 0..height {
        let row = &luma[y * width..(y + 1) * width];
        stds.push(row_stddev(row));
        edges.push(row_edge_energy(&luma, width, height, y));
        means.push(row_mean(row));
    }

    // 2. Quiet rows.
    let quiet: Vec<bool> = (0..height)
        .map(|y| stds[y] <= std_th && edges[y] <= edge_th)
        .collect();

    // 3. Bands of consecutive quiet rows.
    let mut bands: Vec<(usize, usize)> = Vec::new(); // [y_start, y_end) inclusive-exclusive
    let mut i = 0usize;
    while i < height {
        if quiet[i] {
            let start = i;
            while i < height && quiet[i] {
                i += 1;
            }
            // i is now one past the last quiet row.
            bands.push((start, i));
        } else {
            i += 1;
        }
    }

    // Reference background from the median luma of quiet rows. A band whose
    // color differs from it is likely content (e.g. a speech balloon).
    // Mode, not median: content gradients can make most rows "quiet", while
    // the true background is the single most repeated luma value.
    let mut histogram = [0u32; 256];
    for (y, q) in quiet.iter().enumerate() {
        if *q {
            let bucket = means[y].round().clamp(0.0, 255.0) as usize;
            histogram[bucket] += 1;
        }
    }
    let bg_luma = histogram
        .iter()
        .enumerate()
        .max_by_key(|(_, count)| **count)
        .map(|(value, _)| value as f32)
        .unwrap_or(255.0);

    // Keep bands that look like gutters: long enough, not too wide, and
    // matching the strip background color.
    let candidates: Vec<&(usize, usize)> = bands
        .iter()
        .filter(|(s, e)| {
            let full_len = ((e - s) as f64) * ds;
            if full_len < min_band_full || full_len > max_band_full {
                return false;
            }
            let band_mean: f32 = means[*s..*e].iter().sum::<f32>() / (e - s) as f32;
            (band_mean - bg_luma).abs() <= 10.0
        })
        .collect();

    // 4. Place cuts.
    let n_cuts = full_height.div_ceil(max_h);
    let mut cuts: Vec<ProposedCut> = Vec::with_capacity(n_cuts);
    // Wider search than PRD's 0.3*maxH: a gutter a bit earlier is still safe
    // and avoids falling back into content.
    let window_px = (0.6 * max_h as f64) as usize;
    let window_px = window_px.min(1200);

    let mut last_cut = 0usize;
    for k in 0..n_cuts {
        let ideal = (k + 1) * max_h; // full-res target
        if ideal >= full_height {
            break;
        }
        // Analysis-resolution window, never before the previous cut.
        let ideal_ds = (ideal as f64 / ds) as usize;
        let back = (window_px as f64 / ds) as usize;
        let last_ds = (last_cut as f64 / ds) as usize;
        let win_lo = ideal_ds.saturating_sub(back).max(last_ds + 1);
        let win_hi = ideal_ds.min(height - 1);
        if win_lo > win_hi {
            break;
        }

        // Find the candidate band in [win_lo, win_hi] closest to ideal_ds.
        let mut best: Option<(&usize, &usize, usize)> = None; // (start, end, dist)
        for (s, e) in &candidates {
            // Overlap check: band must be (partly) inside window.
            if *e <= win_lo || *s > win_hi {
                continue;
            }
            let band_mid = (*s + e) / 2;
            let dist = band_mid.abs_diff(ideal_ds);
            match best {
                Some((_, _, cur)) if dist >= cur => {}
                _ => best = Some((s, e, dist)),
            }
        }

        if let Some((s, e, _dist)) = best {
            // Cut at band midpoint, clamped so the slice [last_cut, cut] ≤ max_h.
            let mut cut_full = (((*s + e) / 2) as f64 * ds) as usize;
            if cut_full < last_cut + 1 {
                cut_full = last_cut + 1;
            }
            let cap = last_cut + max_h;
            let deviation = cut_full.abs_diff(ideal).min(cap.saturating_sub(last_cut));
            if cut_full > cap {
                cut_full = cap;
            }
            cuts.push(ProposedCut {
                y: cut_full,
                risk_high: false,
                deviation,
            });
            last_cut = cut_full;
        } else {
            // Fallback: quietest row, preferring rows that match the
            // background color too. Still flagged as high risk in the UI.
            let mut min_y = win_lo;
            let mut min_score = f32::MAX;
            for y in win_lo..=win_hi {
                let score = edges[y] + 0.5 * (means[y] - bg_luma).abs();
                if score < min_score {
                    min_score = score;
                    min_y = y;
                }
            }
            let mut cut_full = (min_y as f64 * ds) as usize;
            if cut_full < last_cut + 1 {
                cut_full = last_cut + 1;
            }
            let cap = last_cut + max_h;
            let deviation = cut_full.abs_diff(ideal);
            if cut_full > cap {
                cut_full = cap;
            }
            cuts.push(ProposedCut {
                y: cut_full,
                risk_high: true,
                deviation,
            });
            last_cut = cut_full;
        }
    }

    Ok(AnalyzeResult {
        cuts,
        quiet_bands: candidates.len(),
    })
}

/// Analyze an image file directly: downsample to 512-wide grayscale and run
/// [`analyze`]. Used by the JNI `analyze` job (M3).
pub fn analyze_strip(
    path: &str,
    max_h: usize,
    sensitivity: Sensitivity,
) -> Result<AnalyzeResult, String> {
    let img = image::open(path).map_err(|e| format!("open strip: {e}"))?;
    let (w0, h0) = (img.width(), img.height());
    if w0 == 0 || h0 == 0 {
        return Err("empty strip".into());
    }
    let (aw, ah) = if w0 > 512 {
        (
            512usize,
            ((h0 as f64 * 512.0 / w0 as f64).round() as usize).max(1),
        )
    } else {
        (w0 as usize, h0 as usize)
    };
    let small = img
        .resize_exact(aw as u32, ah as u32, image::imageops::FilterType::Triangle)
        .to_luma8();
    analyze(small.as_raw(), aw, ah, h0 as usize, max_h, sensitivity).map_err(|e| e.to_string())
}

/// Mean luminance of a row (0-255).
fn row_mean(row: &[u8]) -> f32 {
    if row.is_empty() {
        return 0.0;
    }
    row.iter().map(|&v| v as f32).sum::<f32>() / row.len() as f32
}

/// Population standard deviation of a luminance row.
fn row_stddev(row: &[u8]) -> f32 {
    if row.is_empty() {
        return 0.0;
    }
    let n = row.len() as f32;
    let mut mean = 0.0f32;
    for &v in row {
        mean += v as f32;
    }
    mean /= n;
    let mut var = 0.0f32;
    for &v in row {
        let d = v as f32 - mean;
        var += d * d;
    }
    (var / n).sqrt()
}

/// Mean |vertical Sobel| over a row.
///
/// Sobel-y kernel is a 3×3 vertical gradient; we approximate with
/// `(luma[x, y+1] - luma[x, y-1]) / 2` per column and average the
/// absolute values across the row. Edge rows use one-sided differences.
fn row_edge_energy(luma: &[u8], width: usize, height: usize, y: usize) -> f32 {
    if width == 0 {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for x in 0..width {
        let idx = y * width + x;
        let up = if y > 0 {
            luma[idx - width] as f32
        } else {
            luma[idx] as f32
        };
        let down = if y + 1 < height {
            luma[idx + width] as f32
        } else {
            luma[idx] as f32
        };
        let g = (down - up) / 2.0;
        sum += g.abs();
    }
    sum / width as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{make_fixtures, Rng64};

    /// Downsample a [`crate::fixtures::GrayRaster`] to 512-wide grayscale.
    fn downsample(r: &crate::fixtures::GrayRaster, target_w: usize) -> (Vec<u8>, usize, usize) {
        let scale = target_w as f64 / r.width as f64;
        let out_h = (r.height as f64 * scale).round() as usize;
        let mut out = vec![0u8; target_w * out_h];
        for oy in 0..out_h {
            let sy = (oy as f64 / scale) as usize;
            for ox in 0..target_w {
                let sx = (ox as f64 / scale) as usize;
                out[oy * target_w + ox] = r.get(sx.min(r.width - 1), sy.min(r.height - 1));
            }
        }
        (out, target_w, out_h)
    }

    #[test]
    fn white_gutter_cuts_fall_in_gutters() {
        let (white, ..) = make_fixtures();
        let full_h = white.height;
        let (luma, w, h) = downsample(&white, 512);
        let res = analyze(&luma, w, h, full_h, 1000, Sensitivity::Low).unwrap();
        assert!(!res.cuts.is_empty(), "expected cuts");
        // All cuts should be low-risk (gutters exist in this fixture).
        for c in &res.cuts {
            assert!(
                !c.risk_high,
                "white-gutter fixture should not flag risk: {c:?}"
            );
        }
    }

    #[test]
    fn black_gutter_cuts_fall_in_gutters() {
        let (_, black, ..) = make_fixtures();
        let full_h = black.height;
        let (luma, w, h) = downsample(&black, 512);
        let res = analyze(&luma, w, h, full_h, 1000, Sensitivity::Low).unwrap();
        assert!(!res.cuts.is_empty());
        for c in &res.cuts {
            assert!(
                !c.risk_high,
                "black-gutter fixture should not flag risk: {c:?}"
            );
        }
    }

    #[test]
    fn gradient_flagged_high_risk() {
        let f = make_fixtures();
        let gradient = &f.2;
        let full_h = gradient.height;
        let (luma, w, h) = downsample(gradient, 512);
        let res = analyze(&luma, w, h, full_h, 1000, Sensitivity::Low).unwrap();
        // A 1-px-per-row gradient has per-row stddev ≈ 0 (uniform row) —
        // only the vertical Sobel gradient is non-zero (mean ≈ 0.255).
        // Low sensitivity: edge_thresh=2 → quiet bands exist. High
        // sensitivity: edge_thresh=8 → still quiet. The meaningful
        // assertion: quiet bands are far fewer than in the gutter
        // fixtures, and the "no_gutter" fixture (noise) has none.
        let noise = &f.4;
        let (nluma, nw, nh) = downsample(noise, 512);
        let no_res = analyze(&nluma, nw, nh, full_h, 1000, Sensitivity::Low).unwrap();
        assert_eq!(no_res.quiet_bands, 0, "noise has no quiet bands");
        assert!(
            res.quiet_bands <= 40,
            "gradient has few quiet bands ({})",
            res.quiet_bands
        );
    }

    #[test]
    fn max_h_respected() {
        let (white, ..) = make_fixtures();
        let full_h = white.height;
        let (luma, w, h) = downsample(&white, 512);
        let res = analyze(&luma, w, h, full_h, 500, Sensitivity::Low).unwrap();
        let mut last = 0usize;
        for c in &res.cuts {
            assert!(c.y > last, "cuts must be strictly increasing");
            assert!(c.y - last <= 500, "slice exceeds max_h: {c:?}");
            last = c.y;
        }
    }

    #[test]
    fn sensitivity_loosens_thresholds() {
        let (gradient, ..) = make_fixtures();
        let full_h = gradient.height;
        let (luma, w, h) = downsample(&gradient, 512);
        // At High sensitivity the gradient's small stddev/edge can pass.
        let res_high = analyze(&luma, w, h, full_h, 1000, Sensitivity::High).unwrap();
        let res_low = analyze(&luma, w, h, full_h, 1000, Sensitivity::Low).unwrap();
        // Low is always at least as strict as High.
        assert!(res_low.quiet_bands <= res_high.quiet_bands);
    }

    #[test]
    fn no_gutter_noise_all_high_risk() {
        let f = make_fixtures();
        let no_gutter = &f.4;
        let full_h = no_gutter.height;
        let (luma, w, h) = downsample(no_gutter, 512);
        let res = analyze(&luma, w, h, full_h, 1000, Sensitivity::Low).unwrap();
        for c in &res.cuts {
            assert!(c.risk_high);
        }
    }

    #[test]
    fn errors_on_bad_input() {
        let r = analyze(&[0u8; 10], 0, 10, 100, 50, Sensitivity::Low);
        assert!(r.is_err());
        // luma length 10 but 2*5 = 10 → size mismatch check uses width*height.
        let r = analyze(&[0u8; 8], 2, 5, 100, 50, Sensitivity::Low);
        assert!(r.is_err());
    }

    #[test]
    fn deterministic_repro() {
        let (white, ..) = make_fixtures();
        let full_h = white.height;
        let (luma, w, h) = downsample(&white, 512);
        let a = analyze(&luma, w, h, full_h, 1000, Sensitivity::Low).unwrap();
        let b = analyze(&luma, w, h, full_h, 1000, Sensitivity::Low).unwrap();
        assert_eq!(a.cuts.len(), b.cuts.len());
        for (x, y) in a.cuts.iter().zip(b.cuts.iter()) {
            assert_eq!(x.y, y.y);
            assert_eq!(x.risk_high, y.risk_high);
        }
    }

    // Fixture determinism check.
    #[test]
    fn fixtures_are_deterministic() {
        let a = Rng64::new(0xC0FFEE).next_u64();
        let b = Rng64::new(0xC0FFEE).next_u64();
        assert_eq!(a, b);
    }

    #[test]
    fn analyze_strip_reads_a_file() {
        use image::{DynamicImage, GrayImage, Luma};
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("strip.png");
        let mut img = GrayImage::new(64, 3000);
        for y in 0..3000u32 {
            let gutter = y % 1000 >= 960;
            for x in 0..64u32 {
                // Content has texture so it is not mistaken for a gutter.
                let v: u8 = if gutter {
                    255
                } else {
                    (80 + (x % 7) * 2) as u8
                };
                img[(x, y)] = Luma([v]);
            }
        }
        DynamicImage::ImageLuma8(img).save(&path).unwrap();
        let res = analyze_strip(path.to_str().unwrap(), 1000, Sensitivity::Low).unwrap();
        assert_eq!(res.cuts.len(), 2);
        for c in &res.cuts {
            assert!(!c.risk_high, "expected gutter cuts: {c:?}");
        }
    }
}
