use rove_runtime::{
    app_host::Host,
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    launcher_view::Orientation,
    mobile_shell::{Error, Layout, Shell, BOTTOM_HEIGHT, ENCODERS, HEADER_HEIGHT, MIN_TARGET},
};
use std::fs;

#[test]
fn mobile_layout_fits_target_in_both_orientations() {
    for orientation in [Orientation::Landscape, Orientation::Portrait] {
        let layout = Layout::new(orientation);
        assert_eq!((layout.width, layout.height), orientation.dimensions());
        assert_eq!(layout.bottom_y + BOTTOM_HEIGHT, layout.height);
        assert_eq!(layout.columns * layout.control_rows, ENCODERS);
        assert!(layout.width / layout.columns as u32 >= MIN_TARGET);
        assert!((layout.bottom_y - HEADER_HEIGHT) / layout.control_rows as u32 >= MIN_TARGET);
    }
}

#[test]
fn pages_and_encoders_are_scoped_to_current_instance_and_generation() {
    let dir = std::env::temp_dir().join(format!("rove-mobile-shell-{}", std::process::id()));
    fs::create_dir(&dir).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/adsr_performance.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let mut host = Host::new().expect("host");
    let a = host.launch(&registry, &store, package.id(), 1).expect("a");
    let b = host.launch(&registry, &store, package.id(), 1).expect("b");
    let mut shell = Shell::new(Orientation::Landscape);
    shell.show(&mut host, a).expect("focus");
    let first = shell.snapshot(&host).expect("view");
    assert_eq!(first.visible()[0].id, "attack");
    shell.page(&host, first.generation, 1).expect("page");
    let tail = shell.snapshot(&host).expect("tail");
    assert_eq!(tail.visible()[0].id, "sustain");
    assert!(matches!(
        shell.control(&mut host, &registry, first.generation, 0, 0.1),
        Err(Error::Stale)
    ));
    shell
        .control(&mut host, &registry, tail.generation, 0, 0.2)
        .expect("encoder");
    assert_eq!(host.state(a).expect("a").get("sustain"), Some(0.2));
    assert_eq!(host.state(b).expect("b").get("sustain"), Some(0.7));
    shell.orient(Orientation::Portrait);
    assert!(matches!(
        shell.control(&mut host, &registry, tail.generation, 0, 0.1),
        Err(Error::Stale)
    ));
    let rotated = shell.snapshot(&host).expect("rotated");
    assert_eq!(rotated.visible()[0].id, "sustain");
    assert!(shell.bank(&host, rotated.generation, 1).is_err());
    shell.show(&mut host, b).expect("switch");
    assert!(matches!(
        shell.action(&mut host, &registry, rotated.generation, "pluck"),
        Err(Error::Stale)
    ));
    let second = shell.snapshot(&host).expect("second");
    assert_eq!(second.page, 0);
    shell
        .action(&mut host, &registry, second.generation, "pluck")
        .expect("action");
    assert_eq!(host.state(b).expect("b").get("sustain"), Some(0.1));
    assert_eq!(host.state(a).expect("a").get("sustain"), Some(0.2));
    shell.show(&mut host, a).expect("return to first instance");
    let returned = shell.snapshot(&host).expect("remembered view");
    assert_eq!(returned.page, 1);
    assert_eq!(returned.visible()[0].id, "sustain");
    assert_eq!(returned.bank_count(), 1);
    assert!(matches!(
        shell.control(&mut host, &registry, rotated.generation, 0, 0.1),
        Err(Error::Stale)
    ));
    shell.home(&mut host);
    assert!(matches!(shell.snapshot(&host), Err(Error::NoFocus)));
    shell.show(&mut host, a).expect("return from home");
    assert_eq!(shell.snapshot(&host).expect("view").page, 1);
    shell.home(&mut host);
    let system = shell.system(&host).expect("home system");
    assert_eq!(system.focus, None);
    assert_eq!((system.layout.width, system.layout.height), (1080, 1920));
    assert_eq!(system.open.len(), 2);
    assert!(system.open.iter().all(|app| app.running));
    assert_eq!(system.open[0].instance, a);
    assert_eq!(system.open[1].instance, b);
    assert_eq!(system.program_usage, 0);
    host.suspend(b).expect("suspend");
    let system = shell.system(&host).expect("suspended system");
    assert!(!system.open[1].running);
    host.close(b).expect("close");
    assert_eq!(shell.system(&host).expect("closed system").open.len(), 1);
    assert_eq!(host.instances().filter(|row| row.2).count(), 1);
    fs::remove_dir_all(dir).expect("cleanup");
}
