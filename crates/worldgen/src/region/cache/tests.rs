use super::*;
use std::sync::{
    Barrier,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn concurrent_misses_recheck_publication_and_failed_builds_release_the_slot() {
    let key = Path::new("test-cache/same-key");
    let first = load(key, "probe", || Err::<(), _>("absent".into())).unwrap_err();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    pool.install(|| {
        let bypass = load(key, "probe", || Err::<(), _>("absent".into())).unwrap_err();
        assert!(bypass.0.is_none());
    });
    assert!(BUILDING.lock().contains(key));
    drop(first);
    assert!(!BUILDING.lock().contains(key));

    let start = Barrier::new(6);
    let writes = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                let first_read = std::cell::Cell::new(true);
                match load(key, "probe", || {
                    if first_read.replace(false) {
                        start.wait();
                        return Err("stale".into());
                    }
                    match writes.load(Ordering::Acquire) {
                        0 => Err("stale".into()),
                        n => Ok(n),
                    }
                }) {
                    Ok(n) => assert_eq!(n, 1),
                    Err(_build) => {
                        writes.fetch_add(1, Ordering::Release);
                    }
                }
            });
        }
    });
    assert_eq!(writes.load(Ordering::Relaxed), 1);
    assert!(!BUILDING.lock().contains(key));
}
