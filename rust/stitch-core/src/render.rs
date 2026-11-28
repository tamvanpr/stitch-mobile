//! Stitch + slice render (FR-05/07/10).
//!
//! No width normalization: the strip uses the widest input at natural size.
//! Narrower pages are centered horizontally over the background color.
//! EXIF orientation is applied before layout.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use image::metadata::Orientation;
use image::{imageops, DynamicImage, GenericImageView, ImageDecoder, ImageReader, RgbaImage};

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
    if plan.inputs.is_empty() {
        return Err(RenderError::Plan("no inputs".into()));
    }
    std::fs::create_dir_all(out_dir)?;
    progress(0.02);

    // First pass: oriented dimensions from headers only. This keeps RAM low
    // on 4 GB devices — no page pixel buffers are held at this stage.
    let n = plan.inputs.len();
    let mut heights = Vec::with_capacity(n);
    let mut strip_width = 0u32;
    for (i, input) in plan.inputs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        progress(0.02 + 0.08 * (i as f32 / n as f32));
        let (w, h) = oriented_dims(&input.path)?;
        strip_width = strip_width.max(w);
        heights.push(h);
    }
    if strip_width == 0 {
        return Err(RenderError::Plan("zero-width input".into()));
    }

    let gap = plan.gap;
    let total_h: u32 = heights
        .iter()
        .sum::<u32>()
        .saturating_add(gap.saturating_mul((n - 1) as u32));
    let strip_bytes = strip_width as u64 * total_h as u64 * 4;
    if strip_bytes > 300 * 1024 * 1024 {
        return Err(RenderError::Plan(format!(
            "strip terlalu besar (~{} MB); kurangi jumlah/gambar",
            strip_bytes / 1024 / 1024
        )));
    }

    let bg = parse_color(&plan.background);
    let mut strip = RgbaImage::new(strip_width, total_h);
    for p in strip.pixels_mut() {
        *p = bg;
    }

    // Second pass: decode and copy one page at a time, then drop it.
    let mut y = 0u32;
    for (i, input) in plan.inputs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        progress(0.10 + 0.65 * (i as f32 / n as f32));
        let page = load_page(&input.path)?;
        let page_w = page.width() as usize;
        let x0 = ((strip_width - page.width()) / 2) as usize;
        for py in 0..page.height() as usize {
            if py % 64 == 0 && cancel.load(Ordering::Relaxed) {
                return Err(RenderError::Cancelled);
            }
            let src = &page.as_raw()[py * page_w * 4..(py + 1) * page_w * 4];
            let pixel_start = (y as usize + py) * strip_width as usize + x0;
            let byte_start = pixel_start * 4;
            let dst = &mut strip.as_mut()[byte_start..byte_start + page_w * 4];
            dst.copy_from_slice(src);
        }
        y = y.saturating_add(heights[i]).saturating_add(gap);
        drop(page);
    }
    progress(0.75);

    // Format caps (PRD §8).
    let cap = plan.format.max_dim();
    if strip_width > cap || total_h > cap {
        return Err(RenderError::Plan(format!(
            "{}×{} exceeds {}px {} cap",
            strip_width,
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
        write_image(&strip, &path, plan)?;
        out.files.push(path);
        progress(0.85);
    }

    let total_slices = bounds.len().max(1);
    for (i, (y0, y1)) in bounds.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let slice: RgbaImage = imageops::crop_imm(&strip, 0, y0, strip_width, y1 - y0).to_image();
        let path = out_dir.join(format!(
            "{}_{:03}.{}",
            plan.prefix,
            i + 1,
            plan.format.ext()
        ));
        write_image(&slice, &path, plan)?;
        out.files.push(path);
        progress(0.85 + 0.15 * ((i + 1) as f32 / total_slices as f32));
    }

    progress(1.0);
    Ok(out)
}

/// Minimal view that drops alpha on the fly so JPEG encoding needs no
/// full-size RGB copy of the strip.
struct RgbView<'a>(&'a RgbaImage);

impl GenericImageView for RgbView<'_> {
    type Pixel = image::Rgb<u8>;

    fn dimensions(&self) -> (u32, u32) {
        self.0.dimensions()
    }

    fn get_pixel(&self, x: u32, y: u32) -> Self::Pixel {
        let p = self.0.get_pixel(x, y);
        image::Rgb([p[0], p[1], p[2]])
    }
}

/// Oriented dimensions from the header only (no full decode).
fn oriented_dims(path: &str) -> Result<(u32, u32), RenderError> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let swapped = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    Ok(if swapped { (h, w) } else { (w, h) })
}

