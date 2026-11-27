//! Fast header probe (M1 baseline).
//!
//! Reads just enough bytes to determine image dimensions without a full
//! decode — used by the Kotlin layer to build the editor's thumbnail list
//! and to plan the stitch. M2 adds EXIF-orientation reporting.
//!
//! Supported formats: PNG (IHDR), JPEG (SOF0/1/2/3), WebP (VP8/VP8L/VP8X).

use std::io::{Read, Seek, SeekFrom};

/// Metadata for one input file.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ProbeInfo {
    /// Absolute path probed.
    pub path: String,
    /// Image width in px, or 0 when undetermined.
    pub width: u32,
    /// Image height in px, or 0 when undetermined.
    pub height: u32,
    /// Human-readable format tag (`png`, `jpg`, `webp`, `?`).
    pub format: String,
    /// True when the header was parsed successfully.
    pub ok: bool,
}

/// Probe a single file.
pub fn probe_one(path: &str) -> ProbeInfo {
    let result = std::fs::File::open(path).and_then(|mut f| {
        probe_file(&mut f).map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "header"))
    });
    match result {
        Ok((w, h, fmt)) => ProbeInfo {
            path: path.to_string(),
            width: w,
            height: h,
            format: fmt.to_string(),
            ok: true,
        },
        Err(_) => ProbeInfo {
            path: path.to_string(),
            width: 0,
            height: 0,
            format: "?".into(),
            ok: false,
        },
    }
}

/// Probe a set of files, returning one entry per path.
pub fn probe_many(paths: &[String]) -> Vec<ProbeInfo> {
    paths.iter().map(|p| probe_one(p)).collect()
}

fn probe_file<R: Read + Seek>(f: &mut R) -> Result<(u32, u32, &'static str), ()> {
    let mut hdr = [0u8; 16];
    f.read_exact(&mut hdr).map_err(|_| ())?;

    if hdr.starts_with(b"\x89PNG\r\n\x1a\n") {
        // IHDR: width/height big-endian u32 at offset 16.
        let mut ihdr = [0u8; 13];
        f.read_exact(&mut ihdr).map_err(|_| ())?;
        let w = u32::from_be_bytes([ihdr[0], ihdr[1], ihdr[2], ihdr[3]]);
        let h = u32::from_be_bytes([ihdr[4], ihdr[5], ihdr[6], ihdr[7]]);
        Ok((w, h, "png"))
    } else if hdr[0] == 0xFF && hdr[1] == 0xD8 {
        // Skip back to SOI start for the JPEG scanner.
        let pos = f.stream_position().map_err(|_| ())?;
        f.seek(SeekFrom::Start(2)).map_err(|_| ())?;
        let r = probe_jpeg(f);
        f.seek(SeekFrom::Start(pos)).map_err(|_| ())?;
        r
    } else if hdr.starts_with(b"RIFF") && hdr[8..12] == *b"WEBP" {
        probe_webp(f)
    } else {
        Err(())
    }
}

fn probe_jpeg<R: Read + Seek>(f: &mut R) -> Result<(u32, u32, &'static str), ()> {
    // Scan segments until SOFn.
    loop {
        let mut b = [0u8; 2];
        f.read_exact(&mut b).map_err(|_| ())?;
        if b[0] != 0xFF {
            return Err(());
        }
        let marker = b[1];
        match marker {
            0xD8 | 0xD9 => continue,
            0xDA => {
                // SOS — dimensions were in an SOFn we missed; fail.
                return Err(());
            }
            0xD0..=0xD7 | 0x01 | 0x00 => continue, // no-length markers
            _ => {
                let mut len = [0u8; 2];
                f.read_exact(&mut len).map_err(|_| ())?;
                let n = u16::from_be_bytes(len) as usize;
                if marker >= 0xC0
                    && marker <= 0xCF
                    && marker != 0xC4
                    && marker != 0xC8
                    && marker != 0xCC
                {
                    // SOF: segment payload = 1 (comp count) + 3 (precision+h+w).
                    let mut sof = [0u8; 5];
                    f.read_exact(&mut sof).map_err(|_| ())?;
                    let h = u16::from_be_bytes([sof[1], sof[2]]) as u32;
                    let w = u16::from_be_bytes([sof[3], sof[4]]) as u32;
                    return Ok((w, h, "jpg"));
                } else {
                    // Non-SOF: seek the payload (n - 2 length bytes).
                    f.seek(SeekFrom::Current((n - 2) as i64)).map_err(|_| ())?;
                }
            }
        }
    }
}

