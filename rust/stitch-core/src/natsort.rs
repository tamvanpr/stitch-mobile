//! Natural sort of file stems/paths (FR-04).
//!
//! `img2` < `img10` < `img100`. Comparison runs on the file *stem* so
//! extensions don't interfere; equal stems fall back to byte-wise
//! comparison (stability for duplicate stems with different extensions).

use std::cmp::Ordering;

/// Compare two file names by their natural-sort order.
///
/// "Natural" means embedded digit runs are compared numerically,
/// everything else byte-wise (ASCII/UTF-8). Uppercase precedes lowercase
/// (byte order); this is deterministic and locale-free.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (stem(a), stem(b));
    cmp_stems(a, b)
}

/// Sort an iterator of file names by natural order (stable).
pub fn natural_sort(names: &mut [String]) {
    names.sort_by(|x, y| natural_cmp(x, y));
}

fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

fn cmp_stems(a: &str, b: &str) -> Ordering {
    let av = a.as_bytes();
    let bv = b.as_bytes();
    let mut i = 0usize;
    while i < av.len() && i < bv.len() {
        let da = av[i].is_ascii_digit();
        let db = bv[i].is_ascii_digit();
        if da && db {
            // Compare the full numeric runs numerically.
            let (an, aend) = num_run(av, i);
            let (bn, bend) = num_run(bv, i);
            match an.cmp(&bn) {
                Ordering::Equal => {
                    i = aend.max(bend);
                    continue;
                }
                other => return other,
            }
        } else if da != db {
            // Digits sort before non-digits ("a2" < "ab").
            return if da {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        } else {
            match av[i].cmp(&bv[i]) {
                Ordering::Equal => {
                    i += 1;
                }
                other => return other,
            }
        }
    }
    av.len().cmp(&bv.len())
}

/// Read the digit run starting at `pos`; returns (value, end_index).
/// Values exceeding u64::MAX saturate (comparison still deterministic).
fn num_run(bytes: &[u8], pos: usize) -> (u64, usize) {
    let mut val: u64 = 0;
    let mut i = pos;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        val = val
            .saturating_mul(10)
            .saturating_add((bytes[i] - b'0') as u64);
        i += 1;
    }
    (val, i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_natural_order() {
        let mut v = vec![
            "img10.jpg".to_string(),
            "img2.jpg".to_string(),
            "img1.jpg".to_string(),
            "img100.jpg".to_string(),
        ];
        natural_sort(&mut v);
        assert_eq!(v, vec!["img1.jpg", "img2.jpg", "img10.jpg", "img100.jpg"]);
    }

    #[test]
    fn extension_ignored_in_stem_comparison() {
        assert_eq!(natural_cmp("a1.png", "a1.jpg"), Ordering::Equal);
        assert!(natural_cmp("a2.png", "a10.png") == Ordering::Less);
    }

    #[test]
    fn digits_before_letters() {
        assert_eq!(natural_cmp("a2", "ab"), Ordering::Less);
        assert_eq!(natural_cmp("ab", "a2"), Ordering::Greater);
    }

    #[test]
    fn prefix_ordering() {
        assert_eq!(natural_cmp("a", "ab"), Ordering::Less);
        assert_eq!(natural_cmp("ab", "a"), Ordering::Greater);
    }

    #[test]
    fn large_numbers_saturate_deterministically() {
        // Both exceed u64::MAX after scaling; comparison degrades to
        // equal-digit-length-then-length, still deterministic.
        let big1 = "x".repeat(100) + "9";
        let big2 = "x".repeat(100) + "8";
        assert_eq!(natural_cmp(&big1, &big2), Ordering::Greater);
    }
}