/// Decode one input and apply its EXIF orientation.
fn load_page(path: &str) -> Result<RgbaImage, RenderError> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder)?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    Ok(img.into_rgba8())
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

fn write_image(img: &RgbaImage, path: &Path, plan: &Plan) -> Result<(), RenderError> {
    match plan.format {
        OutputFormat::Png | OutputFormat::WebP => {
            img.save(path)?;
        }
        OutputFormat::Jpeg => {
            let f = std::fs::File::create(path)?;
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(f, plan.quality);
            // Stream RGB pixels from the RGBA strip without a full-size copy.
            encoder.encode_image(&RgbView(img))?;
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

        let mut plan = Plan::new_from_files(&[
            a.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
        ]);
        plan.output_mode = OutputMode::Both;
        plan.format = OutputFormat::Png;
        plan.gap = 10;
        plan.background = "#000000".into();

        let out_dir = d.join("out");
        // No resize: 300 + 10 + 300 = 610 px tall, 200 px wide.
        let out = render(&plan, &out_dir).unwrap();
        assert_eq!(out.strip_height, 610);
        assert!(out.files.len() >= 1, "at least the strip");

        let strip = image::open(out.files[0].as_path()).unwrap();
        assert_eq!(strip.width(), 200);
        assert_eq!(strip.height(), 610);
    }

    #[test]
    fn widest_input_sets_strip_width_and_narrow_pages_are_centered() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let narrow = write_png(d, "narrow.png", 100, 200, Rgba([0, 0, 255, 255]));
        let wide = write_png(d, "wide.png", 200, 120, Rgba([255, 0, 0, 255]));

        let mut plan = Plan::new_from_files(&[
            narrow.to_string_lossy().into_owned(),
            wide.to_string_lossy().into_owned(),
        ]);
        plan.output_mode = OutputMode::Strip;
        plan.format = OutputFormat::Png;
        plan.background = "#000000".into();
        let out = render(&plan, &d.join("out")).unwrap();
        let strip = image::open(&out.files[0]).unwrap().to_rgba8();
        assert_eq!(strip.dimensions(), (200, 320));
        assert_eq!(strip.get_pixel(0, 0).0, [0, 0, 0, 255]); // background margin
        assert_eq!(strip.get_pixel(50, 0).0, [0, 0, 255, 255]); // centered 100px page
        assert_eq!(strip.get_pixel(100, 200).0, [255, 0, 0, 255]); // full-width page
    }

    #[test]
    fn render_missing_input_errors() {
        let dir = TempDir::new().unwrap();
        let plan = Plan::new_from_files(&["/nonexistent/x.png".into()]);
        assert!(render(&plan, dir.path()).is_err());
    }

    #[test]
    fn quality_affects_size_jpeg() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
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

        let mut plan = Plan::new_from_files(&[p.to_string_lossy().into_owned()]);
        plan.output_mode = OutputMode::Strip;
        plan.format = OutputFormat::Jpeg;
        plan.quality = 10;
        let low = render(&plan, &out_dir).unwrap();
        let low_size = std::fs::metadata(&low.files[0]).unwrap().len();

        let mut plan2 = plan.clone();
        plan2.quality = 95;
        let high = render(&plan2, &d.join("out2")).unwrap();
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
        let mut plan = Plan::new_from_files(&[a.to_string_lossy().into_owned()]);
        plan.output_mode = OutputMode::Slices;
        plan.format = OutputFormat::Png;
        plan.max_slice_h = 200;
        let out = render(&plan, &d.join("out")).unwrap();
        assert_eq!(out.n_slices, 3, "500px / 200px = 3 slices");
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
        let mut plan = Plan::new_from_files(&[a.to_string_lossy().into_owned()]);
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
        let mut plan = Plan::new_from_files(&[a.to_string_lossy().into_owned()]);
        plan.max_slice_h = 200;
        plan.cuts = vec![250];
        assert!(render(&plan, &d.join("out")).is_err());
    }

    #[test]
    fn cancel_stops_render() {
        let dir = TempDir::new().unwrap();
        let d = dir.path();
        let a = write_png(d, "a.png", 100, 100, Rgba([10, 20, 30, 255]));
        let plan = Plan::new_from_files(&[a.to_string_lossy().into_owned()]);
        let cancel = AtomicBool::new(true);
        assert!(matches!(
            render_cancellable(&plan, &d.join("out"), &cancel),
            Err(RenderError::Cancelled)
        ));
    }
}
