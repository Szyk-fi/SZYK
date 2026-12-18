//! Reference outputs from the independently compiled, pinned DaisySP C++.
//! Exact fixture command and source provenance: migration/daisy-audio-batch.md.

use super::{
    autowah::{AutoWah, WahControl},
    fade::FadeLaw,
    filters::{DirectFir, SoapFilter},
    formants::{FormantOscillator, VosimOscillator},
    rate_reducer::SampleRateReducer,
};

const SAMPLE: [[u32; 6]; 24] = [
    [
        0x00000000, 0xbf5b31e2, 0x00000000, 0x3d956be0, 0x3f6c3aa7, 0x3e800000,
    ],
    [
        0x3f6c835e, 0xbebb8794, 0x00000000, 0x3defec50, 0xbded861c, 0x3f000000,
    ],
    [
        0xb3bbbd2e, 0xbe3c5524, 0xbc17b427, 0x3d5866b8, 0xbd563cbb, 0xbe000000,
    ],
    [
        0xbf6c8361, 0xbeec8361, 0xbe04bda2, 0xbc796c90, 0x3c76ee09, 0x3ec00000,
    ],
    [
        0xbf3504ef, 0xbf3f72b0, 0xbe2aaaab, 0xbd8e7958, 0x3d8d0c9c, 0x00000000,
    ],
    [
        0x3ec3ef20, 0xbf54057e, 0xbdbda130, 0xbdca23a6, 0x3dc81e2c, 0x00000000,
    ],
    [
        0x3f800000, 0xbf601110, 0x3e17b426, 0xbdcae308, 0x3dc8dba4, 0x00000000,
    ],
    [
        0x3ec3ef10, 0xbf6c8361, 0x3e2aaaaa, 0xbd9920d9, 0x3d9798d7, 0x00000000,
    ],
    [
        0xb3800000, 0xbf5b31e2, 0xbdd55558, 0xbd112fde, 0x3d0fbc30, 0x00000000,
    ],
    [
        0x3f6c835e, 0xbebb8794, 0xbec00000, 0x3be38d20, 0xbbe14698, 0x00000000,
    ],
    [
        0xb3bbbd2e, 0xbe3c5524, 0xbeb684be, 0x3d29ac59, 0xbd27f9fc, 0x00000000,
    ],
    [
        0xbf6c8361, 0xbeec8361, 0xbded097a, 0x3d7825ce, 0xbd75aa8c, 0x00000000,
    ],
    [
        0xbf3504ef, 0xbf3f72b0, 0xbd2aaaac, 0x3d7d8807, 0xbd7afefd, 0x00000000,
    ],
    [
        0x3ec3ef20, 0xbf54057e, 0x3d04bda0, 0x3d4326fe, 0xbd413367, 0x00000000,
    ],
    [
        0x3f800000, 0xbf601110, 0x3e8bda13, 0x3cc1a1da, 0xbcbfb227, 0x00000000,
    ],
    [
        0x3ec3ef10, 0xbf6c8361, 0x3e955555, 0xbb338540, 0x3b31b9ad, 0x00000000,
    ],
    [
        0xb3800000, 0xbf5b31e2, 0x3caaaaa0, 0xbcc968bd, 0x3cc76522, 0x00000000,
    ],
    [
        0x3f6c835e, 0xbebb8794, 0xbe800000, 0xbd181dd9, 0x3d16986e, 0x00000000,
    ],
    [
        0xb3bbbd2e, 0xbe3c5524, 0xbe6d097b, 0xbd1e3dab, 0x3d1ca892, 0x00000000,
    ],
    [
        0xbf6c8361, 0xbeec8361, 0x3c17b430, 0xbcf8543e, 0x3cf5d885, 0x00000000,
    ],
    [
        0xbf3504ef, 0xbf3f72b0, 0x3daaaaaa, 0xbc806fb0, 0x3c7e4dc8, 0x00000000,
    ],
    [
        0x3ec3ef20, 0xbf54057e, 0x3dbda12f, 0x3a3bb120, 0xba39d0a2, 0x00000000,
    ],
    [
        0x3f800000, 0xbf601110, 0x3dfb4261, 0x3c6e39c9, 0xbc6bd7ed, 0x00000000,
    ],
    [
        0x3ec3ef10, 0xbf6c8361, 0x3e000001, 0x3cba3f6c, 0xbcb862a1, 0x00000000,
    ],
];

