fn main() {
    let target = rove_sdk::TARGET;
    println!(
        "ROVE Next foundation: {} Hz / {} frames / {:.3} ms deadline",
        target.sample_rate,
        target.max_frames,
        1000.0 * target.max_frames as f64 / target.sample_rate as f64
    );
    println!("Headless scaffold only; no hardware or application migration yet.");
}
