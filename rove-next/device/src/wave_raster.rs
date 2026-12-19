//! The DJ waveforms drawn into pixels on the UI side. A pixel image costs
//! the renderer one blit a frame; the same waveform as vector paths (1,200
//! points rebuilt, parsed and tessellated 30 times a second per deck) cost
//! most of a CPU core while two decks played.

/// RGBA colours, the same as the screen's `Bands` global.
pub const LOW: [u8; 4] = [255, 106, 26, 255];
pub const MID: [u8; 4] = [255, 196, 120, 255];
pub const HIGH: [u8; 4] = [168, 226, 255, 255];
const BEAT: [u8; 4] = [236, 238, 241, 90];
/// How tall each band draws, of the half-height: the kick's body under
/// the mids under the hats.
const SCALE: [f32; 3] = [1.0, 0.7, 0.42];

/// A line across the waveform: x in 0..1, colour, width in pixels.
pub struct Line {
    pub x: f32,
    pub color: [u8; 4],
    pub width: usize,
}

pub fn beat_lines(lines: &[(f32, bool)], bar: [u8; 4]) -> Vec<Line> {
    lines
        .iter()
        .map(|&(x, is_bar)| Line {
            x,
            color: if is_bar { bar } else { BEAT },
            width: if is_bar { 3 } else { 1 },
        })
        .collect()
}

fn blend(dst: &mut [u8; 4], src: [u8; 4]) {
    let a = u16::from(src[3]);
    for c in 0..3 {
        dst[c] = ((u16::from(src[c]) * a + u16::from(dst[c]) * (255 - a)) / 255) as u8;
    }
    dst[3] = 255;
}

/// The three bands mirrored about the middle, `width` x `height` pixels,
/// black behind, with `lines` on top. Values are 0..1, any count: each
/// column reads between the two nearest.
pub fn draw(bands: &[Vec<f32>; 3], width: usize, height: usize, lines: &[Line]) -> Vec<[u8; 4]> {
    let mut px = vec![[0u8, 0, 0, 255]; width * height];
    if width == 0 || height == 0 {
        return px;
    }
    let mid = height as f32 / 2.0;
    for (band, (values, color)) in bands.iter().zip([LOW, MID, HIGH]).enumerate() {
        if values.is_empty() {
            continue;
        }
        let last = (values.len() - 1) as f32;
        for x in 0..width {
            let at = x as f32 / (width.max(2) - 1) as f32 * last;
            let i = at.floor() as usize;
            let t = at - i as f32;
            let v = values[i] * (1.0 - t) + values[(i + 1).min(values.len() - 1)] * t;
            let half = (v.clamp(0.0, 1.0) * SCALE[band] * (mid - 1.0)).round() as usize;
            if half == 0 {
                continue;
            }
            let top = (mid as usize).saturating_sub(half);
            let bottom = (mid as usize + half).min(height - 1);
            for y in top..=bottom {
                px[y * width + x] = color;
            }
        }
    }
    for line in lines {
        if !(0.0..=1.0).contains(&line.x) {
            continue;
        }
        let x0 = (line.x * (width - 1) as f32).round() as usize;
        for x in x0.saturating_sub(line.width / 2)..(x0 + line.width.div_ceil(2)).min(width) {
            for y in 0..height {
                blend(&mut px[y * width + x], line.color);
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_stack_from_the_middle_and_lines_cross_them() {
        let bands = [vec![1.0; 4], vec![0.5; 4], vec![0.0; 4]];
        let px = draw(
            &bands,
            10,
            21,
            &[Line {
                x: 0.0,
                color: [255, 0, 0, 255],
                width: 1,
            }],
        );
        // Middle row: mid over low. Top row: low only (full height).
        assert_eq!(px[10 * 10 + 5], MID);
        assert_eq!(px[10 + 5], LOW);
        // Silence above the low band's top: none here, it fills the column.
        assert_eq!(px[10 * 10], [255, 0, 0, 255]);
        let quiet = draw(&[vec![0.0; 2], vec![], vec![]], 4, 9, &[]);
        assert_eq!(quiet[0], [0, 0, 0, 255]);
        assert_eq!(quiet[4 * 4 + 1], [0, 0, 0, 255], "silence draws nothing");
    }
}
