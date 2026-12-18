//! What each module draws from its real signal: a steady waveform for a
//! sound, a spectrum with the cutoff for a filter. Computed on the render
//! worker when a snapshot is taken, from the host's recorded output.
use rove_runtime::app_host::{Host, Id, WAVE};
use rove_sdk::TARGET;

/// Points in a drawn waveform.
pub const WAVE_POINTS: usize = 96;
/// Log-spaced spectrum bands, 30 Hz to 16 kHz.
pub const BANDS: usize = 48;
pub const LOW_HZ: f32 = 30.0;
pub const HIGH_HZ: f32 = 16_000.0;
/// The spectrum's floor: quieter than this draws as nothing.
const FLOOR_DB: f32 = -72.0;

/// Half the recorded output, starting at a rising zero crossing so a held note stands still instead of scrolling (what a
/// hardware scope's trigger does). Silence gives a flat line.
pub fn wave(host: &Host, id: Id) -> Vec<f32> {
    let Some(samples) = host.wave(id) else {
        return Vec::new();
    };
    let samples: Vec<f32> = samples.collect();
    let span = WAVE / 2;
    // Search the older half for the latest rising edge, so the shown
    // window (span samples from it) always fits.
    // A wave can cross zero upward several times a period; the steepest
    // crossing is the same point of every period, so the picture holds
    // still. Of near-equal steepest ones, the newest wins.
    let start = (1..WAVE - span)
        .filter(|&i| samples[i - 1] < 0.0 && samples[i] >= 0.0)
        .fold(None::<(usize, f32)>, |best, i| {
            let slope = samples[i] - samples[i - 1];
            match best {
                Some((_, s)) if s > slope * 1.05 => best,
                _ => Some((i, slope)),
            }
        })
        .map_or(WAVE - span, |(i, _)| i);
    let window = &samples[start..start + span];
    // Auto-gain, as a scope's auto-set does: the shape is the point, the
    // level has its own meter. Near-silence stays flat instead of
    // magnifying noise.
    let top = window.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let gain = if top > 1e-3 { 0.9 / top } else { 1.0 };
    let step = span as f32 / WAVE_POINTS as f32;
    (0..WAVE_POINTS)
        .map(|p| {
            // Peak-preserving decimation: the largest swing in each slice,
            // so a bright waveform keeps its edges.
            let a = (p as f32 * step) as usize;
            let b = (((p + 1) as f32 * step) as usize).clamp(a + 1, span);
            (window[a..b]
                .iter()
                .copied()
                .fold(0.0f32, |m, s| if s.abs() > m.abs() { s } else { m })
                * gain)
                .clamp(-1.0, 1.0)
        })
        .collect()
}

/// Where a frequency sits on the spectrum's log axis, 0..1.
pub fn position(hz: f32) -> f32 {
    ((hz.max(1.0).ln() - LOW_HZ.ln()) / (HIGH_HZ.ln() - LOW_HZ.ln())).clamp(0.0, 1.0)
}

/// The output's spectrum, BANDS log bands, each 0 (floor) to 1 (0 dBFS):
/// a Hann-windowed 1024-point FFT of the recorded output, so it shows what
/// the filter is really doing to the sound.
pub fn spectrum(host: &Host, id: Id) -> Vec<f32> {
    let Some(samples) = host.wave(id) else {
        return Vec::new();
    };
    let mut re: Vec<f32> = samples
        .enumerate()
        .map(|(i, s)| {
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (WAVE - 1) as f32).cos();
            s * w
        })
        .collect();
    let mut im = vec![0.0f32; WAVE];
    fft(&mut re, &mut im);
    let bin_hz = TARGET.sample_rate as f32 / WAVE as f32;
    // A full-scale sine through a Hann window peaks at N/4 in magnitude.
    let full = WAVE as f32 / 4.0;
    (0..BANDS)
        .map(|b| {
            let lo = LOW_HZ * (HIGH_HZ / LOW_HZ).powf(b as f32 / BANDS as f32);
            let hi = LOW_HZ * (HIGH_HZ / LOW_HZ).powf((b + 1) as f32 / BANDS as f32);
            let (a, z) = (
                (lo / bin_hz) as usize,
                ((hi / bin_hz).ceil() as usize).max(1),
            );
            let peak = (a.max(1)..=z.min(WAVE / 2 - 1))
                .map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt())
                .fold(0.0f32, f32::max);
            let db = 20.0 * (peak / full).max(1e-9).log10();
            ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0)
        })
        .collect()
}

/// In-place iterative radix-2 FFT; `re.len()` must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (angle * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// A filter's cutoff in Hz right now (modulation included), when the app
/// has a control called cutoff measured in Hz.
pub fn cutoff_hz(host: &Host, id: Id) -> Option<f32> {
    let state = host.state(id)?;
    let control = state
        .descriptor()
        .controls
        .iter()
        .find(|c| c.parameter.id.contains("cutoff") && c.parameter.unit == "Hz")?;
    let key = control.parameter.id;
    let view = rove_runtime::launcher_view::controls(state)
        .into_iter()
        .find(|c| c.id == key)?;
    let live = crate::view::live(host, id, key, view.normalized).unwrap_or(view.normalized);
    control.parameter.from_normalized(live).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fft_finds_a_sine_in_its_bin() {
        let n = 64;
        let mut re: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * 5.0 * i as f32 / n as f32).sin())
            .collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let mag: Vec<f32> = (0..n / 2).map(|k| re[k].hypot(im[k])).collect();
        let top = (0..n / 2).max_by(|&a, &b| mag[a].total_cmp(&mag[b]));
        assert_eq!(top, Some(5));
        assert!((mag[5] - n as f32 / 2.0).abs() < 1e-3);
    }

    #[test]
    fn the_log_axis_spans_the_bands() {
        assert_eq!(position(LOW_HZ), 0.0);
        assert!((position(HIGH_HZ) - 1.0).abs() < 1e-6);
        let mid = position((LOW_HZ * HIGH_HZ).sqrt());
        assert!((mid - 0.5).abs() < 1e-4);
    }
}
