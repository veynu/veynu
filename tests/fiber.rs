use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use smol_str::SmolStr;
use veynu::{Context, Error, Service};

struct Token {
    value: u32,
}

impl Service for Token {
    fn name() -> SmolStr {
        "token".into()
    }
}

fn push(log: &Arc<Mutex<Vec<&'static str>>>, tag: &'static str) -> impl FnOnce() + Send + 'static {
    let log = log.clone();
    move || log.lock().unwrap().push(tag)
}

#[test]
fn dispose_runs_effects_and_children_lifo() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let root = Context::new();
    root.effect(push(&log, "root-first")).unwrap();
    let child = root.fork().unwrap();
    child.effect(push(&log, "child")).unwrap();
    let grandchild = child.fork().unwrap();
    grandchild.effect(push(&log, "grandchild")).unwrap();
    root.effect(push(&log, "root-last")).unwrap();

    drop(grandchild);
    drop(child);
    root.dispose().unwrap();

    assert_eq!(
        *log.lock().unwrap(),
        vec!["root-last", "grandchild", "child", "root-first"]
    );
    assert!(matches!(root.effect(|| {}), Err(Error::FiberDisposed)));
}

#[test]
fn child_dispose_detaches_and_parent_stays_usable() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let parent = Context::new();
    parent.effect(push(&log, "parent")).unwrap();
    let child = parent.fork().unwrap();
    child.effect(push(&log, "child")).unwrap();

    child.dispose().unwrap();
    assert_eq!(*log.lock().unwrap(), vec!["child"]);

    parent.provide(Arc::new(Token { value: 1 })).unwrap();
    assert_eq!(parent.get::<Token>().unwrap().value, 1);

    parent.dispose().unwrap();
    assert_eq!(*log.lock().unwrap(), vec!["child", "parent"]);
    assert!(parent.get::<Token>().is_none());
}

#[test]
fn disposable_handles_are_idempotent_and_stale_slots_stay_inert() {
    let ctx = Context::new();
    let ran = Arc::new(AtomicUsize::new(0));
    let flag = ran.clone();
    let handle = ctx
        .effect(move || {
            flag.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
    handle.clone().dispose().unwrap();
    handle.dispose().unwrap();
    handle.dispose().unwrap();
    assert_eq!(ran.load(Ordering::SeqCst), 1);

    let stale: Vec<_> = (0..64)
        .map(|_| {
            let slot = ctx.effect(|| {}).unwrap();
            slot.dispose().unwrap();
            slot
        })
        .collect();
    let live_ran = Arc::new(AtomicUsize::new(0));
    let flag = live_ran.clone();
    let live = ctx
        .effect(move || {
            flag.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
    for handle in &stale {
        handle.dispose().unwrap();
    }
    assert_eq!(live_ran.load(Ordering::SeqCst), 0);
    live.dispose().unwrap();
    assert_eq!(live_ran.load(Ordering::SeqCst), 1);

    let service = ctx.provide(Arc::new(Token { value: 2 })).unwrap();
    assert_eq!(ctx.get::<Token>().unwrap().value, 2);
    service.dispose().unwrap();
    service.dispose().unwrap();
    assert!(ctx.get::<Token>().is_none());
    ctx.dispose().unwrap();
}

#[test]
fn panicking_cleanup_is_skipped_until_retry() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let ctx = Context::new();
    ctx.effect(push(&log, "first")).unwrap();
    let ran = Arc::new(AtomicUsize::new(0));
    let flag = ran.clone();
    ctx.effect(move || {
        flag.fetch_add(1, Ordering::SeqCst);
        panic!("cleanup exploded");
    })
    .unwrap();
    ctx.effect(push(&log, "last")).unwrap();

    assert!(catch_unwind(AssertUnwindSafe(|| ctx.dispose())).is_err());
    assert_eq!(*log.lock().unwrap(), vec!["last"]);

    ctx.dispose().unwrap();
    assert_eq!(*log.lock().unwrap(), vec!["last", "first"]);
    assert_eq!(ran.load(Ordering::SeqCst), 1);
}

#[test]
fn dropping_context_runs_nothing_and_disposed_rejects_registration() {
    let ran = Arc::new(AtomicUsize::new(0));
    let dropped = Context::new();
    let flag = ran.clone();
    let handle = dropped
        .effect(move || {
            flag.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
    drop(dropped);
    handle.dispose().unwrap();
    handle.dispose().unwrap();
    assert_eq!(ran.load(Ordering::SeqCst), 0);

    let ctx = Context::new();
    ctx.dispose().unwrap();
    assert!(matches!(ctx.effect(|| {}), Err(Error::FiberDisposed)));
    assert!(matches!(
        ctx.provide(Arc::new(Token { value: 1 })),
        Err(Error::FiberDisposed)
    ));
    assert!(matches!(ctx.fork(), Err(Error::FiberDisposed)));
    assert!(matches!(ctx.extend(), Err(Error::FiberDisposed)));
    ctx.dispose().unwrap();
}
