//! ZIP safety guards (FR-03): zip-slip + zip-bomb detection.
//!
//! Pure, streaming: only reads ZIP central-directory metadata, never
//! decompresses entry bodies. Limits (per PRD §FR-03):
//! - entry count ≤ 2000
//! - total decompressed size ≤ 2 GB
//! - no `..` path components, no absolute paths, no `__MACOSX`

use std::path::{Component, PathBuf};

use thiserror::Error;

/// Maximum number of entries in one archive (PRD FR-03).
pub const MAX_ENTRIES: u64 = 2000;
/// Maximum total decompressed size, bytes (PRD FR-03: 2 GB).
pub const MAX_TOTAL_DECOMPRESSED: u64 = 2 * 1024 * 1024 * 1024;

/// An archive entry as listed by the ZIP central directory.
#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub is_directory: bool,
    /// Decompressed size in bytes; `None` when the central directory has no
    /// size (e.g. data descriptor) — treated conservatively as unknown.
    pub uncompressed_size: Option<u64>,
}

/// Guarded, validated view of an archive.
#[derive(Debug)]
pub struct GuardedArchive {
    /// Accepted image-ish entries, already stripped of leading directories
    /// and `__MACOSX` metadata, ready for streaming extraction in order.
    pub entries: Vec<ZipEntry>,
    /// Entries skipped by policy (non-image, `__MACOSX`, etc.).
    pub skipped: Vec<ZipEntry>,
}

#[derive(Debug, Error, PartialEq)]
pub enum GuardError {
    #[error("path traversal entry (zip-slip): {0}")]
    ZipSlip(String),
    #[error("archive has {0} entries, exceeds limit of {1}")]
    TooManyEntries(u64, u64),
    #[error("total decompressed size exceeds {0} bytes (2 GB limit)")]
    DecompressedLimitExceeded(u64),
}

/// Whether `name` is a path we want to extract at all.
///
/// Accepts common comic image extensions; everything else (including
/// `__MACOSX`, `.DS_Store`, `mimetype`, `ComicInfo.xml`, ...) lands in
/// `skipped` — not an error.
pub fn is_image_entry(name: &str) -> bool {
    if name.to_ascii_lowercase().contains("__macosx") || name.eq_ignore_ascii_case(".ds_store") {
        return false;
    }
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "bmp"
    )
}

/// Validate a flat list of entries against the PRD guards.
///
/// Returns a [`GuardedArchive`] with accepted entries ordered as in the
/// archive, plus skipped ones. Any hard violation (zip-slip, count/size
/// limit) is an error.
pub fn guard(entries: impl IntoIterator<Item = ZipEntry>) -> Result<GuardedArchive, GuardError> {
    let entries: Vec<ZipEntry> = entries.into_iter().collect();

    let total: u64 = entries
        .iter()
        .map(|e| e.uncompressed_size.unwrap_or(0))
        .sum();
    if total > MAX_TOTAL_DECOMPRESSED {
        return Err(GuardError::DecompressedLimitExceeded(total));
    }
    if (entries.len() as u64) > MAX_ENTRIES {
        return Err(GuardError::TooManyEntries(
            entries.len() as u64,
            MAX_ENTRIES,
        ));
    }

    let mut out = GuardedArchive {
        entries: Vec::new(),
        skipped: Vec::new(),
    };
    for e in entries {
        let cleaned = clean_name(&e.name)?;
        match cleaned {
            Some(path) => {
                if is_image_entry(&path) {
                    out.entries.push(ZipEntry {
                        name: path,
                        is_directory: e.is_directory,
                        uncompressed_size: e.uncompressed_size,
                    });
                } else {
                    out.skipped.push(e);
                }
            }
            None => out.skipped.push(e),
        }
    }
    Ok(out)
}

/// Normalize an archive member path: reject traversal/absolute paths,
/// strip `__MACOSX` and leading `/`, collapse `.` components.
///
/// Returns `None` for entries we should ignore (e.g. `__MACOSX`), and
/// `Err(ZipSlip)` for dangerous paths.
fn clean_name(name: &str) -> Result<Option<String>, GuardError> {
    let path = PathBuf::from(name);
    if path.is_absolute() {
        return Err(GuardError::ZipSlip(name.to_string()));
    }
    for comp in path.components() {
        match comp {
            Component::ParentDir => return Err(GuardError::ZipSlip(name.to_string())),
            _ => {}
        }
    }
    if path.components().any(|c| {
        c.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("__macosx")
    }) {
        return Ok(None);
    }
    // Rebuild without leading `./` or `/`.
    let normalized: String = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/");
    Ok(Some(normalized))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, size: u64) -> ZipEntry {
        ZipEntry {
            name: name.to_string(),
            is_directory: false,
            uncompressed_size: Some(size),
        }
    }

    #[test]
    fn accepts_clean_entries() {
        let g = guard([
            entry("pages/01.jpg", 100_000),
            entry("pages/02.png", 200_000),
            entry("ComicInfo.xml", 500),
        ])
        .unwrap();
        assert_eq!(
            g.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>(),
            vec!["pages/01.jpg", "pages/02.png"]
        );
        assert_eq!(g.skipped.len(), 1);
    }

    #[test]
    fn rejects_zip_slip() {
        let g = guard([entry("../evil.jpg", 1000)]);
        match g {
            Err(GuardError::ZipSlip(_)) => {}
            other => panic!("expected ZipSlip, got {other:?}"),
        }
    }

    #[test]
    fn rejects_absolute_paths() {
        let g = guard([entry("/etc/passwd.jpg", 1000)]);
        assert!(matches!(g, Err(GuardError::ZipSlip(_))));
    }

    #[test]
    fn entry_count_limit() {
        let entries = (0..(MAX_ENTRIES + 1))
            .map(|i| entry(&format!("{i:04}.jpg"), 10))
            .collect::<Vec<_>>();
        match guard(entries) {
            Err(GuardError::TooManyEntries(n, lim)) => {
                assert_eq!(n, MAX_ENTRIES + 1);
                assert_eq!(lim, MAX_ENTRIES);
            }
            other => panic!("expected TooManyEntries, got {other:?}"),
        }
    }

    #[test]
    fn decompressed_size_limit() {
        let big = MAX_TOTAL_DECOMPRESSED / 4 + 1;
        let entries = vec![
            entry("a.jpg", big),
            entry("b.jpg", big),
            entry("c.jpg", big),
            entry("d.jpg", big),
            entry("e.jpg", 1),
        ];
        assert!(matches!(
            guard(entries),
            Err(GuardError::DecompressedLimitExceeded(_))
        ));
    }

    #[test]
    fn macosx_is_skipped_not_erred() {
        let g = guard([
            entry("__MACOSX/.DS_Store", 100),
            entry("__MACOSX/pages/01.jpg", 100),
            entry("pages/01.jpg", 100),
        ])
        .unwrap();
        assert_eq!(g.entries.len(), 1);
        assert_eq!(g.skipped.len(), 2);
    }
}
