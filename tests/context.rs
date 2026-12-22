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
    assert_eq!(first.get::<Config>().unwrap().unwrap().0, 1);
    assert_eq!(second.get::<Config>().unwrap().unwrap().0, 2);

    let error = first.provide(Arc::new(Config(3))).err().unwrap();
    assert!(matches!(error, Error::DuplicateService(name) if name.as_str() == "config"));

    let handle: Disposable = first.provide(Arc::new(Marker)).unwrap();
    let clone = first.clone();
    assert!(clone == first);
    assert!(first != second);
    assert!(clone.get::<Marker>().unwrap().is_some());
    handle.dispose().unwrap();
    handle.dispose().unwrap();
    assert!(clone.get::<Marker>().unwrap().is_none());

    clone.dispose().unwrap();
    assert!(first.get::<Config>().unwrap().is_none());
    assert_eq!(second.get::<Config>().unwrap().unwrap().0, 2);
}

#[test]
fn child_shares_scope_and_isolate_gets_a_fresh_scope() {
    let parent = Context::new();
    parent.provide(Arc::new(Config(1))).unwrap();

    let child = parent.child().unwrap();
    assert!(child != parent);
    assert_eq!(child.get::<Config>().unwrap().unwrap().0, 1);
    child.provide(Arc::new(Marker)).unwrap();
    assert!(parent.get::<Marker>().unwrap().is_some());
    child.dispose().unwrap();
    assert!(parent.get::<Marker>().unwrap().is_none());
    assert_eq!(parent.get::<Config>().unwrap().unwrap().0, 1);

    let isolated = parent.isolate().unwrap();
    assert!(isolated != parent);
    assert!(isolated.get::<Config>().unwrap().is_none());
    isolated.provide(Arc::new(Marker)).unwrap();
    assert!(parent.get::<Marker>().unwrap().is_none());

    let forked = parent.fork().unwrap();
    assert!(forked != parent);
    assert_eq!(forked.get::<Config>().unwrap().unwrap().0, 1);
    assert!(forked.get::<Marker>().unwrap().is_none());
    parent.provide(Arc::new(Marker)).unwrap();
    assert!(forked.get::<Marker>().unwrap().is_none());

    parent.dispose().unwrap();
    assert!(isolated.get::<Marker>().unwrap().is_none());
}

#[test]
fn join_links_the_target_scope_and_extend_snapshots() {
    let source = Context::new();
    source.provide(Arc::new(Config(2))).unwrap();
    let receiver = Context::new();
    receiver.provide(Arc::new(Config(1))).unwrap();
    let link = receiver.join(&source).unwrap();
    assert!(
        matches!(receiver.get::<Config>(), Err(Error::DuplicateService(name)) if name.as_str() == "config")
    );
    let own = receiver.join(&receiver).unwrap();
    assert!(matches!(
        receiver.get::<Config>(),
        Err(Error::DuplicateService(_))
    ));
    own.dispose().unwrap();
    link.dispose().unwrap();
    assert_eq!(receiver.require::<Config>().unwrap().0, 1);

    let snapshot = Context::new().extend(&source).unwrap();
    assert_eq!(snapshot.extend(&source).unwrap(), snapshot);
    assert_eq!(snapshot.require::<Config>().unwrap().0, 2);

    let bare = Context::new();
    let bare_link = bare.join(&source).unwrap();
    assert_eq!(bare.require::<Config>().unwrap().0, 2);
    bare.provide(Arc::new(Marker)).unwrap();
    assert!(bare.has::<Marker>().unwrap());
    assert!(!source.has::<Marker>().unwrap());
    assert!(!receiver.has::<Marker>().unwrap());
    assert!(!snapshot.has::<Marker>().unwrap());

    let target = Context::new();
    target.provide(Arc::new(Marker)).unwrap();
    let linked = Context::new();
    let held = linked.join(&target).unwrap();
    assert!(linked.has::<Marker>().unwrap());
    assert!(!linked.fork().unwrap().has::<Marker>().unwrap());
    assert!(
        !Context::new()
            .extend(&linked)
            .unwrap()
            .has::<Marker>()
            .unwrap()
    );
    assert!(target.has::<Marker>().unwrap());

    bare_link.dispose().unwrap();
    assert!(!bare.has::<Config>().unwrap());
    held.dispose().unwrap();
    assert!(!linked.has::<Marker>().unwrap());

    source.dispose().unwrap();
    assert!(!snapshot.has::<Config>().unwrap());
}

