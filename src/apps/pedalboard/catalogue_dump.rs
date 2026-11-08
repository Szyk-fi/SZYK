//! Prints every pedal's controls (a helper for writing the factory chains): `cargo test pedal_catalogue -- --ignored --nocapture`.
use super::defs::*;
#[test]
#[ignore]
fn pedal_catalogue() {
    let mut s = String::new();
    for d in all() {
        s += &format!("{} [{}] ({}){}\n", d.id, d.name, d.cat.name(), if d.trails { " trails" } else { "" });
        for c in d.ctls.iter() {
            let k = match c.kind {
                Kind::Knob(u) => format!("knob {}..{}{}{}", u.lo, u.hi, if u.log { " log" } else { "" }, u.suffix),
                Kind::Sw(l) => format!("sw {}", l.join("/")),
            };
            s += &format!("   {}{} = {:.2} {}\n", c.name, if c.hidden { "*" } else { "" }, c.def, k);
        }
    }
    println!("{s}");
    if let Ok(p) = std::env::var("CAT_DUMP") { std::fs::write(p, &s).unwrap(); }
}
