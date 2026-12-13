use std::sync::Arc;

use veynu::{Context, Disposable, Error, Service, SmolStr};

struct Config(pub u32);

impl Service for Config {
    fn name() -> SmolStr {
        "config".into()
    }
}

struct Marker;

impl Service for Marker {
    fn name() -> SmolStr {
        "marker".into()
    }
}

#[test]
fn roots_clone_provide_duplicate_and_unregister() {
    let first = Context::new();
    let second = Context::default();
    first.provide(Arc::new(Config(1))).unwrap();
    second.provide(Arc::new(Config(2))).unwrap();
    assert_eq!(first.get::<Config>().unwrap().0, 1);
    assert_eq!(second.get::<Config>().unwrap().0, 2);

    let error = first.provide(Arc::new(Config(3))).err().unwrap();
    assert!(matches!(error, Error::DuplicateService(name) if name.as_str() == "config"));

    let handle: Disposable = first.provide(Arc::new(Marker)).unwrap();
    let clone = first.clone();
    assert!(clone == first);
    assert!(first != second);
    assert!(clone.get::<Marker>().is_some());
    handle.dispose().unwrap();
    handle.dispose().unwrap();
    assert!(clone.get::<Marker>().is_none());

    clone.dispose().unwrap();
    assert!(first.get::<Config>().is_none());
    assert_eq!(second.get::<Config>().unwrap().0, 2);
}

#[test]
fn fork_shares_scope_and_extend_gets_a_fresh_scope() {
    let parent = Context::new();
    parent.provide(Arc::new(Config(1))).unwrap();

    let child = parent.fork().unwrap();
    assert!(child != parent);
    assert_eq!(child.get::<Config>().unwrap().0, 1);
    child.provide(Arc::new(Marker)).unwrap();
    assert!(parent.get::<Marker>().is_some());
    child.dispose().unwrap();
    assert!(parent.get::<Marker>().is_none());
    assert_eq!(parent.get::<Config>().unwrap().0, 1);

    let extended = parent.extend().unwrap();
    assert!(extended != parent);
    assert!(extended.get::<Config>().is_none());
    extended.provide(Arc::new(Marker)).unwrap();
    assert!(parent.get::<Marker>().is_none());
    parent.dispose().unwrap();
    assert!(extended.get::<Marker>().is_none());
}

#[test]
fn join_snapshots_and_later_changes_do_not_propagate() {
    let source = Context::new();
    source.provide(Arc::new(Config(2))).unwrap();

    let receiver = Context::new();
    let view = receiver.join(&source).unwrap();
    assert!(view == receiver);
    assert_eq!(view.get::<Config>().unwrap().0, 2);
    receiver.join(&source).unwrap();
    assert_eq!(receiver.get::<Config>().unwrap().0, 2);

    source.provide(Arc::new(Marker)).unwrap();
    assert!(receiver.get::<Marker>().is_none());
    receiver.join(&source).unwrap();
    assert!(receiver.get::<Marker>().is_some());
}

#[test]
fn source_disposal_invalidates_joined_views() {
    let source = Context::new();
    let handle = source.provide(Arc::new(Config(4))).unwrap();
    let view = Context::new().join(&source).unwrap();
    assert_eq!(view.get::<Config>().unwrap().0, 4);

    handle.dispose().unwrap();
    assert!(source.get::<Config>().is_none());
    assert!(view.get::<Config>().is_none());

    let source = Context::new();
    source.provide(Arc::new(Config(5))).unwrap();
    let view = Context::new().join(&source).unwrap();
    assert_eq!(view.get::<Config>().unwrap().0, 5);
    source.dispose().unwrap();
    assert!(view.get::<Config>().is_none());
}

#[test]
fn join_conflict_is_all_or_none() {
    let receiver = Context::new();
    receiver.provide(Arc::new(Config(1))).unwrap();

    let source = Context::new();
    source.provide(Arc::new(Config(2))).unwrap();
    source.provide(Arc::new(Marker)).unwrap();

    let error = receiver.join(&source).err().unwrap();
    assert!(matches!(&error, Error::DuplicateService(name) if name.as_str() == "config"));
    assert_eq!(receiver.get::<Config>().unwrap().0, 1);
    assert!(receiver.get::<Marker>().is_none());
    assert!(source.get::<Marker>().is_some());
}

#[test]
fn weak_context_tracks_ownership_across_disposal() {
    let ctx = Context::new();
    let weak = ctx.downgrade();
    assert!(weak.upgrade().unwrap() == ctx);
    assert!(ctx.is_active());
    ctx.dispose().unwrap();
    assert!(!ctx.is_active());
    assert!(weak.upgrade().unwrap().is_disposed());
    drop(ctx);
    assert!(weak.upgrade().is_none());
    assert!(!format!("{weak:?}").is_empty());
}

#[test]
fn typed_lookups_check_type_and_joined_entry_liveness() {
    struct OtherConfig;
    impl Service for OtherConfig {
        fn name() -> SmolStr {
            Config::name()
        }
    }

    fn missing<S: Service>(ctx: &Context) {
        assert!(ctx.get::<S>().is_none());
        assert!(!ctx.has::<S>());
        assert!(
            matches!(ctx.require::<S>(), Err(Error::MissingService { name }) if name == Config::name())
        );
    }

    let source = Context::new();
    let handle = source.provide(Arc::new(Config(7))).unwrap();
    let joined = Context::new().join(&source).unwrap();
    for ctx in [&source, &joined] {
        assert!(ctx.has::<Config>());
        assert_eq!(ctx.require::<Config>().unwrap().0, 7);
        missing::<OtherConfig>(ctx);
    }
    handle.dispose().unwrap();
    for ctx in [&source, &joined] {
        missing::<Config>(ctx);
        missing::<OtherConfig>(ctx);
    }
}