const FADE: [[u32; 2]; 20] = [
    [0x3f800000, 0x00000000],
    [0x3f400000, 0x3e800000],
    [0x3f000000, 0x3f000000],
    [0x3e800000, 0x3f400000],
    [0x00000000, 0x3f800000],
    [0x3f800000, 0x00000000],
    [0x3f6c835e, 0x3ec3ef16],
    [0x3f3504f3, 0x3f3504f3],
    [0x3ec3ef16, 0x3f6c835e],
    [0x00000000, 0x3f800000],
    [0x3f7fffef, 0x358637bb],
    [0x3f7ffded, 0x3804a2af],
    [0x3f7fbe77, 0x3a83126e],
    [0x3f77e792, 0x3d0186e4],
    [0x00000000, 0x3f800000],
    [0x3f800000, 0x00000000],
    [0x3f700000, 0x3d800000],
    [0x3f400000, 0x3e800000],
    [0x3ee00000, 0x3f100000],
    [0x00000000, 0x3f800000],
];

const WAH: [(usize, u32); 9] = [
    (0, 0x3e666b22),
    (63, 0x3e666be3),
    (127, 0x3e666cb5),
    (255, 0x3e666e80),
    (511, 0x3e6672b0),
    (1023, 0x3e667dad),
    (2047, 0x3e66a21c),
    (2111, 0xbde596da),
    (4095, 0xbde6feae),
];

#[test]
fn pinned_upstream_samples() -> Result<(), &'static str> {
    let mut formant = FormantOscillator::default();
    let mut vosim = VosimOscillator::default();
    let mut reducer = SampleRateReducer::default();
    let mut soap = SoapFilter::new(4000.0 / 48000.0, 1200.0 / 48000.0).ok_or("soap")?;
    let mut history = [0.0; 4];
    let mut fir = DirectFir::new(&[0.25, 0.5, -0.125, 0.375], &mut history).ok_or("fir")?;
    for (i, expected) in SAMPLE.into_iter().enumerate() {
        let input = ((i % 7) as f32 - 3.0) * 0.125;
        let impulse = if i == 0 { 1.0 } else { 0.0 };
        let [bp, br] = soap.tick(impulse);
        let actual = [
            formant.tick(0.125, 0.1875, 0.125).ok_or("formant")?,
            vosim.tick(0.125, 0.1875, 0.0625, 0.25).ok_or("vosim")?,
            reducer.tick(input, 0.375).ok_or("reducer")?,
            bp,
            br,
            fir.tick(impulse),
        ];
        for ((a, e), tol) in actual
            .into_iter()
            .zip(expected)
            .zip([0.0002, 0.0002, 0.000002, 0.0005, 0.0005, 0.000002])
        {
            assert!((a - f32::from_bits(e)).abs() <= tol, "sample {i}: {a}");
        }
    }
    Ok(())
}

#[test]
fn pinned_upstream_crossfade() -> Result<(), &'static str> {
    let mut expected = FADE.into_iter();
    for law in [
        FadeLaw::Linear,
        FadeLaw::ConstantPower,
        FadeLaw::Logarithmic,
        FadeLaw::Quadratic,
    ] {
        for i in 0..=4 {
            let actual = law.gains(i as f32 * 0.25).ok_or("fade")?;
            let reference = expected.next().ok_or("reference")?;
            for (a, e) in actual.into_iter().zip(reference) {
                assert!((a - f32::from_bits(e)).abs() <= 0.0002);
            }
        }
    }
    assert!(expected.next().is_none());
    Ok(())
}

#[test]
fn pinned_upstream_wah_step() -> Result<(), &'static str> {
    let mut wah = AutoWah::new(48000).ok_or("wah")?;
    let control = WahControl::new(0.75, 0.8, 0.6).ok_or("control")?;
    let mut reference = WAH.into_iter().peekable();
    for i in 0..4096 {
        let sample = wah.tick(if i < 2048 { 0.5 } else { -0.25 }, control);
        if reference.peek().is_some_and(|(index, _)| *index == i) {
            let (_, expected) = reference.next().ok_or("reference")?;
            assert!((sample - f32::from_bits(expected)).abs() <= 0.002);
        }
    }
    assert!(reference.next().is_none());
    Ok(())
}
