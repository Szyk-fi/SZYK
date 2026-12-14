//! Original ROVE starter patch designs. No third-party preset data.
//! These are parameter recipes, not acoustically validated factory sounds.
use super::{unpack, Error, Patch, PACKED_BYTES};

#[derive(Clone, Copy)]
struct Recipe {
    name: [u8; 10],
    algorithm: u8,
    feedback: u8,
    rates: [u8; 4],
    levels: [u8; 4],
    output: [u8; 6],
    ratio: [u8; 6],
    fine: [u8; 6],
    lfo: [u8; 4],
}

const RECIPES: [Recipe; 8] = [
    Recipe {
        name: *b"GLASS KEYS",
        algorithm: 4,
        feedback: 2,
        rates: [99, 65, 42, 55],
        levels: [99, 76, 57, 0],
        output: [79, 91, 67, 83, 56, 76],
        ratio: [3, 1, 7, 1, 11, 2],
        fine: [0; 6],
        lfo: [25, 30, 0, 0],
    },
    Recipe {
        name: *b"DEEP CORE ",
        algorithm: 0,
        feedback: 5,
        rates: [99, 77, 58, 68],
        levels: [99, 83, 72, 0],
        output: [65, 55, 74, 94, 40, 90],
        ratio: [1, 1, 2, 1, 1, 0],
        fine: [0; 6],
        lfo: [15, 0, 0, 0],
    },
    Recipe {
        name: *b"VELVET PAD",
        algorithm: 20,
        feedback: 1,
        rates: [42, 45, 28, 35],
        levels: [99, 88, 85, 0],
        output: [58, 86, 79, 55, 84, 79],
        ratio: [2, 1, 1, 3, 2, 1],
        fine: [2, 0, 1, 0, 0, 2],
        lfo: [28, 60, 7, 12],
    },
    Recipe {
        name: *b"ALLOY BELL",
        algorithm: 4,
        feedback: 3,
        rates: [99, 60, 45, 35],
        levels: [99, 66, 24, 0],
        output: [87, 90, 72, 82, 64, 77],
        ratio: [5, 1, 11, 2, 17, 3],
        fine: [13, 0, 7, 0, 11, 0],
        lfo: [0, 0, 0, 0],
    },
    Recipe {
        name: *b"SINE STACK",
        algorithm: 31,
        feedback: 0,
        rates: [85, 70, 50, 56],
        levels: [99, 92, 82, 0],
        output: [91, 78, 70, 62, 53, 45],
        ratio: [1, 2, 3, 4, 5, 6],
        fine: [0; 6],
        lfo: [20, 40, 2, 0],
    },
    Recipe {
        name: *b"ION LEAD  ",
        algorithm: 15,
        feedback: 4,
        rates: [95, 78, 55, 72],
        levels: [99, 93, 88, 0],
        output: [75, 65, 65, 58, 72, 94],
        ratio: [2, 1, 3, 1, 2, 1],
        fine: [0, 0, 1, 0, 0, 0],
        lfo: [40, 55, 14, 0],
    },
    Recipe {
        name: *b"PLUCK WIRE",
        algorithm: 7,
        feedback: 2,
        rates: [99, 81, 69, 76],
        levels: [99, 65, 12, 0],
        output: [72, 60, 80, 90, 57, 82],
        ratio: [4, 2, 7, 1, 5, 2],
        fine: [0; 6],
        lfo: [10, 0, 0, 0],
    },
    Recipe {
        name: *b"ORBITAL   ",
        algorithm: 21,
        feedback: 2,
        rates: [52, 48, 34, 30],
        levels: [99, 82, 69, 0],
        output: [60, 80, 74, 68, 64, 78],
        ratio: [3, 1, 2, 4, 5, 1],
        fine: [1, 0, 3, 0, 7, 2],
        lfo: [32, 45, 9, 20],
    },
];

pub const COUNT: usize = RECIPES.len();

pub fn patch(index: usize) -> Result<Patch, Error> {
    let r = RECIPES.get(index).ok_or(Error::Parameter)?;
    let mut bytes = [0; PACKED_BYTES];
    let (ops, global) = bytes.split_at_mut(102);
    for (((op, &level), &ratio), &fine) in ops
        .as_chunks_mut::<17>()
        .0
        .iter_mut()
        .zip(&r.output)
        .zip(&r.ratio)
        .zip(&r.fine)
    {
        let [a, b, c, d] = r.rates;
        let [e, f, g, h] = r.levels;
        *op = [
            a,
            b,
            c,
            d,
            e,
            f,
            g,
            h,
            48,
            0,
            0,
            0,
            56,
            14,
            level,
            ratio << 1,
            fine,
        ];
    }
    let [speed, delay, pmd, amd] = r.lfo;
    let [n0, n1, n2, n3, n4, n5, n6, n7, n8, n9] = r.name;
    global.copy_from_slice(&[
        99,
        99,
        99,
        99,
        50,
        50,
        50,
        50,
        r.algorithm,
        r.feedback | 8,
        speed,
        delay,
        pmd,
        amd,
        (3 << 4) | (4 << 1) | 1,
        24,
        n0,
        n1,
        n2,
        n3,
        n4,
        n5,
        n6,
        n7,
        n8,
        n9,
    ]);
    unpack(&bytes)
}
