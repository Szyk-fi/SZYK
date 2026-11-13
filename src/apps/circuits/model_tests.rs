//! M1 calibration: the wear engine against the physical numbers it claims. Every test is a measurement on the model.
use super::model::expconv::{ExpConv, Rises};
use super::model::part::{electrolytic_life_rate, vbe_offset_cents, vt};
use super::model::rails::Supply;
use super::model::thermal::ThermalNode;
use super::model::{age_years, Env, Grade, Part, PartKind, Wear};

const NO_RISE: Rises = Rises { q1: 0.0, q2: 0.0, res: 0.0 };

fn ideal_env() -> Env {
    Env { chaos: 0.0, ..Env::NEW }
}

fn std_dev(x: &[f32]) -> f32 {
    let m = x.iter().sum::<f32>() / x.len() as f32;
    (x.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn ten_thousand_one_percent_resistors_are_binned_the_way_a_real_batch_is() {
    let env = Env::NEW;
    let tol = 0.01;
    let errs: Vec<f32> = (0..10_000u32)
        .map(|i| {
            let p = Part::new(PartKind::ResistorMetal, Grade::Standard, 10_000.0, 1, i);
            p.state(&env, 0.0, 0.0).value / 10_000.0 - 1.0
        })
        .collect();
    let sd = std_dev(&errs);
    assert!((sd / (tol / 2.0) - 1.0).abs() < 0.05, "sample sigma {sd} vs tol/2 {}", tol / 2.0);
    assert!(errs.iter().all(|e| e.abs() <= tol * 1.0001), "a resistor is outside its bin");
    let mean = errs.iter().sum::<f32>() / errs.len() as f32;
    assert!(mean.abs() < tol * 0.03, "the batch is biased: mean {mean}");
}

#[test]
fn a_serial_is_one_physical_unit_and_another_serial_is_another() {
    let value = |serial: u32| Part::new(PartKind::ResistorMetal, Grade::Standard, 1000.0, serial, 7).state(&Env::NEW, 0.0, 0.0).value;
    assert_eq!(value(42).to_bits(), value(42).to_bits(), "same serial, same part, bit for bit");
    assert_ne!(value(42).to_bits(), value(43).to_bits());
    let a = ExpConv::new(5, 1, Grade::Standard, true);
    let b = ExpConv::new(5, 1, Grade::Standard, true);
    assert_eq!(a.error_cents(3.0, &Env::NEW, &NO_RISE).to_bits(), b.error_cents(3.0, &Env::NEW, &NO_RISE).to_bits());
}

#[test]
fn chaos_zero_is_the_idealised_unit() {
    for kind in [PartKind::ResistorMetal, PartKind::CapFilm, PartKind::Bjt, PartKind::OpAmp] {
        let p = Part::new(kind, Grade::Cheap, 1000.0, 9, 3);
        let s = p.state(&ideal_env(), 0.0, 0.0);
        if kind == PartKind::Bjt {
            assert_eq!(s.aux[0], 0.0);
        } else if kind == PartKind::OpAmp {
            assert_eq!(s.aux[0], 0.0);
            assert_eq!(s.value, 1000.0);
        } else {
            assert_eq!(s.value, 1000.0);
        }
    }
}

#[test]
fn a_metal_film_resistor_follows_its_tempco() {
    // cheap metal film is 100 ppm/K: 40 K above 25 C is +0.4 %
    let p = Part::new(PartKind::ResistorMetal, Grade::Cheap, 100_000.0, 1, 1);
    let env = Env { t_amb: 25.0, ..ideal_env() };
    let hot = p.state(&env, 40.0, 0.0).value;
    let want = 100_000.0 * (1.0 + 100e-6 * 40.0);
    assert!((hot / want - 1.0).abs() < 0.001, "{hot} vs {want}");
    // a carbon film resistor goes the other way
    let c = Part::new(PartKind::ResistorCarbon, Grade::Standard, 100_000.0, 1, 2);
    assert!(c.state(&env, 40.0, 0.0).value < 100_000.0);
}

#[test]
fn resistor_noise_is_the_johnson_figure() {
    // 1 k is about 4 nV per root Hz, 100 k about 40 nV, at room temperature
    let env = Env { t_amb: 26.85, ..ideal_env() };
    let n = |r: f32| Part::new(PartKind::ResistorMetal, Grade::Premium, r, 1, 1).state(&env, 0.0, 0.0).noise_density;
    assert!((n(1e3) / 4.07e-9 - 1.0).abs() < 0.03, "{}", n(1e3));
    assert!((n(1e5) / 40.7e-9 - 1.0).abs() < 0.03, "{}", n(1e5));
    assert!((n(1e6) / 128.7e-9 - 1.0).abs() < 0.03, "{}", n(1e6));
}

#[test]
fn an_electrolytic_at_the_end_of_its_life_has_lost_capacity_and_gained_esr_and_leakage() {
    let mut p = Part::new(PartKind::CapElectro, Grade::Standard, 2200e-6, 1, 1);
    let env = ideal_env();
    p.wear = Wear::Local(0.0);
    let new = p.state(&env, 0.0, 15.0);
    assert_eq!(new.value, 2200e-6, "wear 0 leaves the value alone");
    p.wear = Wear::Local(1.0);
    let old = p.state(&env, 0.0, 15.0);
    assert!((old.value / new.value - 0.70).abs() < 0.02, "capacity {}", old.value / new.value);
    assert!(old.aux[0] >= 3.0 * new.aux[0], "ESR {} vs {}", old.aux[0], new.aux[0]);
    assert!(old.aux[1] >= 4.0 * new.aux[1], "leakage {} vs {}", old.aux[1], new.aux[1]);
}

#[test]
fn global_age_wears_each_kind_by_its_own_weight_and_a_local_value_overrides_it() {
    let env = Env { age: 1.0, ..ideal_env() };
    let cap = Part::new(PartKind::CapElectro, Grade::Standard, 100e-6, 1, 1);
    let res = Part::new(PartKind::ResistorMetal, Grade::Standard, 1000.0, 1, 2);
    assert!((cap.state(&env, 0.0, 5.0).value / 100e-6 - 0.70).abs() < 0.02);
    assert!(res.state(&env, 0.0, 0.0).value / 1000.0 - 1.0 < 0.001, "a metal film barely ages");
    let mut recapped = cap;
    recapped.replace();
    assert_eq!(recapped.state(&env, 0.0, 5.0).value, 100e-6, "a replaced part in an old unit is new");
    let mut worn = cap;
    worn.wear = Wear::Local(0.5);
    assert!((worn.state(&Env::NEW, 0.0, 5.0).value / 100e-6 - 0.85).abs() < 0.1, "a local wear works at AGE 0");
}

#[test]
fn the_exponential_converter_scale_moves_a_third_of_a_percent_per_kelvin() {
    // no tempco resistor: the scale is 1/T
    let c = ExpConv::new(1, 1, Grade::Premium, false);
    let at = |t: f32| c.octaves(1.0, &Env { t_amb: t, ..ideal_env() }, &NO_RISE);
    let (cold, hot) = (at(25.0), at(26.0));
    assert!((cold - 1.0).abs() < 1e-3, "calibrated at 25 C: {cold}");
    let per_k = 1.0 - hot / cold;
    assert!((per_k - 0.0033).abs() < 0.0002, "{per_k} per kelvin");
    // about 4 cents per octave of control, per kelvin
    assert!(((cold - hot) * 1200.0 - 4.0).abs() < 0.3, "{} cents", (cold - hot) * 1200.0);
}

#[test]
fn the_tempco_resistor_cancels_the_scale_error_to_a_few_percent_of_it() {
    let hot = Env { t_amb: 45.0, ..ideal_env() };
    let bare = ExpConv::new(1, 1, Grade::Premium, false).octaves(1.0, &hot, &NO_RISE);
    let comp = ExpConv::new(1, 1, Grade::Premium, true).octaves(1.0, &hot, &NO_RISE);
    let (e_bare, e_comp) = ((bare - 1.0).abs(), (comp - 1.0).abs());
    assert!(e_bare > 0.06, "20 K of heat costs {e_bare} of the interval");
    assert!(e_comp < 0.1 * e_bare, "compensated residual {e_comp} vs {e_bare}");
}

#[test]
fn the_compensation_is_only_as_good_as_the_tempco_resistor() {
    let hot = Env { t_amb: 45.0, ..Env::NEW };
    let worst = (0..200u32)
        .map(|s| {
            let e = Env { serial: s, ..hot };
            (ExpConv::new(s, 1, Grade::Cheap, true).octaves(1.0, &e, &NO_RISE) - 1.0).abs()
        })
        .fold(0.0f32, f32::max);
    let premium = (0..200u32)
        .map(|s| {
            let e = Env { serial: s, ..hot };
            (ExpConv::new(s, 1, Grade::Premium, true).octaves(1.0, &e, &NO_RISE) - 1.0).abs()
        })
        .fold(0.0f32, f32::max);
    assert!(worst > 2.0 * premium, "cheap parts compensate worse: {worst} vs {premium}");
}

#[test]
fn one_millivolt_of_vbe_offset_is_sixty_seven_cents() {
    let c = vbe_offset_cents(1e-3, 26.85);
    assert!((c - 67.0).abs() < 1.0, "{c}");
    assert!((vt(26.85) - 0.025852).abs() < 5e-5, "Vt at 300 K: {}", vt(26.85));
}

#[test]
fn half_a_kelvin_across_the_pair_is_one_millivolt() {
    let conv = ExpConv::new(1, 1, Grade::Premium, true);
    let env = Env { t_amb: 25.0, ..ideal_env() };
    let e = conv.error_cents(0.0, &env, &Rises { q1: 0.0, q2: 0.5, res: 0.0 });
    assert!((e - 67.0).abs() < 2.0, "{e} cents");
    let e0 = conv.error_cents(0.0, &env, &NO_RISE);
    assert!(e0.abs() < 1e-3, "an ideal isothermal pair has no offset: {e0}");
}

#[test]
fn pair_offset_follows_the_grade_of_the_transistors() {
    let spread = |g: Grade| {
        let v: Vec<f32> = (0..2000u32).map(|s| ExpConv::new(s, 1, g, true).error_cents(0.0, &Env { serial: s, ..Env::NEW }, &NO_RISE)).collect();
        std_dev(&v)
    };
    // sigma 1 mV is 67 cents; a matched pair (0.05 mV) is about 3 cents
    let (std, prem) = (spread(Grade::Standard), spread(Grade::Premium));
    assert!((std / 67.0 - 1.0).abs() < 0.12, "standard pair sigma {std} cents");
    assert!((prem / 3.35 - 1.0).abs() < 0.15, "matched pair sigma {prem} cents");
}

#[test]
fn trim_cancels_the_offset_and_leaves_the_scale_alone() {
    let mut c = ExpConv::new(11, 1, Grade::Cheap, true);
    let env = Env { serial: 11, age: 0.6, ..Env::NEW };
    let hot = Rises { q1: 0.2, q2: 0.0, res: 3.0 };
    let scale_before = c.error_cents(5.0, &env, &hot) - c.error_cents(0.0, &env, &hot);
    assert!(c.error_cents(0.0, &env, &hot).abs() > 1.0, "this unit starts out of tune");
    c.trim(&env, &hot);
    assert!(c.error_cents(0.0, &env, &hot).abs() < 0.01);
    let scale_after = c.error_cents(5.0, &env, &hot) - c.error_cents(0.0, &env, &hot);
    assert!((scale_after - scale_before).abs() < 0.01, "{scale_before} vs {scale_after}");
}

#[test]
fn the_parts_list_names_the_part_that_made_the_error() {
    let mut c = ExpConv::new(3, 1, Grade::Standard, true);
    let env = Env { age: 1.0, ..ideal_env() };
    // only Q1 is worn out; everything else is new
    for p in [&mut c.q[1], &mut c.rtc, &mut c.rs] {
        p.wear = Wear::Local(0.0);
    }
    c.q[0].wear = Wear::Local(1.0);
    let list = c.contributions(2.0, &env, &NO_RISE);
    assert_eq!(list[0].0, "Q1");
    assert!((list[0].1.abs() - 33.5).abs() < 2.0, "0.5 mV of wear is about 33 cents: {}", list[0].1);
    for (name, cents) in &list[1..] {
        assert!(cents.abs() < 0.5, "{name} is new but is blamed for {cents} cents");
    }
}

#[test]
fn a_thermal_node_rises_in_two_point_two_time_constants() {
    let (tau, dt) = (300.0, 0.05);
    let mut n = ThermalNode::new(tau, 6.0);
    let (mut t10, mut t90, mut t) = (0.0, 0.0, 0.0);
    while n.rise() < 0.9 * 6.0 {
        n.step(dt);
        t += dt;
        if t10 == 0.0 && n.rise() >= 0.1 * 6.0 {
            t10 = t;
        }
        t90 = t;
    }
    assert!(((t90 - t10) / (2.2 * tau) - 1.0).abs() < 0.02, "10-90 % rise took {} s, 2.2 tau is {}", t90 - t10, 2.2 * tau);
    n.cold();
    assert_eq!(n.rise(), 0.0, "COLD START restarts the clock");
    n.settle();
    assert_eq!(n.rise(), 6.0);
}

#[test]
fn stepping_a_thermal_node_does_not_depend_on_the_step_length() {
    let (mut a, mut b) = (ThermalNode::new(100.0, 4.0), ThermalNode::new(100.0, 4.0));
    for _ in 0..1000 {
        a.step(0.1);
    }
    b.step(100.0);
    assert!((a.rise() - b.rise()).abs() < 1e-3, "{} vs {}", a.rise(), b.rise());
}

#[test]
fn an_old_reservoir_hums_more_and_a_recap_cuts_it() {
    let env = Env { age: 1.0, ..ideal_env() };
    let mut s = Supply::new(Grade::Standard, 50.0, 1, 1);
    let worn = s.state(&env, 0.0, 0.5);
    s.reservoir.replace();
    let recapped = s.state(&env, 0.0, 0.5);
    assert_eq!(worn.ripple_hz, 100.0, "full wave on 50 Hz mains");
    assert!(worn.ripple_pp > 1.5 * recapped.ripple_pp, "{} vs {}", worn.ripple_pp, recapped.ripple_pp);
    assert!(worn.raw_ripple_pp > 0.01 && worn.raw_ripple_pp < 5.0, "raw ripple {} V", worn.raw_ripple_pp);
    assert!((worn.raw_ripple_pp / worn.ripple_pp - 1000.0).abs() < 1.0, "60 dB regulator");
    assert!((worn.sag_v - 0.125).abs() < 1e-4);
    let s60 = Supply::new(Grade::Standard, 60.0, 1, 1).state(&env, 0.0, 0.5);
    assert_eq!(s60.ripple_hz, 120.0);
}

#[test]
fn electrolytic_life_halves_for_every_ten_kelvin() {
    assert!((electrolytic_life_rate(85.0) - 1.0).abs() < 1e-6);
    assert!((electrolytic_life_rate(95.0) - 2.0).abs() < 1e-5);
    assert!((electrolytic_life_rate(75.0) - 0.5).abs() < 1e-6);
}

#[test]
fn the_age_control_reads_in_years() {
    assert_eq!(age_years(0.0), 0.0);
    assert!((age_years(1.0) - 60.0).abs() < 1e-3);
    assert!((age_years(0.5) - 14.4).abs() < 0.1);
    assert!(age_years(0.25) < age_years(0.5));
}

#[test]
fn the_part_model_never_allocates() {
    use crate::apps::studio::tests::alloc_guard;
    let conv = ExpConv::new(2, 1, Grade::Cheap, true);
    let sup = Supply::new(Grade::Cheap, 50.0, 2, 9);
    let env = Env { age: 0.7, ..Env::NEW };
    let (_, n) = alloc_guard::count(|| {
        let mut acc = 0.0f32;
        for k in 0..200 {
            let r = Rises { q1: k as f32 * 0.01, q2: 0.0, res: 1.0 };
            acc += conv.error_cents(3.0, &env, &r) + conv.contributions(3.0, &env, &r)[0].1;
            acc += sup.state(&env, 1.0, 0.4).ripple_pp;
            acc += Part::new(PartKind::CapElectro, Grade::Standard, 1e-6, 1, k).state(&env, 0.0, 5.0).aux[0];
        }
        std::hint::black_box(acc)
    });
    assert_eq!(n, 0, "the update path made {n} allocator calls");
}
