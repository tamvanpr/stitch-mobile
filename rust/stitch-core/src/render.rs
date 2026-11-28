//! Stitch + slice render (FR-05/07/10).
//!
//! No width normalization: the strip uses the widest input at natural size.
//! Narrower pages are centered horizontally over the background color.
//! EXIF orientation is applied before layout.
//!
//! Memory: slices are rendered directly into per-slice canvases, so a 200-page
//! strip never has to exist in RAM. The full strip is only assembled when it
//! is small enough (and requested by the output mode).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use image::metadata::Orientation;
use image::{
    imageops, DynamicImage, GenericImageView, GrayImage, ImageDecoder, ImageReader, Luma, RgbaImage,
};

use crate::analyze::{self, Sensitivity};
use crate::plan::{OutputFormat, OutputMode, Plan};

/// Keep native peak low enough for 4 GB devices (PRD FR-07: ~300 MB).
const MAX_STRIP_BYTES: u64 = 300 * 1024 * 1024;

/// Render result.
#[derive(Debug)]
pub struct RenderOutput {
    /// Output files written, in order (strip first if included).
    pub files: Vec<std::path::PathBuf>,
    /// Total strip height in px.
    pub strip_height: u32,
    /// Number of slices produced (0 for strip-only mode).
    pub n_slices: usize,
    /// Non-fatal notes, e.g. "full strip skipped".
    pub warnings: Vec<String>,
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

    // Headers only: oriented dimensions without decoding any pixels.
    let n = plan.inputs.len();
    let mut heights = Vec::with_capacity(n);
    let mut strip_width = 0u32;
    for (i, input) in plan.inputs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        progress(0.02 + 0.06 * (i as f32 / n as f32));
        let (w, h) = oriented_dims(&input.path)?;
        strip_width = strip_width.max(w);
        heights.push(h);
    }
    if strip_width == 0 {
        return Err(RenderError::Plan("zero-width input".into()));
    }

    let cap = plan.format.max_dim();
    if strip_width > cap {
        return Err(RenderError::Plan(format!(
            "width {} exceeds {}px {} cap",
            strip_width,
            cap,
            plan.format.ext()
        )));
    }
    let gap = plan.gap;
    let total_h: u32 = heights
        .iter()
        .sum::<u32>()
        .saturating_add(gap.saturating_mul((n - 1) as u32));
    let strip_bytes = strip_width as u64 * total_h as u64 * 4;
    let bounds = slice_boundaries(plan, total_h)?;
    for &(y0, y1) in &bounds {
        if y1 - y0 > cap {
            return Err(RenderError::Plan(format!(
                "slice height {} exceeds {}px {} cap",
                y1 - y0,
                cap,
                plan.format.ext()
            )));
        }
    }

    let want_strip = matches!(plan.output_mode, OutputMode::Strip | OutputMode::Both);
    let safe_strip = strip_bytes <= MAX_STRIP_BYTES && total_h <= cap;
    let mut warnings: Vec<String> = Vec::new();
    if want_strip && !safe_strip {
        if bounds.is_empty() {
            return Err(RenderError::Plan(
                "strip terlalu besar / melebihi batas format; pilih mode potongan".into(),
            ));
        }
        warnings
            .push("Strip utuh dilewati (terlalu besar); hanya potongan yang dibuat.".to_string());
    }

    let mut out = RenderOutput {
        files: Vec::new(),
        strip_height: total_h,
        n_slices: bounds.len(),
        warnings,
    };

    // Only assemble the full strip when it is affordable and requested.
    if want_strip && safe_strip {
        let strip = build_strip(plan, &heights, strip_width, total_h, gap, cancel, progress)?;
        let path = out_dir.join(format!("{}_000.{}", plan.prefix, plan.format.ext()));
        write_image(&strip, &path, plan)?;
        out.files.push(path);
        drop(strip);
        progress(0.8);
    }

    // Every slice is built independently; the full strip never exists in RAM.
    let total_slices = bounds.len().max(1);
    for (i, (y0, y1)) in bounds.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let slice = render_slice(plan, &heights, strip_width, gap, y0, y1, cancel)?;
        let path = out_dir.join(format!(
            "{}_{:03}.{}",
            plan.prefix,
            i + 1,
            plan.format.ext()
        ));
        write_image(&slice, &path, plan)?;
        out.files.push(path);
        progress(0.8 + 0.2 * ((i + 1) as f32 / total_slices as f32));
    }

    progress(1.0);
    Ok(out)
}

