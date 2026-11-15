//! The one rule for the 4 x 4 pad grid, in one place.
//!
//! `Input::grid` is row-major with row 0 on top: pad 0 is top-left, pad 3 top-right, pad 12 bottom-left, pad 15
//! bottom-right. Anything that runs from low to high (notes, scale degrees, a pitch ladder, bands from low to
//! high, a value that grows) runs the way a keyboard does: **the bottom-left pad is the lowest, then left to
//! right, then upward row by row, the top-right pad the highest.** That position is the pad's *rank*: 0 for
//! bottom-left, 15 for top-right.
//!
//! Every app that turns a pad into a pitch or a value goes through `rank` (or a helper built on it), so there is
//! no second copy of the arithmetic to get wrong; `no_app_does_its_own_pad_arithmetic` fails if one appears.
//!
//! What is deliberately *not* ranked, because its order is a label and not a pitch: step sequencers (step 1 is the
//! top-left pad and the steps run left to right, top to bottom, as on a standard 16-step grid), choice lists
//! (the nth style or preset on the nth pad from the top-left), fixed labelled kits, and spatial maps (a pad is
//! where it sits). `docs/USER_MANUAL.md` says which is which.

/// Pads on the grid.
pub const PADS: usize = 16;

/// The rank of pad `pad` (grid order, row 0 on top): 0 = bottom-left ... 15 = top-right.
#[inline]
pub fn rank(pad: usize) -> usize {
    let pad = pad.min(PADS - 1);
    (3 - pad / 4) * 4 + pad % 4
}

/// The pad (grid order) that has rank `rank`. The flip is its own inverse.
#[inline]
pub fn pad_of(rank: usize) -> usize {
    self::rank(rank)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_runs_from_bottom_left_to_top_right_and_is_its_own_inverse() {
        assert_eq!(rank(12), 0, "bottom-left is the lowest");
        assert_eq!(rank(13), 1);
        assert_eq!(rank(15), 3, "the bottom row is the first four");
        assert_eq!(rank(8), 4, "then upward row by row");
        assert_eq!(rank(3), 15, "top-right is the highest");
        assert_eq!(rank(0), 12, "top-left starts the top row");
        let mut seen = [false; PADS];
        for p in 0..PADS {
            assert_eq!(pad_of(rank(p)), p);
            seen[rank(p)] = true;
        }
        assert!(seen.iter().all(|s| *s), "every rank once");
        for r in 0..PADS - 1 {
            // Within a row the rank rises to the right; up a row it rises by four.
            let (a, b) = (pad_of(r), pad_of(r + 1));
            assert!(if r % 4 == 3 { a / 4 == b / 4 + 1 && b % 4 == 0 } else { a / 4 == b / 4 && b % 4 == a % 4 + 1 }, "rank {r} -> {}", r + 1);
        }
    }

    /// Every `.rs` file under `src`, with its path relative to it.
    fn sources(dir: &std::path::Path, out: &mut Vec<(String, String)>, base: &std::path::Path) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                sources(&p, out, base);
            } else if p.extension().is_some_and(|x| x == "rs") {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), text));
                }
            }
        }
    }

    /// A line that turns a pad index into its place from the bottom by hand: `3 - pad / 4`, `3 - row`.
    fn does_its_own_flip(line: &str) -> bool {
        let code = line.split("//").next().unwrap_or("");
        // Text inside quotes is not arithmetic ("C3 - D3" in a test pattern).
        let code: String = {
            let mut inside = false;
            code.chars().map(|c| if c == '"' { inside = !inside; ' ' } else if inside { ' ' } else { c }).collect()
        };
        let code = code.as_str();
        let bytes = code.as_bytes();
        let mut from = 0;
        let mut flips = false;
        while let Some(at) = code[from..].find("3 - ") {
            let i = from + at;
            let prev = if i == 0 { b' ' } else { bytes[i - 1] };
            // `1.3 - x` and `13 - x` are arithmetic, not a row flip.
            if !(prev.is_ascii_digit() || prev == b'.' || prev == b'_') {
                flips = true;
            }
            from = i + 4;
        }
        flips && (code.contains("/ 4") || code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|t| t == "row" || t == "r"))
    }

    /// Files whose geometry is not the 4 x 4 pad grid's rank (a 3-wide key block), reviewed by hand.
    const OWN_GEOMETRY: &[&str] = &["apps/loom/mod.rs", "apps/cairn/views.rs"];

    #[test]
    fn no_app_does_its_own_pad_arithmetic() {
        let src = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        let mut files = Vec::new();
        sources(src, &mut files, src);
        assert!(files.len() > 100, "found {} source files", files.len());
        let mut bad = Vec::new();
        for (name, text) in &files {
            if name == "pad_order.rs" || OWN_GEOMETRY.contains(&name.as_str()) {
                continue;
            }
            for (n, line) in text.lines().enumerate() {
                if does_its_own_flip(line) {
                    bad.push(format!("{name}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        assert!(bad.is_empty(), "pad order is worked out by hand here; use crate::pad_order::rank:\n{}", bad.join("\n"));
    }

    #[test]
    fn the_scan_sees_a_hand_made_flip_and_leaves_ordinary_arithmetic_alone() {
        assert!(does_its_own_flip("let r = (3 - pad / 4) * 4 + pad % 4;"));
        assert!(does_its_own_flip("let note = base + (3 - row) * 4 + col;"));
        assert!(!does_its_own_flip("self.env += (1.3 - self.env) * b.ca;"));
        assert!(!does_its_own_flip("let x = (13 - span) / 2;"));
        assert!(!does_its_own_flip("let r = crate::pad_order::rank(pad); // (3 - pad / 4) in words"));
    }
}
