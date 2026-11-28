//! Streaming stitch + slice render (FR-07, FR-10).
//!
//! The public `render` entry point is stable; `render_with` adds cancel and
//! progress hooks for the JNI job API. Host tests exercise the pixel-exact
//! baseline path.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use image::{imageops, DynamicImage, RgbaImage};

use crate::plan::{OutputFormat, OutputMode, Plan};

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
    #[error("cancelled")]
    Cancelled,
}

/// Render `plan` and write output files under `out_dir`.
pub fn render(plan: &Plan, out_dir: &Path) -> Result<RenderOutput, RenderError> {
    render_with(plan, out_dir, &AtomicBool::new(false), &|_| {})
}

/// Render with a cancellation flag (FR-11). Checked between pages and slices.
pub fn render_cancellable(
    plan: &Plan,
    out_dir: &Path,
    cancel: &AtomicBool,
) -> Result<RenderOutput, RenderError> {
    render_with(plan, out_dir, cancel, &|_| {})
}

/// Render with cancellation and a progress callback (0.0 ..= 1.0).
pub fn render_with(
    plan: &Plan,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(f32),
) -> Result<RenderOutput, RenderError> {
    if plan.width == 0 {
        return Err(RenderError::Plan("width must be > 0".into()));
    }
    std::fs::create_dir_all(out_dir)?;
    progress(0.02);

    // Load & normalize inputs.
    let mut pages: Vec<RgbaImage> = Vec::with_capacity(plan.inputs.len());
    let n = plan.inputs.len().max(1);
    for (i, input) in plan.inputs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        progress(0.05 + 0.65 * (i as f32 / n as f32));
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

    // Build the full strip (M2 baseline; M3 will stream by segment).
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
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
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
    progress(0.75);

    // Format caps (PRD §8).
    let cap = plan.format.max_dim();
    if plan.width > cap || total_h > cap {
        return Err(RenderError::Plan(format!(
            "{}×{} exceeds {}px {} cap",
            plan.width,
            total_h,
            cap,
            plan.format.ext()
        )));
    }

    let bounds = slice_boundaries(plan, total_h)?;
    let mut out = RenderOutput {
        files: Vec::new(),
        strip_height: total_h,
        n_slices: bounds.len(),
    };

    if matches!(plan.output_mode, OutputMode::Strip | OutputMode::Both) {
        let path = out_dir.join(format!("{}_000.{}", plan.prefix, plan.format.ext()));
        write_image(&DynamicImage::ImageRgba8(strip.clone()), &path, plan)?;
        out.files.push(path);
        progress(0.85);
    }

    let total_slices = bounds.len().max(1);
    for (i, (y0, y1)) in bounds.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let slice: RgbaImage = imageops::crop_imm(&strip, 0, y0, plan.width, y1 - y0).to_image();
        let path = out_dir.join(format!(
            "{}_{:03}.{}",
            plan.prefix,
            i + 1,
            plan.format.ext()
        ));
        write_image(&DynamicImage::ImageRgba8(slice), &path, plan)?;
        out.files.push(path);
        progress(0.85 + 0.15 * ((i + 1) as f32 / total_slices as f32));
    }

    progress(1.0);
    Ok(out)
}

/// Slice boundaries `[y0, y1)`; empty when slices are not requested.
fn slice_boundaries(plan: &Plan, total_h: u32) -> Result<Vec<(u32, u32)>, RenderError> {
    if !matches!(plan.output_mode, OutputMode::Slices | OutputMode::Both) {
        return Ok(Vec::new());
    }
    let max_h = plan.max_slice_h.max(1);
    let cuts: Vec<u32> = if plan.cuts.is_empty() {
        (max_h..total_h).step_by(max_h as usize).collect()
    } else {
        let mut prev = 0u32;
        for &cut in &plan.cuts {
            if cut <= prev || cut >= total_h || cut - prev > max_h {
                return Err(RenderError::Plan(format!(
                    "invalid cut {cut} after {prev} (max {max_h}, total {total_h})"
                )));
            }
            prev = cut;
        }
        if total_h - prev > max_h {
            return Err(RenderError::Plan(format!(
                "last slice {} exceeds max {max_h}",
                total_h - prev
            )));
        }
        plan.cuts.clone()
    };
    let mut edges = Vec::with_capacity(cuts.len() + 2);
    edges.push(0);
    edges.extend(cuts);
    edges.push(total_h);
    Ok(edges.windows(2).map(|w| (w[0], w[1])).collect())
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
            // `image`'s WebP encoder has no public quality knob; M4 can
            // swap in `image-webp` for FR-14 quality stepping.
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

    #[test]
    fn max_slice_h_is_honored() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let a = write_png(d, "a.png", 100, 500, Rgba([10, 20, 30, 255]));
        let mut plan = Plan::new_from_files(&[a.to_string_lossy().into()], 100);
        plan.output_mode = OutputMode::Slices;
        plan.format = OutputFormat::Png;
        plan.max_slice_h = 200;
        let out = render(&plan, &d.join("out")).unwrap();
        assert_eq!(out.n_slices, 3, "500px / 200px → 3 slices");
        let names: Vec<String> = out
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["strip_001.png", "strip_002.png", "strip_003.png"]
        );
        for f in &out.files {
            assert!(image::open(f).unwrap().height() <= 200);
        }
    }

    #[test]
    fn manual_cuts_are_honored() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let a = write_png(d, "a.png", 100, 500, Rgba([10, 20, 30, 255]));
        let mut plan = Plan::new_from_files(&[a.to_string_lossy().into()], 100);
        plan.output_mode = OutputMode::Slices;
        plan.format = OutputFormat::Png;
        plan.max_slice_h = 300;
        plan.cuts = vec![120, 400];
        let out = render(&plan, &d.join("out")).unwrap();
        assert_eq!(out.n_slices, 3);
        assert_eq!(image::open(&out.files[0]).unwrap().height(), 120);
        assert_eq!(image::open(&out.files[1]).unwrap().height(), 280);
        assert_eq!(image::open(&out.files[2]).unwrap().height(), 100);
    }

    #[test]
    fn invalid_manual_cuts_rejected() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let a = write_png(d, "a.png", 100, 500, Rgba([10, 20, 30, 255]));
        let mut plan = Plan::new_from_files(&[a.to_string_lossy().into()], 100);
        plan.max_slice_h = 200;
        plan.cuts = vec![250];
        assert!(render(&plan, &d.join("out")).is_err());
    }

    #[test]
    fn cancel_stops_render() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let a = write_png(d, "a.png", 100, 100, Rgba([10, 20, 30, 255]));
        let plan = Plan::new_from_files(&[a.to_string_lossy().into()], 100);
        let cancel = AtomicBool::new(true);
        assert!(matches!(
            render_cancellable(&plan, &d.join("out"), &cancel),
            Err(RenderError::Cancelled)
        ));
    }
}
