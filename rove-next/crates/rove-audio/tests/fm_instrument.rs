use rove_audio::fm_instrument::FmInstrument;
use rove_dsp::msfa::{unpack, Patch, PACKED_BYTES};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn patch() -> Patch {
    let mut bytes = [0; PACKED_BYTES];
    for op in bytes[..102].as_chunks_mut::<17>().0 {
        *op = [99, 99, 99, 99, 99, 90, 80, 0, 48, 0, 0, 0, 56, 0, 80, 2, 0];
    }
    bytes[102..118].copy_from_slice(&[99, 99, 99, 99, 50, 50, 50, 50, 31, 0, 0, 0, 0, 0, 0, 24]);
    unpack(&bytes).expect("patch")
}

fn start() -> FmInstrument {
    let mut instrument = FmInstrument::new(patch(), 0.8).expect("instrument");
    instrument.prepare(TARGET).expect("prepare");
    assert!(instrument.note(NoteEvent::On {
        channel: 0,
        key: 69,
        velocity: 127
    }));
    instrument
}

#[test]
fn native_block_cache_preserves_partitioning_and_no_callback_allocations() {
    let mut a = start();
    let mut b = start();
    let (mut l, mut r, mut x, mut y) = ([0.0; 128], [0.0; 128], [0.0; 128], [0.0; 128]);
    let measured = allocation_counter::measure(|| {
        for _ in 0..20 {
            l.fill(0.0);
            r.fill(0.0);
            x.fill(0.0);
            y.fill(0.0);
            a.process(&mut l, &mut r);
            b.process(&mut x[..31], &mut y[..31]);
            b.process(&mut x[31..97], &mut y[31..97]);
            b.process(&mut x[97..], &mut y[97..]);
            assert_eq!(l, x);
            assert_eq!(r, y);
        }
        assert!(l.iter().any(|v| v.abs() > 0.001));
        assert!(a.pitch_bend(0, 16383));
        assert!(!a.pitch_bend(16, 8192));
        for key in 50..90 {
            assert!(a.note(NoteEvent::On {
                channel: 0,
                key,
                velocity: 100
            }));
        }
        assert_eq!(a.active_voices(), 16);
        a.process(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()));
        assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