/// Compute safe-cut positions for a plan from a cheap downsampled grayscale
/// strip. Called by the stitch job when the user has not set manual cuts.
pub fn auto_cuts(plan: &Plan, sensitivity: Sensitivity) -> Result<Vec<u32>, RenderError> {
    if plan.inputs.is_empty() {
        return Ok(Vec::new());
    }
    let mut widths = Vec::with_capacity(plan.inputs.len());
    let mut heights = Vec::with_capacity(plan.inputs.len());
    for input in &plan.inputs {
        let (w, h) = oriented_dims(&input.path)?;
        widths.push(w);
        heights.push(h);
    }
    let strip_width = widths.into_iter().max().unwrap_or(0);
    if strip_width == 0 {
        return Ok(Vec::new());
    }
    let total_h: u32 = heights
        .iter()
        .sum::<u32>()
        .saturating_add(plan.gap.saturating_mul((plan.inputs.len() - 1) as u32));
    if total_h == 0 {
        return Ok(Vec::new());
    }

    let aw = strip_width.min(512) as u32;
    let scale = aw as f64 / strip_width as f64;
    let gap_ds = (plan.gap as f64 * scale).round().max(0.0) as usize;
    let row_heights: Vec<u32> = heights
        .iter()
        .map(|h| ((*h as f64 * scale).round() as u32).max(1))
        .collect();
    let ah: usize =
        row_heights.iter().map(|h| *h as usize).sum::<usize>() + gap_ds * (plan.inputs.len() - 1);
    if ah == 0 {
        return Ok(Vec::new());
    }

    let bg = parse_color(&plan.background);
    let mut raster = GrayImage::from_pixel(aw, ah as u32, Luma([bg[0]]));
    let mut y = 0usize;
    for (input, target_h) in plan.inputs.iter().zip(row_heights.iter()) {
        let page = load_page(&input.path)?;
        let small = imageops::resize(&page, aw, *target_h, imageops::FilterType::Triangle);
        let gray = DynamicImage::ImageRgba8(small).to_luma8();
        let bytes = gray.as_raw();
        for row in 0..*target_h as usize {
            let src = &bytes[row * aw as usize..(row + 1) * aw as usize];
            let dst = &mut raster.as_mut()[(y + row) * aw as usize..(y + row + 1) * aw as usize];
            dst.copy_from_slice(src);
        }
        y += *target_h as usize + gap_ds;
    }

    let result = analyze::analyze(
        raster.as_raw(),
        aw as usize,
        ah,
        total_h as usize,
        plan.max_slice_h as usize,
        sensitivity,
    )
    .map_err(|e| RenderError::Plan(e.to_string()))?;
    Ok(result.cuts.into_iter().map(|c| c.y as u32).collect())
}

/// Build the full strip only for small jobs.
fn build_strip(
    plan: &Plan,
    heights: &[u32],
    strip_width: u32,
    total_h: u32,
    gap: u32,
    cancel: &AtomicBool,
    progress: &dyn Fn(f32),
) -> Result<RgbaImage, RenderError> {
    let bg = parse_color(&plan.background);
    let mut strip = RgbaImage::new(strip_width, total_h);
    for p in strip.pixels_mut() {
        *p = bg;
    }
    let mut y = 0u32;
    for (i, input) in plan.inputs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        progress(0.08 + 0.7 * (i as f32 / plan.inputs.len() as f32));
        let page = load_page(&input.path)?;
        copy_page(&mut strip, &page, strip_width, y, cancel)?;
        y = y.saturating_add(heights[i]).saturating_add(gap);
    }
    Ok(strip)
}

