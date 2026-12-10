use std::{
    error::Error as StdError,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_trait::async_trait;
use futures::executor::block_on;
use parking_lot::Mutex;
use veynu::{Context, Dependency, Effect, Error, FiberState, Plugin, Service};

struct Svc {
    name: &'static str,
    value: u32,
}

impl Svc {
    fn new(name: &'static str, value: u32) -> Arc<Self> {
        Arc::new(Self { name, value })
    }
}

impl Service for Svc {
    fn name(&self) -> &str {
        self.name
    }
}

trait Greet: Service {
    fn greet(&self) -> &'static str;
}

struct Hello;

impl Service for Hello {
    fn name(&self) -> &str {
        "hello"
    }
}

impl Greet for Hello {
    fn greet(&self) -> &'static str {
        "hi"
    }
}

struct SetupFail {
    service: &'static str,
}

#[async_trait]
impl Plugin for SetupFail {
    fn name(&self) -> &str {
        "setup-fail"
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn StdError + Send + Sync>> {
        ctx.provide(Svc::new(self.service, 1))?;
        Err("boom".into())
    }
}

struct MissingDep {
    dep: &'static str,
    called: Arc<AtomicBool>,
}

#[async_trait]
impl Plugin for MissingDep {
    fn name(&self) -> &str {
        "missing-dep"
    }

    fn inject(&self) -> Vec<Dependency> {
        vec![Dependency::required(self.dep)]
    }

    async fn setup(&self, _ctx: &Context) -> Result<(), Box<dyn StdError + Send + Sync>> {
        self.called.store(true, Ordering::Relaxed);
        Ok(())
    }
}

struct SelfDispose;

#[async_trait]
impl Plugin for SelfDispose {
    fn name(&self) -> &str {
        "self-dispose"
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn StdError + Send + Sync>> {
        ctx.dispose().await;
        Ok(())
    }
}

#[test]
fn provide_then_get_and_duplicate() {
    let ctx = Context::new();
    ctx.provide(Svc::new("alpha", 7)).unwrap();
    assert_eq!(ctx.get::<Svc>("alpha").unwrap().value, 7);

    let err = ctx.provide(Svc::new("alpha", 8)).unwrap_err();
    assert!(matches!(err, Error::Duplicate(name) if name.as_str() == "alpha"));
    assert_eq!(ctx.get::<Svc>("alpha").unwrap().value, 7);
}

#[test]
fn provides_dyn_trait_object() {
    let ctx = Context::new();
    let service: Arc<dyn Greet> = Arc::new(Hello);
    ctx.provide(service).unwrap();

    let got = ctx.get::<dyn Greet>("hello").unwrap();
    assert_eq!(got.greet(), "hi");
}

#[test]
fn isolate_does_not_fall_back_to_global() {
    let ctx = Context::new();
    ctx.provide(Svc::new("svc", 1)).unwrap();
    assert_eq!(ctx.get::<Svc>("svc").unwrap().value, 1);

    let isolated = ctx.isolate("svc");
    assert!(isolated.get::<Svc>("svc").is_none());

    isolated.provide(Svc::new("svc", 2)).unwrap();
    assert_eq!(isolated.get::<Svc>("svc").unwrap().value, 2);
    assert_eq!(ctx.get::<Svc>("svc").unwrap().value, 1);
}

#[test]
fn child_dispose_removes_only_its_own_registration() {
    let ctx = Context::new();
    ctx.provide(Svc::new("parent", 1)).unwrap();

    let child = ctx.fork().unwrap();
    child.provide(Svc::new("child", 2)).unwrap();
    assert_eq!(ctx.get::<Svc>("child").unwrap().value, 2);

    block_on(child.dispose());

    assert!(ctx.get::<Svc>("child").is_none());
    assert_eq!(ctx.get::<Svc>("parent").unwrap().value, 1);
}

#[test]
fn parent_dispose_disposes_forked_child() {
    let ctx = Context::new();
    let child = ctx.fork().unwrap();
    assert_eq!(child.state(), FiberState::Active);

    block_on(ctx.dispose());

    assert_ne!(child.state(), FiberState::Active);
}

#[test]
fn effects_are_disposed_in_lifo_order() {
    let ctx = Context::new();
    let log = Arc::new(Mutex::new(Vec::new()));

    for id in 0..3 {
        let log = log.clone();
        block_on(ctx.effect(Effect::from_sync(move || log.lock().push(id)))).unwrap();
    }

    block_on(ctx.dispose());

    assert_eq!(*log.lock(), vec![2, 1, 0]);
}

#[test]
fn setup_failure_returns_setup_error_and_rolls_back() {
    let ctx = Context::new();
    let result = block_on(ctx.plugin(SetupFail { service: "temp" }));

    assert!(matches!(result, Err(Error::Setup { .. })));
    assert!(ctx.get::<Svc>("temp").is_none());
}

#[test]
fn missing_dependency_fails_before_setup() {
    let ctx = Context::new();
    let called = Arc::new(AtomicBool::new(false));

    let result = block_on(ctx.plugin(MissingDep {
        dep: "dep",
        called: called.clone(),
    }));

    assert!(matches!(result, Err(Error::Missing { .. })));
    assert!(!called.load(Ordering::Relaxed));
}

#[test]
fn plugin_disposing_itself_returns_closed() {
    let ctx = Context::new();
    let result = block_on(ctx.plugin(SelfDispose));

    assert!(matches!(result, Err(Error::Closed)));
    assert!(ctx.is_active());
}

#[test]
fn effect_after_dispose_runs_immediately() {
    let ctx = Context::new();
    block_on(ctx.dispose());

    let ran = Arc::new(AtomicBool::new(false));
    let flag = ran.clone();
    let result = block_on(ctx.effect(Effect::from_sync(move || {
        flag.store(true, Ordering::Relaxed)
    })));

    assert!(matches!(result, Err(Error::Closed)));
    assert!(ran.load(Ordering::Relaxed));
}

#[test]
fn closed_context_rejects_provide_and_fork() {
    let ctx = Context::new();
    block_on(ctx.dispose());

    assert!(matches!(
        ctx.provide(Svc::new("late", 1)),
        Err(Error::Closed)
    ));
    assert!(matches!(ctx.fork(), Err(Error::Closed)));
}
