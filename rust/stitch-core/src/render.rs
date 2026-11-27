//! Streaming stitch + slice render (FR-07, FR-10).
//!
//! M1 baseline: loads input bitmaps via the `image` crate, normalizes to
//! `plan.width`, composites the full strip, and writes output files.
//!
//! ## Memory note
//! This baseline holds the full strip in memory — adequate for host unit
//! tests and moderate sizes. The M2 production path switches to
//! per-segment streaming (PRD §6.4 step 2) so a 100 MP strip stays under
//! the 300 MB native peak (FR-07). The public API (`render`) is stable
//! across that change.

use std::path::Path;

use image::{imageops, DynamicImage, RgbaImage};

use crate::plan::{OutputFormat, Plan};

/// Render result.
#[derive(Debug)]
pub struct RenderOutput {
    /// Output files written, in order (strip first if included).
    pub files: Vec<std::path::PathBuf>,
    /// Total strip height in px.
    pub strip_height: u32,
    /// Number of slices produced (0 for strip-only mode).
    pub n_slices: usize,
}

/// Error type for render failures.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("invalid plan: {0}")]
    Plan(String),
}

/// Render `plan` and write output files under `out_dir`.
pub fn render(plan: &Plan, out_dir: &Path) -> Result<RenderOutput, RenderError> {
    if plan.width == 0 {
        return Err(RenderError::Plan("width must be > 0".into()));
    }
    std::fs::create_dir_all(out_dir)?;

    // Load & normalize inputs.
    let mut pages: Vec<RgbaImage> = Vec::with_capacity(plan.inputs.len());
    for input in &plan.inputs {
        let img = image::open(input.path.as_str())?;
        let mut rgba = img.to_rgba8();
        if rgba.width() != plan.width {
            let new_h = rgba.height().saturating_mul(plan.width) / rgba.width();
            let new_h = if new_h == 0 { 1 } else { new_h };
            rgba = imageops::resize(
                &rgba,
                plan.width,
                new_h,
                image::imageops::FilterType::Lanczos3,
            );
        }
        pages.push(rgba);
    }

    // Build the full strip (baseline; M2 streams per-segment instead).
    let bg = parse_color(&plan.background);
    let gap = plan.gap;
    let total_h: u32 = pages
        .iter()
        .map(|p| p.height())
        .sum::<u32>()
        .saturating_add(gap.saturating_mul((pages.len().saturating_sub(1)) as u32));
    let mut strip = RgbaImage::new(plan.width, total_h);
    for p in strip.pixels_mut() {
        *p = bg;
    }

    let mut y = 0u32;
    for page in &pages {
        let page_w = page.width();
        for py in 0..page.height() {
            let src =
                &page.as_raw()[py as usize * page_w as usize..(py + 1) as usize * page_w as usize];
            let dst = &mut strip.as_mut()[(y + py) as usize * plan.width as usize
                ..((y + py + 1) as usize) * plan.width as usize];
            dst.copy_from_slice(src);
        }
        y = y.saturating_add(page.height()).saturating_add(gap);
    }

    // Decide slice boundaries. M1: even slices of `max_slice_h` when
    // slices are requested (safe-cut is applied by the caller via
    // `analyze` and passed through the job API; this baseline supports
    // the simple even split used by host tests).
    let max_slice_h = if matches!(
        plan.output_mode,
        crate::plan::OutputMode::Slices | crate::plan::OutputMode::Both
    ) {
        8000usize
    } else {
        0
    };

    let mut out = RenderOutput {
        files: Vec::new(),
        strip_height: total_h,
        n_slices: 0,
    };

    let ext = plan.format.ext();
    if matches!(
        plan.output_mode,
        crate::plan::OutputMode::Strip | crate::plan::OutputMode::Both
    ) {
        let path = out_dir.join(format!("{}_000.{ext}", plan.prefix));
        write_image(&DynamicImage::ImageRgba8(strip.clone()), &path, plan)?;
        out.files.push(path);
    }

    if max_slice_h > 0 {
        let n = total_h.div_ceil(max_slice_h as u32) as usize;
        out.n_slices = n;
        let pad = 3usize.max(n.to_string().len());
        for i in 0..n {
            let y0 = (i * max_slice_h) as u32;
            let y1 = (((i + 1) * max_slice_h) as u32).min(total_h);
            let slice: RgbaImage =
                imageops::crop_imm(&strip, 0, y0, plan.width, y1 - y0).to_image();
            let path = out_dir.join(format!("{}_{i:0pad$}.{ext}", plan.prefix));
            write_image(&DynamicImage::ImageRgba8(slice), &path, plan)?;
            out.files.push(path);
        }
    }

    Ok(out)
}

