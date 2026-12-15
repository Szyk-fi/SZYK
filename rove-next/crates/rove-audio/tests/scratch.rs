use rove_audio::scratch::Scratch;

#[test]
fn disjoint_regions_and_reuse() {
    let mut storage = [0.0; 16];
    {
        let mut scratch = Scratch::new(&mut storage);
        let (main, aux) = scratch.pair(4).expect("two planes");
        let temp = scratch.take(8).expect("work buffer");
        main.fill(1.0);
        aux.fill(2.0);
        temp.fill(3.0);
        assert_eq!(scratch.remaining(), 0);
        assert!(scratch.take(1).is_none());
    }
    assert_eq!(
        storage,
        [1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0]
    );
    let mut scratch = Scratch::new(&mut storage);
    assert_eq!(scratch.remaining(), 16);
    scratch.take(16).expect("reborrow").fill(0.0);
    assert_eq!(storage, [0.0; 16]);
}

#[test]
fn failed_reservations_are_atomic() {
    let mut storage = [0.0; 7];
    let mut scratch = Scratch::new(&mut storage);
    assert!(scratch.pair(4).is_none());
    assert!(scratch.pair(usize::MAX).is_none());
    assert!(scratch.take(usize::MAX).is_none());
    assert_eq!(scratch.remaining(), 7);
    assert_eq!(scratch.take(0).expect("empty").len(), 0);
    assert_eq!(scratch.remaining(), 7);
    assert!(scratch.pair(3).is_some());
    assert_eq!(scratch.remaining(), 1);
}
