//! Deterministic synthetic test fixtures (host-side, no emulator needed).
//!
//! Used by M1's safe-cut tests (§7): white gutter, black gutter, gradient
//! background, textured "text block", no-gutter strip. All generated in
//! memory from a fixed seed, so CI results are reproducible.

/// Deterministic pseudo-random bytes (xorshift64).
pub struct Rng64(u64);

impl Rng64 {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// Uniform u8 in [0, 255].
    pub fn next_u8(&mut self) -> u8 {
        (self.next_u64() >> 56) as u8
    }
}

/// A tiny in-memory grayscale raster.
#[derive(Debug, Clone)]
pub struct GrayRaster {
    pub width: usize,
    pub height: usize,
    /// Row-major luminance, values 0..=255.
    pub pixels: Vec<u8>,
}

impl GrayRaster {
    /// Create a raster filled with a single luminance value.
    pub fn filled(width: usize, height: usize, value: u8) -> Self {
        Self {
            width,
            height,
            pixels: vec![value; width * height],
        }
    }

    /// Set pixel (x, y).
    pub fn set(&mut self, x: usize, y: usize, value: u8) {
        self.pixels[y * self.width + x] = value;
    }
    /// Get pixel (x, y).
    pub fn get(&self, x: usize, y: usize) -> u8 {
        self.pixels[y * self.width + x]
    }
}

/// Build the §7 fixture set: 512-wide rasters, 4000 tall.
pub fn make_fixtures() -> (
    GrayRaster, // white_gutter
    GrayRaster, // black_gutter
    GrayRaster, // gradient
    GrayRaster, // textured_block
    GrayRaster, // no_gutter
) {
    const W: usize = 512;
    const H: usize = 4000;
    let seed = 0xC0FFEE;

    // 1) White gutter: 1000-px white content blocks separated by 50-px
    //    white gutters — a fully-white raster would be trivially "quiet";
    //    so content is a soft gray gradient, gutter stays pure white.
    // Gutter sits just before each 1000px target cut so it can be selected.
    let white = gray_content_blocks(seed, W, H, 950, 50, 255, 120, 200);
    // 2) Black gutter: same layout, background 0, content 60..140.
    let black = gray_content_blocks(seed, W, H, 950, 50, 0, 60, 140);
    // 3) Gradient: vertical ramp, no gutters.
    let gradient = gradient_raster(W, H);
    // 4) Textured "text block": dense noise inside content areas.
    let textured = textured_raster(seed, W, H, 1000, 50);
    // 5) No gutter: uniform noise across the whole strip.
    let no_gutter = noise_raster(seed, W, H);

    (white, black, gradient, textured, no_gutter)
}

/// Content blocks of height `content_h` separated by `gutter_h` px of the
/// background color. Each block has a horizontal ramp between `lo`..`hi`.
fn gray_content_blocks(
    seed: u64,
    w: usize,
    h: usize,
    content_h: usize,
    gutter_h: usize,
    bg: u8,
    lo: u8,
    hi: u8,
) -> GrayRaster {
    let mut r = GrayRaster::filled(w, h, bg);
    let span = content_h + gutter_h;
    let mut block = 0usize;
    let mut rng = Rng64::new(seed);
    for y in 0..h {
        let off = y % span;
        if off < content_h {
            let jitter = (rng.next_u64() % 16) as u8;
            let t = off as u32;
            let base = (lo as u32 + (hi as u32 - lo as u32) * t / content_h as u32) as u8;
            for x in 0..w {
                let v = base
                    .wrapping_add(jitter % 4)
                    .wrapping_add((x as u64 % 7).min(3) as u8);
                r.set(x, y, v);
            }
        }
        block += 1;
    }
    let _ = block;
    r
}

fn gradient_raster(w: usize, h: usize) -> GrayRaster {
    let mut r = GrayRaster::filled(w, h, 0);
    for y in 0..h {
        let v = (y * 255 / h.saturating_sub(1).max(1)) as u8;
        for x in 0..w {
            r.set(x, y, v);
        }
    }
    r
}

fn textured_raster(seed: u64, w: usize, h: usize, content_h: usize, gutter_h: usize) -> GrayRaster {
    let mut r = GrayRaster::filled(w, h, 255);
    let span = content_h + gutter_h;
    let mut rng = Rng64::new(seed);
    for y in 0..h {
        if y % span < content_h {
            for x in 0..w {
                // Pseudo text: alternating dense rows.
                let v = if y % 3 < 2 { rng.next_u8() } else { 240 };
                r.set(x, y, v);
            }
        }
    }
    r
}

fn noise_raster(seed: u64, w: usize, h: usize) -> GrayRaster {
    let mut r = GrayRaster::filled(w, h, 0);
    let mut rng = Rng64::new(seed ^ 0xBEEF);
    for y in 0..h {
        for x in 0..w {
            r.set(x, y, rng.next_u8());
        }
    }
    r
}
