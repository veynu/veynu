use std::{
    sync::{
        Arc, Barrier, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use veynu::{Context, Error, Service, SmolStr, State};

struct Alpha {
    value: u32,
}

impl Service for Alpha {
    fn name() -> SmolStr {
        "alpha".into()
    }
}

fn busy(result: Result<(), Error>) -> bool {
    matches!(result, Err(Error::ContextBusy))
}

fn gate(
    ran: Arc<AtomicUsize>,
) -> (
    impl FnOnce() + Send + 'static,
    mpsc::Receiver<()>,
    mpsc::SyncSender<()>,
) {
    let (started_tx, started_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let closure = move || {
        ran.fetch_add(1, Ordering::SeqCst);
        let _ = started_tx.send(());
        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    };
    (closure, started_rx, release_tx)
}

fn wait(started: &mpsc::Receiver<()>) {
    started
        .recv_timeout(Duration::from_secs(10))
        .expect("callback did not start");
}

#[test]
fn only_one_concurrent_registration_wins() {
    let parent = Context::new();
    let barrier = Barrier::new(4);
    let winners = thread::scope(|scope| {
        let workers = (0..4)
            .map(|value| {
                let child = parent.child().unwrap();
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    match child.provide(Arc::new(Alpha { value })) {
                        Ok(_) => Some((child, value)),
                        Err(Error::DuplicateService(_)) => None,
                        Err(other) => panic!("unexpected error: {other:?}"),
                    }
                })
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .filter_map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(winners.len(), 1);
    let (winner, value) = &winners[0];
    assert_eq!(parent.require::<Alpha>().unwrap().value, *value);
    winner.dispose().unwrap();
    assert!(!parent.has::<Alpha>().unwrap());
    parent.dispose().unwrap();
}

#[test]
fn service_drop_can_reenter_context() {
    struct Probe {
        ctx: Context,
        drops: mpsc::Sender<(State, bool)>,
    }

    impl Service for Probe {
        fn name() -> SmolStr {
            "probe".into()
        }
    }

    impl Drop for Probe {
        fn drop(&mut self) {
            let visible = self.ctx.has::<Self>().unwrap();
            let state = self.ctx.state();
            match self.ctx.effect(|| {}) {
                Ok(handle) => handle.dispose().unwrap(),
                Err(Error::ContextInactive) => assert_eq!(state, State::Disposing),
                Err(other) => panic!("unexpected error: {other:?}"),
            }
            self.drops.send((state, visible)).unwrap();
        }
    }

    bounded(|| {
        let ctx = Context::new();
        let (drops, events) = mpsc::channel();
        let provide = || {
            ctx.provide(Arc::new(Probe {
                ctx: ctx.clone(),
                drops: drops.clone(),
            }))
        };
        provide().unwrap();
        assert!(matches!(provide(), Err(Error::DuplicateService(_))));
        assert_eq!(events.try_recv().unwrap(), (State::Active, true));
        ctx.dispose().unwrap();
        assert_eq!(events.try_recv().unwrap(), (State::Disposing, false));
    });
}

#[test]
fn parent_disposal_waits_for_child_cleanup() {
    bounded(|| {
        let parent = Context::new();
        let child = parent.child().unwrap();
        let ran = Arc::new(AtomicUsize::new(0));
        let (cleanup, started, release) = gate(ran.clone());
        let handle = child.effect(cleanup).unwrap();
        let driver = parent.clone();
        let worker = thread::spawn(move || driver.dispose());
        wait(&started);
        assert_disposing(&child);
        assert_disposing(&parent);
        assert!(busy(handle.dispose()));
        release.send(()).unwrap();
        worker.join().unwrap().unwrap();
        assert!(child.is_disposed() && parent.is_disposed());
        handle.dispose().unwrap();
        child.dispose().unwrap();
        parent.dispose().unwrap();
        assert_eq!(ran.load(Ordering::SeqCst), 1);
    });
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
        "second dispose must report ContextBusy while a cleanup runs"
    );

    release.send(()).unwrap();
    worker.join().unwrap();
    ctx.dispose().unwrap();
    assert!(matches!(ctx.effect(|| {}), Err(Error::ContextInactive)));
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
    assert!(matches!(ctx.effect(|| {}), Err(Error::ContextInactive)));
}

fn bounded(check: impl FnOnce() + Send + 'static) {
    let (done, result) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = done.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            check,
        )));
    });
    if let Err(panic) = result
        .recv_timeout(Duration::from_secs(15))
        .expect("lifecycle operation timed out")
    {
        std::panic::resume_unwind(panic);
    }
}

