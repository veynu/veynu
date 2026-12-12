use std::{
    sync::{
        Arc, Barrier, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use smol_str::SmolStr;
use veynu::{Context, Error, Service};

struct Alpha {
    value: u32,
}

impl Service for Alpha {
    fn name() -> SmolStr {
        "alpha".into()
    }
}

fn busy(result: Result<(), Error>) -> bool {
    matches!(result, Err(Error::FiberBusy))
}

fn gate(
    ran: Arc<AtomicUsize>,
) -> (
    impl FnOnce() + Send + 'static,
    mpsc::Receiver<()>,
    mpsc::Sender<()>,
) {
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let closure = move || {
        ran.fetch_add(1, Ordering::SeqCst);
        let _ = started_tx.send(());
        let _ = release_rx.recv_timeout(Duration::from_secs(10));
    };
    (closure, started_rx, release_tx)
}

fn wait(started: &mpsc::Receiver<()>) {
    started
        .recv_timeout(Duration::from_secs(10))
        .expect("cleanup did not start");
}

#[test]
fn only_one_concurrent_registration_wins() {
    let ctx = Arc::new(Context::new());
    let barrier = Arc::new(Barrier::new(5));
    let winner = Arc::new(Mutex::new(None));

    thread::scope(|scope| {
        for value in 0..4 {
            let ctx = ctx.clone();
            let barrier = barrier.clone();
            let winner = winner.clone();
            scope.spawn(move || {
                barrier.wait();
                match ctx.provide(Arc::new(Alpha { value })) {
                    Ok(_) => *winner.lock().unwrap() = Some(value),
                    Err(Error::DuplicateService(_)) => {}
                    Err(other) => panic!("unexpected error: {other:?}"),
                }
            });
        }
        barrier.wait();
    });

    let value = winner.lock().unwrap().expect("exactly one winner");
    assert_eq!(ctx.get::<Alpha>().unwrap().value, value);
    ctx.dispose().unwrap();
}

#[test]
fn running_cleanup_reports_busy_until_it_ends() {
    let ctx = Context::new();
    let (closure, started, release) = gate(Arc::new(AtomicUsize::new(0)));
    ctx.effect(closure).unwrap();

    let (result_tx, _result_rx) = mpsc::channel();
    let driver = ctx.clone();
    let worker = thread::spawn(move || {
        let _ = result_tx.send(driver.dispose());
    });

    wait(&started);
    assert!(
        busy(ctx.dispose()),
        "second dispose must report FiberBusy while a cleanup runs"
    );

    release.send(()).unwrap();
    worker.join().unwrap();
    ctx.dispose().unwrap();
    assert!(matches!(ctx.effect(|| {}), Err(Error::FiberDisposed)));
}

#[test]
fn cleanup_reentry_is_bounded_and_reports_busy() {
    let ctx = Context::new();
    let seen = Arc::new(Mutex::new(None));
    let probe = ctx.clone();
    let seen_slot = seen.clone();
    ctx.effect(move || {
        let dispose = probe.dispose();
        let provide = probe.provide(Arc::new(Alpha { value: 1 }));
        *seen_slot.lock().unwrap() = Some((busy(dispose), provide.is_err()));
    })
    .unwrap();

    let (result_tx, result_rx) = mpsc::channel();
    let driver = ctx.clone();
    thread::spawn(move || {
        let _ = result_tx.send(driver.dispose());
    });

    let result = result_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("reentrant dispose deadlocked");
    result.unwrap();
    assert_eq!(*seen.lock().unwrap(), Some((true, true)));
    assert!(matches!(ctx.effect(|| {}), Err(Error::FiberDisposed)));
}
