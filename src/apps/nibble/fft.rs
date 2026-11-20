//! A small radix-2 FFT for the SPECTRUM view (it runs on the screen thread, never in the audio callback).

pub const N: usize = 1024;

/// Magnitudes (0..N/2) of a Hann-windowed block, scaled so a full-scale sine reads about 1.
pub fn magnitudes(x: &[f32]) -> Vec<f32> {
    assert!(x.len() >= N);
    let mut re = vec![0.0f32; N];
    let mut im = vec![0.0f32; N];
    for i in 0..N {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos();
        re[i] = x[i] * w;
    }
    // bit-reversal
    let mut j = 0usize;
    for i in 1..N {
        let mut bit = N >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= N {
        let ang = -std::f32::consts::TAU / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..N).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
    (0..N / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() * 4.0 / N as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_peaks_in_its_bin_at_about_full_scale() {
        let k = 64usize;
        let x: Vec<f32> = (0..N).map(|i| (std::f32::consts::TAU * k as f32 * i as f32 / N as f32).sin()).collect();
        let m = magnitudes(&x);
        let peak = (0..m.len()).max_by(|a, b| m[*a].partial_cmp(&m[*b]).unwrap()).unwrap();
        assert_eq!(peak, k);
        assert!((m[k] - 1.0).abs() < 0.1, "{}", m[k]);
        assert!(m[200] < 0.01);
    }
}