#[test]
fn join_link_is_weak_and_removed_on_dispose() {
    let source = Context::new();
    let registration = source.provide(Arc::new(Config(4))).unwrap();
    let owner = Context::new();
    owner.provide(Arc::new(Config(1))).unwrap();
    let link = owner.join(&source).unwrap();
    assert!(
        matches!(owner.get::<Config>(), Err(Error::DuplicateService(name)) if name.as_str() == "config")
    );

    registration.dispose().unwrap();
    assert!(source.get::<Config>().unwrap().is_none());
    assert_eq!(owner.require::<Config>().unwrap().0, 1);

    let first = Context::new();
    let first_marker = first.provide(Arc::new(Marker)).unwrap();
    let second = Context::new();
    second.provide(Arc::new(Marker)).unwrap();
    let early = owner.join(&first).unwrap();
    let again = owner.join(&first).unwrap();
    let late = owner.join(&second).unwrap();
    assert!(matches!(
        owner.get::<Marker>(),
        Err(Error::DuplicateService(_))
    ));
    early.dispose().unwrap();
    assert!(matches!(
        owner.get::<Marker>(),
        Err(Error::DuplicateService(_))
    ));
    first_marker.dispose().unwrap();
    assert!(owner.has::<Marker>().unwrap());
    late.dispose().unwrap();
    assert!(!owner.has::<Marker>().unwrap());
    again.dispose().unwrap();
    assert!(!first.has::<Marker>().unwrap());
    assert!(second.has::<Marker>().unwrap());

    let transit = Context::new();
    transit.provide(Arc::new(Config(6))).unwrap();
    let transit_link = first.join(&transit).unwrap();
    assert_eq!(first.require::<Config>().unwrap().0, 6);
    let via = Context::new();
    let via_link = via.join(&first).unwrap();
    assert!(via.get::<Config>().unwrap().is_none());
    transit_link.dispose().unwrap();
    assert!(!first.has::<Config>().unwrap());
    via_link.dispose().unwrap();

    source.dispose().unwrap();
    let disposed = owner.join(&source).unwrap();
    assert_eq!(owner.require::<Config>().unwrap().0, 1);
    let weak = source.downgrade();
    let retained = Context::new();
    let retained_link = retained.join(&source).unwrap();
    drop(source);
    assert!(weak.upgrade().is_none());
    assert!(!retained.has::<Config>().unwrap());
    drop(link);
    drop(disposed);
    assert!(!retained.has::<Config>().unwrap());

    let kept = Context::new();
    kept.provide(Arc::new(Marker)).unwrap();
    let viewer = Context::new();
    drop(viewer.join(&kept).unwrap());
    assert!(viewer.has::<Marker>().unwrap());

    let keep = Context::new();
    keep.provide(Arc::new(Config(7))).unwrap();
    let holder = Context::new();
    let holder_link = holder.join(&keep).unwrap();
    assert_eq!(holder.require::<Config>().unwrap().0, 7);
    let clone = holder.clone();
    holder.dispose().unwrap();
    assert!(holder_link.is_disposed());
    assert!(!clone.has::<Config>().unwrap());
    drop(retained_link);
    retained.dispose().unwrap();
    owner.dispose().unwrap();
}

#[test]
fn extend_conflict_is_all_or_none() {
    let receiver = Context::new();
    receiver.provide(Arc::new(Config(1))).unwrap();

    let source = Context::new();
    source.provide(Arc::new(Config(2))).unwrap();
    source.provide(Arc::new(Marker)).unwrap();

    let error = receiver.extend(&source).err().unwrap();
    assert!(matches!(&error, Error::DuplicateService(name) if name.as_str() == "config"));
    assert_eq!(receiver.get::<Config>().unwrap().unwrap().0, 1);
    assert!(receiver.get::<Marker>().unwrap().is_none());
    assert!(source.get::<Marker>().unwrap().is_some());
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
        assert!(matches!(ctx.get::<S>(), Ok(None)));
        assert!(!ctx.has::<S>().unwrap());
        assert!(
            matches!(ctx.require::<S>(), Err(Error::MissingService { name }) if name == Config::name())
        );
    }

    let source = Context::new();
    let handle = source.provide(Arc::new(Config(7))).unwrap();
    let receiver = Context::new();
    let link = receiver.join(&source).unwrap();
    for ctx in [&source, &receiver] {
        assert!(ctx.has::<Config>().unwrap());
        assert_eq!(ctx.require::<Config>().unwrap().0, 7);
        missing::<OtherConfig>(ctx);
    }
    let shadow = receiver.provide(Arc::new(OtherConfig)).unwrap();
    assert!(matches!(
        receiver.get::<Config>(),
        Err(Error::DuplicateService(_))
    ));
    assert!(matches!(
        receiver.has::<OtherConfig>(),
        Err(Error::DuplicateService(_))
    ));
    shadow.dispose().unwrap();
    assert_eq!(receiver.require::<Config>().unwrap().0, 7);
    missing::<OtherConfig>(&receiver);
    handle.dispose().unwrap();
    for ctx in [&source, &receiver] {
        missing::<Config>(ctx);
        missing::<OtherConfig>(ctx);
    }
    link.dispose().unwrap();
}
