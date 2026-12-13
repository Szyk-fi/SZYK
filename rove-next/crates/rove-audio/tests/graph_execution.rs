use rove_audio::graph::Graph;
use rove_graph::Edge;
use rove_sdk::{AudioConfig, PrepareError, Processor};

struct Gain(f32);
impl Processor for Gain {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> { Ok(()) }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for v in left.iter_mut().chain(right.iter_mut()) {
            *v *= self.0;
        }
    }
}

fn render(block: usize) -> Vec<f32> {
    let mut graph = Graph::new(
        AudioConfig { sample_rate: 48000, max_frames: 512 },
        vec![Box::new(Gain(0.5))],
        &[Edge { from: 0, to: 0, delayed: true }],
        0, 0,
    ).expect("valid graph");
    let mut left = vec![0.0; 512];
    let mut right = left.clone();
    left[0] = 1.0;
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        graph.process(l, r).expect("valid block");
    }
    left
}

#[test]
fn feedback_render_matches_analytic_decay_at_every_block_size() {
    let reference = render(1);
    for block in [16, 32, 64, 128, 256, 512] {
        assert_eq!(render(block), reference);
    }
    for (i, sample) in reference.iter().take(16).enumerate() {
        assert!((*sample - 0.5_f32.powi(i as i32 + 1)).abs() < 1e-7);
    }
}