fn probe_webp<R: Read + Seek>(f: &mut R) -> Result<(u32, u32, &'static str), ()> {
    // RIFF size at [4..8), "WEBP" at [8..12).
    let mut riff = [0u8; 16];
    f.read_exact(&mut riff).map_err(|_| ())?;
    if riff[8..12] != *b"WEBP" {
        return Err(());
    }
    match &riff[12..16] {
        b"VP8 " => {
            // Lossy: 4-byte size, then frame start with 14-bit width/height.
            let mut body = [0u8; 12];
            f.read_exact(&mut body).map_err(|_| ())?;
            let w = u16::from_be_bytes([body[6], body[7]]) as u32 & 0x3FFF;
            let h = u16::from_be_bytes([body[8], body[9]]) as u32 & 0x3FFF;
            Ok((w, h, "webp"))
        }
        b"VP8L" => {
            // Lossless: 4 bytes; bits packed as 14-bit w-1, 14-bit h-1.
            let mut body = [0u8; 4];
            f.read_exact(&mut body).map_err(|_| ())?;
            let v = u32::from_be_bytes(body);
            let w = (v & 0x3FFF) + 1;
            let h = ((v >> 14) & 0x3FFF) + 1;
            Ok((w, h, "webp"))
        }
        b"VP8X" => {
            // Extended: dims are 3-byte LE + 1 each, at offsets 4..10.
            let mut body = [0u8; 10];
            f.read_exact(&mut body).map_err(|_| ())?;
            let w = (u32::from_le_bytes([body[4], body[5], body[6], 0]) & 0x001FFFFF) + 1;
            let h = (u32::from_le_bytes([body[7], body[8], body[9], 0]) & 0x001FFFFF) + 1;
            Ok((w, h, "webp"))
        }
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use tempfile::TempDir;

    fn write_png(dir: &std::path::Path, name: &str, w: u32, h: u32) -> std::path::PathBuf {
        let p = dir.join(name);
        RgbaImage::from_pixel(w, h, Rgba([10, 20, 30, 255]))
            .save(&p)
            .unwrap();
        p
    }

    #[test]
    fn probe_png() {
        let d = TempDir::new().unwrap();
        let p = write_png(d.path(), "a.png", 64, 32);
        let info = probe_one(p.to_str().unwrap());
        assert!(info.ok);
        assert_eq!(info.width, 64);
        assert_eq!(info.height, 32);
        assert_eq!(info.format, "png");
    }

    #[test]
    fn probe_jpeg() {
        let d = TempDir::new().unwrap();
        let p = d.path().join("a.jpg");
        let mut img = RgbaImage::from_pixel(128, 40, Rgba([0, 0, 0, 255]));
        for y in 0..40 {
            for x in 0..128 {
                let v = ((x * 3 + y * 5) % 255) as u8;
                img[(x, y)] = Rgba([v, v, v, 255]);
            }
        }
        image::DynamicImage::ImageRgba8(img).save(&p).unwrap();
        let info = probe_one(p.to_str().unwrap());
        assert!(info.ok);
        assert_eq!(info.width, 128);
        assert_eq!(info.height, 40);
        assert_eq!(info.format, "jpg");
    }

    #[test]
    fn probe_missing_file() {
        let info = probe_one("/nonexistent/nope.png");
        assert!(!info.ok);
        assert_eq!(info.width, 0);
    }

    #[test]
    fn probe_many_preserves_order() {
        let d = TempDir::new().unwrap();
        let a = write_png(d.path(), "a.png", 5, 5);
        let b = write_png(d.path(), "b.png", 6, 6);
        let paths = vec![a.to_string_lossy().into(), b.to_string_lossy().into()];
        let infos = probe_many(&paths);
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0].width, 5);
        assert_eq!(infos[1].width, 6);
    }
}