fn write_image(img: &DynamicImage, path: &Path, plan: &Plan) -> Result<(), RenderError> {
    match plan.format {
        OutputFormat::Png => img.save(path)?,
        OutputFormat::Jpeg => {
            let mut f = std::fs::File::create(path)?;
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, plan.quality);
            img.write_with_encoder(encoder)?;
        }
        OutputFormat::WebP => {
            // The `image` crate's WebP encoder has no public quality knob;
            // `DynamicImage::save` applies a fixed default. FR-14 (per-file
            // size cap) will switch to `image-webp` in M2 for real
            // quality control.
            img.save(path)?;
        }
    }
    Ok(())
}

/// Parse `#RRGGBB` into an `image::Rgba` pixel.
fn parse_color(hex: &str) -> image::Rgba<u8> {
    let h = hex.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or(0);
    image::Rgba([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Rng64;
    use crate::plan::{OutputMode, Plan};
    use image::{Rgba, RgbaImage};
    use std::io::Write;
    use tempfile::TempDir;

    /// Write a small solid-color PNG to a temp file, return its path.
    fn write_png(dir: &Path, name: &str, w: u32, h: u32, color: Rgba<u8>) -> std::path::PathBuf {
        let p = dir.join(name);
        let img = RgbaImage::from_pixel(w, h, color);
        DynamicImage::ImageRgba8(img).save(&p).unwrap();
        p
    }

    #[test]
    fn render_strip_and_slices() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let a = write_png(d, "a.png", 200, 300, Rgba([255, 0, 0, 255]));
        let b = write_png(d, "b.png", 200, 300, Rgba([0, 255, 0, 255]));

        let mut plan = Plan::new_from_files(
            &[a.to_string_lossy().into(), b.to_string_lossy().into()],
            400,
        );
        plan.output_mode = OutputMode::Both;
        plan.format = OutputFormat::Png;
        plan.gap = 10;
        plan.background = "#000000".into();

        let out_dir = d.join("out");
        // The test's PNGs are 200×300; normalizing to 400-wide upscales
        // to 400×600, so the strip is 600 + 10 + 600 = 1210 px tall.
        let out = render(&plan, &out_dir).unwrap();
        assert_eq!(
            out.strip_height, 1210,
            "600 + 10 + 600 (upscaled from 200×300)"
        );
        assert!(out.files.len() >= 1, "at least the strip");

        // Decode the strip and check its dimensions.
        let strip = image::open(out.files[0].as_path()).unwrap();
        assert_eq!(strip.width(), 400);
        assert_eq!(strip.height(), 1210, "strip height must match strip_height");
    }

    #[test]
    fn render_slice_width_normalized() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let a = write_png(d, "a.png", 100, 200, Rgba([0, 0, 255, 255]));

        let mut plan = Plan::new_from_files(&[a.to_string_lossy().into()], 200);
        plan.output_mode = OutputMode::Both;
        plan.format = OutputFormat::Png;

        let out_dir = d.join("out");
        let out = render(&plan, &out_dir).unwrap();
        let strip = image::open(out.files[0].as_path()).unwrap();
        assert_eq!(strip.width(), 200, "width normalized to plan.width");
    }

    #[test]
    fn render_missing_input_errors() {
        let dir = TempDir::new().unwrap();
        let plan = Plan::new_from_files(&["/nonexistent/x.png".into()], 100);
        let r = render(&plan, dir.path());
        assert!(r.is_err());
    }

    #[test]
    fn quality_affects_size_jpeg() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        // A larger noisy image makes quality visibly matter.
        let (W, H) = (512, 512);
        let mut noisy = RgbaImage::new(W, H);
        let mut rng = Rng64::new(42);
        for i in 0..(W * H) {
            let v = rng.next_u8();
            let y = i / W;
            let x = i % W;
            noisy[(y as u32, x as u32)] = Rgba([v, v, v, 255]);
        }
        let p = d.join("noisy.png");
        DynamicImage::ImageRgba8(noisy).save(&p).unwrap();

        let out_dir = d.join("out");
        std::fs::create_dir_all(&out_dir).unwrap();

        let mut plan = Plan::new_from_files(&[p.to_string_lossy().into()], 512);
        plan.output_mode = OutputMode::Strip;
        plan.format = OutputFormat::Jpeg;
        plan.quality = 10;
        let low = render(&plan, &out_dir).unwrap();
        let low_size = std::fs::metadata(&low.files[0]).unwrap().len();

        let mut plan2 = plan.clone();
        plan2.quality = 95;
        let out_dir2 = d.join("out2");
        let high = render(&plan2, &out_dir2).unwrap();
        let high_size = std::fs::metadata(&high.files[0]).unwrap().len();

        assert!(
            high_size > low_size,
            "JPEG quality 95 ({high_size} B) must exceed quality 10 ({low_size} B)"
        );
    }
}
