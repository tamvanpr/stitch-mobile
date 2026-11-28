//! Streaming ZIP/CBZ extraction with PRD FR-03 guards.
//!
//! Central-directory metadata is validated with `zipguard` before any
//! entry body is decompressed. Entries are written under a flat, generated
//! name so no archive path can escape the destination directory.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use zip::ZipArchive;

use crate::zipguard::{self, ZipEntry};

/// What was extracted from an archive.
#[derive(Debug, Default)]
pub struct ExtractionReport {
    /// Absolute paths of accepted image files, in archive order.
    pub extracted: Vec<String>,
    /// Number of skipped entries (non-image / `__MACOSX`).
    pub skipped: usize,
}

/// Extract image entries from `archive` into `out_dir`.
pub fn extract_images(archive: &str, out_dir: &str) -> Result<ExtractionReport, String> {
    let file = File::open(archive).map_err(|e| format!("open archive: {e}"))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("open zip: {e}"))?;

    // 1. Validate metadata only — no bodies decompressed yet.
    let mut index_by_name: HashMap<String, usize> = HashMap::new();
    let mut listed: Vec<ZipEntry> = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let z = zip.by_index(i).map_err(|e| format!("zip entry {i}: {e}"))?;
        let name = z.name().to_owned();
        index_by_name.insert(name.clone(), i);
        listed.push(ZipEntry {
            name,
            is_directory: z.is_dir(),
            uncompressed_size: Some(z.size()),
        });
    }
    let guarded = zipguard::guard(listed).map_err(|e| e.to_string())?;

    fs::create_dir_all(out_dir).map_err(|e| format!("create out dir: {e}"))?;
    let mut report = ExtractionReport {
        skipped: guarded.skipped.len(),
        ..Default::default()
    };
    let mut total_written = 0u64;

    // 2. Stream accepted entries under generated flat names.
    for (i, entry) in guarded.entries.iter().enumerate() {
        let idx = *index_by_name
            .get(&entry.name)
            .ok_or_else(|| format!("entry disappeared: {}", entry.name))?;
        let base = Path::new(&entry.name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("page");
        let safe_base: String = base
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dest = Path::new(out_dir).join(format!("z_{i:04}_{safe_base}"));
        let src = zip
            .by_index(idx)
            .map_err(|e| format!("zip entry {idx}: {e}"))?;
        let declared = entry.uncompressed_size.unwrap_or(0);
        let mut out = File::create(&dest).map_err(|e| format!("create output: {e}"))?;
        let written = io::copy(&mut src.take(declared.saturating_add(1)), &mut out)
            .map_err(|e| format!("extract {}: {e}", entry.name))?;
        if written > declared {
            return Err(format!("zip bomb: {} exceeded declared size", entry.name));
        }
        total_written = total_written.saturating_add(written);
        if total_written > zipguard::MAX_TOTAL_DECOMPRESSED {
            return Err("total extraction exceeds 2 GB".into());
        }
        report.extracted.push(dest.to_string_lossy().into_owned());
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgba, RgbaImage};
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = File::create(path).unwrap();
        let mut w = ZipWriter::new(f);
        for (name, data) in entries {
            w.start_file(*name, SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    fn png_bytes() -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255])))
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
        cursor.into_inner()
    }

    #[test]
    fn extracts_images_and_skips_junk() {
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("a.cbz");
        let png = png_bytes();
        make_zip(
            &archive,
            &[
                ("pages/01.png", &png),
                ("__MACOSX/pages/02.png", &png),
                ("ComicInfo.xml", b"meta"),
            ],
        );
        let out = dir.path().join("out");
        let report = extract_images(archive.to_str().unwrap(), out.to_str().unwrap()).unwrap();
        assert_eq!(report.extracted.len(), 1);
        assert_eq!(report.skipped, 2);
        assert!(image::open(&report.extracted[0]).is_ok());
    }

    #[test]
    fn rejects_zip_slip() {
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("evil.zip");
        let png = png_bytes();
        make_zip(&archive, &[("../evil.png", &png)]);
        let out = dir.path().join("out");
        let err = extract_images(archive.to_str().unwrap(), out.to_str().unwrap()).unwrap_err();
        assert!(err.contains("traversal"), "unexpected error: {err}");
    }
}
