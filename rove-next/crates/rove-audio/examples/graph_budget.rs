//! Synthetic benchmark: wall-clock timing, not a target hardware qualification.
use rove_audio::graph::Graph;
use rove_graph::Edge;
use rove_sdk::{AudioConfig, PrepareError, Processor};
use std::{hint::black_box, time::Instant};

struct Gain;
impl Processor for Gain {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for sample in left.iter_mut().chain(right.iter_mut()) {
            *sample *= 0.99;
        }
    }
}

fn measure(nodes: usize, feedback: bool, frames: usize) {
    let processors: Vec<Box<dyn Processor>> = (0..nodes)
        .map(|_| Box::new(Gain) as Box<dyn Processor>)
        .collect();
    let mut edges: Vec<Edge> = (1..nodes)
        .map(|to| Edge {
            from: to - 1,
            to,
            delayed: false,
        })
        .collect();
    if feedback {
        // Stable feedback gain around a chain of attenuation stages.
        edges.push(Edge {
            from: nodes - 1,
            to: 0,
            delayed: true,
        });
    }
    let mut graph = Graph::new(
        AudioConfig {
            sample_rate: 48000,
            max_frames: frames,
        },
        processors,
        &edges,
        0,
        nodes - 1,
    )
    .expect("synthetic graph");

    let mut left = vec![0.0; frames];
    let mut right = vec![0.0; frames];
    let mut times = Vec::with_capacity(4000);
    for block in 0..4100 {
        left.fill(0.001);
        right.fill(-0.001);
        let start = Instant::now();
        graph
            .process(black_box(&mut left), black_box(&mut right))
            .expect("valid block");
        black_box((&left, &right));
        let elapsed = start.elapsed().as_secs_f64() * 1_000_000.0;
        if block >= 100 {
            times.push(elapsed);
        }
    }
    times.sort_by(f64::total_cmp);
    let deadline = frames as f64 / 48000.0 * 1_000_000.0;
    let misses = times.iter().filter(|v| **v > deadline).count();
    println!(
        "{nodes:>3} nodes feedback={feedback:<5} {frames:>3} frames | p50={:>8.2} us p99={:>8.2} us max={:>8.2} us | deadline={deadline:.2} us misses={misses}",
        times[times.len() / 2],
        times[times.len() * 99 / 100],
        times[times.len() - 1],
    );
}

fn main() {
    println!("Synthetic gain-only graph; no hardware audio, no real-time scheduling.");
    for frames in [32, 64, 128, 512] {
        for nodes in [1, 16, 64] {
            for feedback in [false, true] {
                measure(nodes, feedback, frames);
            }
        }
    }
}
