//! The add-pedal picker with ~100 pedals: family chips, pages, the first-letter filter, favourites and recents (which
//! survive a restart), and touch targets of at least 36 px on every page of every filter.

use super::*;
use super::picker::*;
use std::sync::atomic::AtomicUsize;
use crate::app::PresetSource;

static N: AtomicUsize = AtomicUsize::new(0);

fn rig_in(dir: std::path::PathBuf) -> PedalboardApp {
    let mut app = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), dir);
    app.sh.demo.store(true, Ordering::Relaxed);
    app
}
fn fresh_dir() -> std::path::PathBuf { std::env::temp_dir().join(format!("pedalboard-picker-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))) }
fn zone_for(app: &mut PedalboardApp, f: impl Fn(&Act) -> bool) -> Zone {
    app.paint();
    *app.ui.zones.iter().rev().find(|z| f(&z.act)).expect("a zone")
}
fn click(app: &mut PedalboardApp, z: &Zone) {
    app.slint_pointer_pick((z.x + z.w / 2) as f32, (z.y + z.h / 2) as f32);
    app.slint_pointer_pick(-1.0, -1.0);
}

#[test]
fn the_catalogue_is_large_and_every_pedal_is_in_exactly_one_family_list() {
    assert!(all().len() >= 75, "only {} pedals", all().len());
    let mut seen = 0;
    for i in 0..Cat::ALL.len() { seen += Ui::defs_in(i).len(); }
    assert_eq!(seen, all().len());
    let alpha = Ui::defs_in(F_ALL);
    assert_eq!(alpha.len(), all().len());
    assert!(alpha.windows(2).all(|w| all()[w[0]].name <= all()[w[1]].name), "ALL is not A to Z");
}

#[test]
fn the_letter_filter_reaches_every_pedal() {
    let mut ui = Ui::new();
    ui.cat = F_ALL;
    let mut total = 0;
    let mut guard = 0;
    loop {
        ui.step_letter(1);
        if ui.letter == 0 { break; }
        let l = ui.list();
        assert!(!l.is_empty(), "letter {} lists nothing", ui.letter as char);
        assert!(l.iter().all(|&i| all()[i].name.as_bytes()[0].to_ascii_uppercase() == ui.letter));
        total += l.len();
        guard += 1;
        assert!(guard < 40);
    }
    assert_eq!(total, all().len());
    ui.step_letter(-1);
    assert_ne!(ui.letter, 0, "stepping back from ANY lands on the last letter");
}

#[test]
fn tapping_chips_pages_and_cards_adds_the_right_pedal() {
    let mut app = rig_in(fresh_dir());
    app.ui.slot = 9;
    app.ui.view = View::Browse;
    // every family chip is reachable and lists only that family
    for i in 0..Cat::ALL.len() {
        let z = zone_for(&mut app, |a| *a == Act::Cat(i));
        click(&mut app, &z);
        assert_eq!(app.ui.cat, i);
        let l = app.ui.list();
        assert!(!l.is_empty() && l.iter().all(|&d| all()[d].cat == Cat::ALL[i]), "{}", Cat::ALL[i].name());
    }
    // ALL: walk the pages with the page button; the last page holds the remainder and the button wraps around
    let z = zone_for(&mut app, |a| *a == Act::Cat(F_ALL));
    click(&mut app, &z);
    let n = app.ui.list().len();
    let pages = n.div_ceil(PER_PAGE);
    let mut shown = 0;
    for p in 0..pages {
        assert_eq!(app.ui.pick / PER_PAGE, p);
        app.paint();
        let cards = app.ui.zones.iter().filter(|z| matches!(z.act, Act::Pick(_))).count();
        assert_eq!(cards, (n - p * PER_PAGE).min(PER_PAGE), "page {p}");
        shown += cards;
        let z = zone_for(&mut app, |a| *a == Act::Page(1));
        click(&mut app, &z);
    }
    assert_eq!(shown, n);
    assert_eq!(app.ui.pick / PER_PAGE, 0, "the page button wraps to the first page");
    // the first letter narrows the list and a card from it goes into the slot
    let z = zone_for(&mut app, |a| *a == Act::Letter(1));
    click(&mut app, &z);
    let want = app.ui.list()[0];
    let z = zone_for(&mut app, |a| *a == Act::Pick(0));
    click(&mut app, &z);
    assert_eq!(app.sh.slots[9].kind.load(Ordering::Acquire), want);
    assert_eq!(app.ui.view, View::Face);
}

#[test]
fn every_card_and_button_on_every_page_of_every_filter_is_a_comfortable_target() {
    let mut app = rig_in(fresh_dir());
    app.ui.view = View::Browse;
    app.ui.favs = all().iter().take(5).map(|d| d.id.to_string()).collect();
    app.ui.recent = all().iter().skip(3).take(4).map(|d| d.id.to_string()).collect();
    for f in ORDER {
        app.ui.cat = f;
        app.ui.letter = 0;
        let n = app.ui.list().len();
        for p in 0..n.div_ceil(PER_PAGE).max(1) {
            app.ui.pick = p * PER_PAGE;
            app.paint();
            for z in &app.ui.zones {
                assert!(z.w >= MIN_TOUCH && z.h >= MIN_TOUCH, "filter {f} page {p}: {:?} is {}x{}", z.act, z.w, z.h);
                assert!(z.x >= 0 && z.y >= 0 && z.x + z.w <= PW as i32 && z.y + z.h <= PH as i32, "filter {f} page {p}: {:?} leaves the picture", z.act);
            }
            // no two zones of different acts overlap (a star beside a card, a chip beside a stepper)
            let zs = &app.ui.zones;
            for a in 0..zs.len() {
                for b in a + 1..zs.len() {
                    let (p1, p2) = (&zs[a], &zs[b]);
                    let ov = p1.x < p2.x + p2.w && p2.x < p1.x + p1.w && p1.y < p2.y + p2.h && p2.y < p1.y + p1.h;
                    assert!(!ov || p1.act == p2.act, "filter {f} page {p}: {:?} overlaps {:?}", p1.act, p2.act);
                }
            }
        }
    }
}

#[test]
fn favourites_and_recents_are_kept_across_a_restart() {
    let dir = fresh_dir();
    let mut app = rig_in(dir.clone());
    app.ui.view = View::Browse;
    app.ui.slot = 3;
    app.ui.cat = F_ALL;
    let id0 = all()[app.ui.list()[0]].id;
    let id1 = all()[app.ui.list()[1]].id;
    // star the second card
    let z = zone_for(&mut app, |a| *a == Act::Fav(1));
    click(&mut app, &z);
    assert_eq!(app.ui.favs, vec![id1.to_string()]);
    // add the first card (it becomes a recent)
    let z = zone_for(&mut app, |a| *a == Act::Pick(0));
    click(&mut app, &z);
    assert_eq!(app.ui.recent, vec![id0.to_string()]);
    // the FAV filter shows the starred pedal only, and un-starring empties it
    app.ui.view = View::Browse;
    let z = zone_for(&mut app, |a| *a == Act::Cat(F_FAV));
    click(&mut app, &z);
    assert_eq!(app.ui.list().iter().map(|&i| all()[i].id).collect::<Vec<_>>(), vec![id1]);
    // a new app on the same folder remembers both, and opens on RECENT
    let app2 = rig_in(dir.clone());
    assert_eq!(app2.ui.favs, vec![id1.to_string()]);
    assert_eq!(app2.ui.recent, vec![id0.to_string()]);
    assert_eq!(app2.ui.cat, F_RECENT);
    let z_off = {
        let mut a = app;
        a.ui.view = View::Browse;
        a.ui.cat = F_FAV;
        let z = zone_for(&mut a, |a| *a == Act::Fav(0));
        click(&mut a, &z);
        a.ui.favs.clone()
    };
    assert!(z_off.is_empty());
    assert!(load(&dir).0.is_empty(), "removing a favourite is saved");
}

#[test]
fn recents_are_newest_first_without_duplicates_and_capped() {
    let mut r: Vec<String> = Vec::new();
    for i in 0..30 { touch_recent(&mut r, &format!("p{}", i % 20)); }
    assert!(r.len() <= MAX_RECENT);
    assert_eq!(r[0], "p9");
    assert_eq!(r.iter().collect::<std::collections::HashSet<_>>().len(), r.len());
}

#[test]
fn the_hardware_knobs_walk_the_filters_and_pages() {
    let mut f = ORDER[0];
    let mut seen = std::collections::HashSet::new();
    for _ in 0..NFILT { seen.insert(f); f = step_filter(f, 1); }
    assert_eq!(seen.len(), NFILT, "the knob visits every filter");
    assert_eq!(step_filter(step_filter(F_ALL, 1), -1), F_ALL);
}

/// `PEDAL_SHOTS=dir PEDAL_PREFIX=fix24b cargo test --release --bin portamax-sim render_picker_pictures -- --ignored`:
/// every page of the picker (ALL), each family's first page, FAV, RECENT, a letter filter, a board per family, and
/// the faces of a few new pedals. Pictures `<prefix>-<name>-800x480.png` and `-1600x960.png`.
#[test]
#[ignore]
fn render_picker_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("PEDAL_SHOTS").unwrap_or_else(|_| "/tmp/pedal-shots".into()));
    let prefix = std::env::var("PEDAL_PREFIX").unwrap_or_else(|_| "fix24b".into());
    let mut app = rig_in(fresh_dir());
    let mut p = app.audio_processor().expect("the processor");
    let render = |p: &mut Box<dyn AudioProcessor>, blocks: usize| { let mut buf = vec![0.0f32; 1024]; for _ in 0..blocks { buf.fill(0.0); p.process(&mut buf, 2, 48_000.0); } };
    let shot = |app: &mut PedalboardApp, name: &str| {
        let pic = app.picture();
        let c = Canvas { px: pic.px.clone(), w: pic.w, h: pic.h };
        let _ = std::fs::create_dir_all(&dir);
        let img = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.px.clone()).expect("canvas size");
        img.save(dir.join(format!("{prefix}-{name}-800x480.png"))).expect("png");
        image::imageops::resize(&img, c.w as u32 * 2, c.h as u32 * 2, image::imageops::FilterType::Triangle).save(dir.join(format!("{prefix}-{name}-1600x960.png"))).expect("png");
    };
    app.ui.favs = ["dot_cascade", "loop_station", "vowel_talker", "plate_hall"].iter().map(|s| s.to_string()).collect();
    app.ui.recent = ["growl_synth", "great_hall", "amber_drive"].iter().map(|s| s.to_string()).collect();
    app.ui.view = View::Browse;
    app.ui.slot = 4;
    app.ui.cat = F_ALL;
    let pages = app.ui.list().len().div_ceil(PER_PAGE);
    for pg in 0..pages {
        app.ui.pick = pg * PER_PAGE + 1;
        shot(&mut app, &format!("picker-all-{pg:02}"));
    }
    for f in ORDER.iter().skip(1) {
        app.ui.cat = *f;
        app.ui.letter = 0;
        app.ui.pick = 0;
        shot(&mut app, &format!("picker-filter-{f:02}"));
    }
    app.ui.cat = F_ALL;
    app.ui.letter = b'P';
    app.ui.pick = 0;
    shot(&mut app, "picker-letter-p");
    app.ui.letter = 0;
    // a board per family
    for (ci, cat) in Cat::ALL.iter().enumerate() {
        for k in 0..SLOTS { app.sh.load(k, EMPTY, false); }
        for (slot, (k, _)) in all().iter().enumerate().filter(|(_, d)| d.cat == *cat).take(SLOTS).enumerate() {
            app.sh.load(slot, k, true);
            app.sh.slots[slot].bypass.store(false, Ordering::Relaxed);
        }
        app.sh.demo.store(true, Ordering::Relaxed);
        app.sh.restart_demo.store(true, Ordering::Relaxed);
        render(&mut p, 30);
        app.ui.view = View::Board;
        app.ui.cursor = 0;
        shot(&mut app, &format!("board-{ci:02}-{}", cat.name().to_lowercase().replace('-', "")));
    }
    // a few faces
    for id in ["loop_station", "key_harmony", "vowel_talker", "twin_delay", "great_hall", "freq_shifter"] {
        app.sh.load(0, by_id(id).unwrap(), true);
        render(&mut p, 8);
        app.ui.slot = 0;
        app.ui.view = View::Face;
        shot(&mut app, &format!("face-{id}"));
    }
}
