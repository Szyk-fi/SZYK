use rove_audio::program::{Error, Program, MAX_BYTES, MAX_INSTRUCTIONS};
use rove_sdk::{Processor, TARGET};

const GAIN: &str = "ROVE-DSP 1\nparam 2 0\nmul 0 0 2\nmul 1 1 2\nout 0 1\n";
const MEMORY: &str = include_str!("../../../app-maker/examples/stereo_memory.rovedsp");

#[test]
fn executable_programs_run_independently_and_partition_equivalently() {
    let program = Program::decode(GAIN).expect("program");
    let mut a = program.instantiate();
    let mut b = program.instantiate();
    a.prepare(TARGET).expect("prepare");
    b.prepare(TARGET).expect("prepare");
    assert!(a.set_parameter(0, 0.25));
    assert!(!a.set_parameter(0, f32::NAN));
    assert!(!a.set_parameter(4, 1.0));
    let (mut l, mut r) = ([0.8; 128], [-0.8; 128]);
    a.process(&mut l, &mut r);
    assert_eq!(l, [0.2; 128]);
    assert_eq!(r, [-0.2; 128]);
    l.fill(0.8);
    r.fill(-0.8);
    b.process(&mut l, &mut r);
    assert_eq!(l, [0.4; 128]);
    assert_eq!(r, [-0.4; 128]);

    let program = Program::decode(MEMORY).expect("memory");
    let mut a = program.instantiate();
    let mut b = program.instantiate();
    a.prepare(TARGET).expect("prepare");
    b.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.25; 128], [-0.5; 128]);
    let (mut l2, mut r2) = (l, r);
    a.process(&mut l, &mut r);
    for (l, r) in l2.chunks_mut(7).zip(r2.chunks_mut(7)) {
        b.process(l, r);
    }
    assert_eq!((l, r), (l2, r2));
    assert_eq!(l[0], 0.125);
    assert_eq!(r[0], -0.25);
    assert!((l[127] - 0.25).abs() < 1e-6);
    assert!((r[127] + 0.5).abs() < 1e-6);
    b.prepare(TARGET).expect("reset");
    l2.fill(0.25);
    r2.fill(-0.5);
    b.process(&mut l2, &mut r2);
    assert_eq!((l, r), (l2, r2));
}

#[test]
fn executable_program_rejects_unbounded_or_unsupported_operations() {
    for instruction in [
        "jump 0",
        "call host",
        "const 8 0",
        "const -1 0",
        "const 0 NaN",
        "const 0 17",
        "load 0 4",
        "store 4 0",
        "param 0 4",
        "mul 0 0 8",
        "copy 0 +1",
        "div 0 0 1",
        "out 0 8",
    ] {
        let text = format!("ROVE-DSP 1\n{instruction}\nout 0 1\n");
        assert!(Program::decode(&text).is_err(), "{instruction}");
    }
    assert!(Program::decode("ROVE-DSP 2\ncopy 0 1\nout 0 1\n").is_err());
    assert!(Program::decode("ROVE-DSP 1\ncopy 0 1\n").is_err());
    assert!(Program::decode("ROVE-DSP 1\nout 0 1\n").is_err());
    assert!(Program::decode("ROVE-DSP 1\ncopy 0 1\nout 0 1\nextra\n").is_err());
    let max = format!(
        "ROVE-DSP 1\n{}out 0 1\n",
        "copy 0 0\n".repeat(MAX_INSTRUCTIONS)
    );
    assert_eq!(
        Program::decode(&max).expect("max").instruction_count(),
        MAX_INSTRUCTIONS
    );
    let excess = max.replace("out 0 1", "copy 0 0\nout 0 1");
    assert!(matches!(Program::decode(&excess), Err(Error::Capacity)));
    assert!(matches!(
        Program::decode(&"x".repeat(MAX_BYTES + 1)),
        Err(Error::Capacity)
    ));
}

#[test]
fn executable_callback_has_bounded_output_and_no_allocator_activity() {
    let source = format!(
        "ROVE-DSP 1\n{}out 0 1\n",
        "mul 0 0 0\n".repeat(MAX_INSTRUCTIONS)
    );
    let mut machine = Program::decode(&source).expect("max").instantiate();
    machine.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([16.0; 128], [f32::NEG_INFINITY; 128]);
    let measured = allocation_counter::measure(|| {
        for _ in 0..64 {
            machine.process(&mut l, &mut r);
            assert_eq!(l, [1.0; 128]);
            assert_eq!(r, [0.0; 128]);
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    let (mut l, mut r) = ([1.0; 129], [1.0; 129]);
    machine.process(&mut l, &mut r);
    assert_eq!(l, [0.0; 129]);
    assert_eq!(r, l);
}