fn assert_disposing(ctx: &Context) {
    assert!(busy(ctx.dispose()));
    assert_eq!(ctx.state(), State::Disposing);
    assert!(!ctx.is_active());
    assert!(!ctx.is_disposed());
    assert!(matches!(ctx.effect(|| {}), Err(Error::ContextInactive)));
    assert!(matches!(
        ctx.effect_with(|_| -> fn() { panic!("setup must not run") }),
        Err(Error::ContextInactive)
    ));
    assert!(matches!(
        ctx.provide(Arc::new(Alpha { value: 1 })),
        Err(Error::ContextInactive)
    ));
    assert!(matches!(ctx.child(), Err(Error::ContextInactive)));
}

#[test]
fn unfinished_setup_and_immediate_cleanup_each_block_disposal() {
    for self_cancel in [false, true] {
        bounded(move || {
            let ctx = Context::new();
            let (events, log) = mpsc::sync_channel(4);
            let first = events.clone();
            ctx.effect(move || first.send("first").unwrap()).unwrap();
            let ran = Arc::new(AtomicUsize::new(0));
            let (setup, setting_up, finish_setup) = gate(ran.clone());
            let (cleanup, cleaning, finish_cleanup) = gate(ran.clone());
            let driver = ctx.clone();
            let immediate = events.clone();
            let worker = thread::spawn(move || {
                driver.effect_with(|handle| {
                    if self_cancel {
                        handle.dispose().unwrap();
                    }
                    setup();
                    assert!(handle.is_disposed());
                    handle.dispose().unwrap();
                    move || {
                        handle.dispose().unwrap();
                        cleanup();
                        immediate.send("immediate").unwrap();
                    }
                })
            });
            wait(&setting_up);
            ctx.effect(move || events.send("last").unwrap()).unwrap();
            assert_disposing(&ctx);
            assert_eq!(log.try_recv().unwrap(), "last");
            assert!(log.try_recv().is_err());
            finish_setup.send(()).unwrap();
            wait(&cleaning);
            assert_disposing(&ctx);
            assert!(log.try_recv().is_err());
            finish_cleanup.send(()).unwrap();
            let handle = worker.join().unwrap().unwrap();
            assert!(handle.is_disposed());
            ctx.dispose().unwrap();
            assert_eq!(ctx.state(), State::Disposed);
            assert_eq!(ran.load(Ordering::SeqCst), 2);
            assert_eq!(log.try_iter().collect::<Vec<_>>(), ["immediate", "first"]);
        });
    }
}