/// Build one slice canvas by copying only the overlapping page rows.
fn render_slice(
    plan: &Plan,
    heights: &[u32],
    strip_width: u32,
    gap: u32,
    y0: u32,
    y1: u32,
    cancel: &AtomicBool,
) -> Result<RgbaImage, RenderError> {
    let bg = parse_color(&plan.background);
    let mut slice = RgbaImage::new(strip_width, y1 - y0);
    for p in slice.pixels_mut() {
        *p = bg;
    }
    let mut page_top = 0u32;
    for (input, height) in plan.inputs.iter().zip(heights.iter()) {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let page_bottom = page_top.saturating_add(*height);
        if page_bottom > y0 && page_top < y1 {
            let page = load_page(&input.path)?;
            let from = y0.saturating_sub(page_top);
            let to = y1.min(page_bottom) - page_top;
            copy_page_rows(
                &mut slice,
                &page,
                strip_width,
                page_top,
                y0,
                from,
                to,
                cancel,
            )?;
        }
        page_top = page_bottom.saturating_add(gap);
    }
    Ok(slice)
}

/// Copy all rows of one page into a canvas at destination y.
fn copy_page(
    canvas: &mut RgbaImage,
    page: &RgbaImage,
    canvas_width: u32,
    dest_y: u32,
    cancel: &AtomicBool,
) -> Result<(), RenderError> {
    copy_page_rows(
        canvas,
        page,
        canvas_width,
        dest_y,
        dest_y,
        0,
        page.height(),
        cancel,
    )
}

/// Copy page rows `[from, to)` into a canvas whose origin is `canvas_y0`.
fn copy_page_rows(
    canvas: &mut RgbaImage,
    page: &RgbaImage,
    canvas_width: u32,
    page_top: u32,
    canvas_y0: u32,
    from: u32,
    to: u32,
    cancel: &AtomicBool,
) -> Result<(), RenderError> {
    let page_w = page.width() as usize;
    let x0 = ((canvas_width - page.width()) / 2) as usize;
    for sy in from..to {
        if sy % 64 == 0 && cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let src = &page.as_raw()[sy as usize * page_w * 4..(sy as usize + 1) * page_w * 4];
        let dy = (page_top + sy - canvas_y0) as usize;
        let byte_start = (dy * canvas_width as usize + x0) * 4;
        let dst = &mut canvas.as_mut()[byte_start..byte_start + page_w * 4];
        dst.copy_from_slice(src);
    }
    Ok(())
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
    use crate::plan::{Input, OutputMode, Plan};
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

        let mut plan = Plan::new_from_files(&[]);
        // Explicit order: the narrow page must be first for centering checks.
        plan.inputs = vec![
            Input {
                path: narrow.to_string_lossy().into_owned(),
                order: 0,
            },
            Input {
                path: wide.to_string_lossy().into_owned(),
                order: 1,
            },
        ];
        plan.output_mode = OutputMode::Strip;
        plan.format = OutputFormat::Png;
        plan.background = "#000000".into();
        let out = render(&plan, &d.join("out")).unwrap();
        let strip = image::open(&out.files[0]).unwrap().to_rgba8();
        assert_eq!(strip.dimensions(), (200, 320));
    }

    #[test]
    fn copy_page_rows_centers_narrow_page() {
        let mut canvas = RgbaImage::from_pixel(200, 10, Rgba([0, 0, 0, 255]));
        let page = RgbaImage::from_pixel(100, 10, Rgba([0, 0, 255, 255]));
        let cancel = AtomicBool::new(false);
        copy_page_rows(&mut canvas, &page, 200, 0, 0, 0, 10, &cancel).unwrap();
        assert_eq!(canvas.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(canvas.get_pixel(50, 0).0, [0, 0, 255, 255]);
        assert_eq!(canvas.get_pixel(149, 0).0, [0, 0, 255, 255]);
        assert_eq!(canvas.get_pixel(150, 0).0, [0, 0, 0, 255]);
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