#[test]
fn immediate_cleanup_panic_allows_disposal_retry() {
    bounded(|| {
        let ctx = Context::new();
        let ran = Arc::new(AtomicUsize::new(0));
        let first = ran.clone();
        ctx.effect(move || {
            first.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
        let probe = ctx.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ctx.effect_with(|handle| {
                handle.dispose().unwrap();
                move || {
                    assert_disposing(&probe);
                    panic!("immediate cleanup failed");
                }
            })
        }));
        let panic = result.err().unwrap();
        assert_eq!(
            panic.downcast_ref::<&str>(),
            Some(&"immediate cleanup failed")
        );
        assert_eq!(ran.load(Ordering::SeqCst), 0);
        ctx.dispose().unwrap();
        assert!(ctx.is_disposed());
        assert_eq!(ran.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn committed_cleanup_reenters_and_excludes_cloned_handles() {
    bounded(|| {
        let ctx = Context::new();
        let ran = Arc::new(AtomicUsize::new(0));
        let (cleanup, started, release) = gate(ran.clone());
        let probe = ctx.clone();
        let handle = ctx
            .effect_with(|handle| {
                assert!(ctx.is_active());
                move || {
                    let weak = probe.downgrade();
                    assert!(!format!("{probe:?}").is_empty());
                    assert!(!format!("{weak:?}").is_empty());
                    assert!(!format!("{handle:?}").is_empty());
                    assert!(busy(handle.dispose()));
                    cleanup();
                }
            })
            .unwrap();
        assert_eq!(ran.load(Ordering::SeqCst), 0);
        let clone = handle.clone();
        let worker = thread::spawn(move || clone.dispose());
        wait(&started);
        assert!(!handle.is_disposed());
        assert!(busy(handle.dispose()));
        assert_disposing(&ctx);
        release.send(()).unwrap();
        worker.join().unwrap().unwrap();
        assert!(handle.is_disposed());
        handle.dispose().unwrap();
        ctx.dispose().unwrap();
        assert_eq!(ran.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn parent_retries_after_concurrent_child_teardown() {
    bounded(|| {
        let parent = Context::new();
        let (events, log) = mpsc::sync_channel(4);
        let first = events.clone();
        parent
            .effect(move || first.send("parent-first").unwrap())
            .unwrap();
        let child = parent.child().unwrap();
        let child_event = events.clone();
        let (cleanup, started, release) = gate(Arc::new(AtomicUsize::new(0)));
        child
            .effect(move || {
                cleanup();
                child_event.send("child").unwrap();
            })
            .unwrap();
        parent
            .effect(move || events.send("parent-last").unwrap())
            .unwrap();
        let driver = child.clone();
        let worker = thread::spawn(move || driver.dispose());
        wait(&started);
        assert_disposing(&parent);
        assert_eq!(child.state(), State::Disposing);
        assert_eq!(log.try_recv().unwrap(), "parent-last");
        assert!(log.try_recv().is_err());
        release.send(()).unwrap();
        worker.join().unwrap().unwrap();
        parent.dispose().unwrap();
        assert!(child.is_disposed() && parent.is_disposed());
        assert_eq!(
            log.try_iter().collect::<Vec<_>>(),
            ["child", "parent-first"]
        );
    });
}

#[test]
fn unregister_is_visible_across_threads_and_joined_views() {
    fn assert_missing(ctx: &Context) {
        assert!(matches!(ctx.get::<Alpha>(), Ok(None)));
        assert!(!ctx.has::<Alpha>().unwrap());
        assert!(matches!(
            ctx.require::<Alpha>(),
            Err(Error::MissingService { .. })
        ));
    }

    bounded(|| {
        let source = Context::new();
        let handle = source.provide(Arc::new(Alpha { value: 7 })).unwrap();
        let joined = Context::new();
        let link = joined.join(&source).unwrap();
        let prior = joined.require::<Alpha>().unwrap();
        let start = Barrier::new(2);
        thread::scope(|scope| {
            let writer = scope.spawn(|| {
                start.wait();
                handle.dispose().unwrap();
            });
            start.wait();
            if let Some(found) = joined.get::<Alpha>().unwrap() {
                assert!(Arc::ptr_eq(&found, &prior));
            }
            writer.join().unwrap();
        });
        assert_missing(&source);
        assert_missing(&joined);
        source.provide(Arc::new(Alpha { value: 8 })).unwrap();
        assert_eq!(source.require::<Alpha>().unwrap().value, 8);
        assert_eq!(joined.require::<Alpha>().unwrap().value, 8);
        assert_eq!(prior.value, 7);
        link.dispose().unwrap();
        assert_missing(&joined);
    });
}
