use std::{hint::black_box, sync::Arc, thread};

use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use veynu::{Context, Disposable, Service, SmolStr};

struct Svc;

impl Service for Svc {
    fn name() -> SmolStr {
        SmolStr::new_inline("svc")
    }
}

fn context_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("context");
    group.bench_function("new", |b| b.iter(|| black_box(Context::new())));
    let fixture = Context::new();
    fixture.provide(Arc::new(Svc)).expect("provide");
    group.bench_function("clone", |b| b.iter(|| black_box(fixture.clone())));
    group.bench_function("downgrade", |b| b.iter(|| black_box(fixture.downgrade())));
    let weak = fixture.downgrade();
    group.bench_function("upgrade", |b| b.iter(|| black_box(weak.upgrade())));
    group.bench_function("is_disposed", |b| {
        b.iter(|| black_box(fixture.is_disposed()))
    });
    group.bench_function("dispose_tree", |b| {
        b.iter_batched_ref(
            || {
                let root = Context::new();
                for _ in 0..8 {
                    let child = root.child().expect("child");
                    for _ in 0..4 {
                        let leaf = child.child().expect("child");
                        leaf.effect(|| {}).expect("effect");
                    }
                }
                root
            },
            |root| root.dispose().expect("dispose"),
            BatchSize::LargeInput,
        );
    });
    group.bench_function("child", |b| {
        b.iter_batched_ref(
            Context::new,
            |root| root.child().expect("child"),
            BatchSize::LargeInput,
        );
    });
    group.bench_function("isolate", |b| {
        b.iter_batched_ref(
            Context::new,
            |root| root.isolate().expect("isolate"),
            BatchSize::LargeInput,
        );
    });
    group.bench_function("fork", |b| {
        b.iter_batched_ref(
            Context::new,
            |root| root.fork().expect("fork"),
            BatchSize::LargeInput,
        );
    });
    group.finish();
}

fn service_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("service");
    let register = Context::new();
    group.bench_function("provide_dispose", |b| {
        b.iter(|| {
            let disposable = register.provide(Arc::new(Svc)).expect("provide");
            disposable.dispose().expect("dispose");
        });
    });
    let hit = Context::new();
    hit.provide(Arc::new(Svc)).expect("provide");
    group.bench_function("get_hit", |b| {
        b.iter(|| black_box(hit.get::<Svc>().expect("get").is_some()));
    });
    let miss = Context::new();
    group.bench_function("get_miss", |b| {
        b.iter(|| black_box(miss.get::<Svc>().expect("get").is_some()));
    });
    group.bench_function("has_hit", |b| b.iter(|| black_box(hit.has::<Svc>())));
    group.bench_function("has_miss", |b| b.iter(|| black_box(miss.has::<Svc>())));
    group.bench_function("require_hit", |b| {
        b.iter(|| black_box(hit.require::<Svc>()))
    });
    group.bench_function("require_miss", |b| {
        b.iter(|| black_box(miss.require::<Svc>()))
    });
    const WORKERS: u64 = 4;
    const READS: u64 = 16_384;
    group.throughput(Throughput::Elements(WORKERS * READS));
    group.bench_function("concurrent_get", |b| {
        b.iter(|| {
            thread::scope(|scope| {
                for _ in 0..WORKERS {
                    scope.spawn(|| {
                        for _ in 0..READS {
                            black_box(hit.get::<Svc>().expect("get").is_some());
                        }
                    });
                }
            });
        });
    });
    group.finish();
}

fn scope_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("scope");
    let provider = Context::new();
    provider.provide(Arc::new(Svc)).expect("provide");
    group.bench_function("extend_first", |b| {
        b.iter_batched_ref(
            Context::new,
            |consumer| consumer.extend(&provider).expect("extend"),
            BatchSize::LargeInput,
        );
    });
    let extended = Context::new();
    extended.extend(&provider).expect("extend");
    group.bench_function("extend_repeat", |b| {
        b.iter(|| black_box(extended.extend(&provider).expect("extend")));
    });
    group.bench_function("join_first", |b| {
        b.iter_batched_ref(
            Context::new,
            |consumer| consumer.join(&provider).expect("join"),
            BatchSize::LargeInput,
        );
    });
    let consumer = Context::new();
    group.bench_function("join_repeat", |b| {
        b.iter(|| {
            let link = consumer.join(&provider).expect("join");
            black_box(&link);
            link.dispose().expect("dispose");
        });
    });
    group.finish();
}

fn effect_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("effect");
    let ctx = Context::new();
    group.bench_function("single", |b| {
        b.iter(|| {
            let disposable = ctx.effect(|| {}).expect("effect");
            disposable.dispose().expect("dispose");
        });
    });
    group.bench_function("effect_with", |b| {
        b.iter(|| {
            let disposable = ctx.effect_with(|_| || {}).expect("effect_with");
            disposable.dispose().expect("dispose");
        });
    });
    group.bench_function("early_self_cancel", |b| {
        b.iter(|| {
            ctx.effect_with(|handle| {
                handle.dispose().expect("dispose");
                || {}
            })
            .expect("effect_with")
        });
    });
    group.bench_function("is_disposed", |b| {
        let disposable = ctx.effect(|| {}).expect("effect");
        b.iter(|| black_box(disposable.is_disposed()));
        disposable.dispose().expect("dispose");
    });
    group.throughput(Throughput::Elements(1024));
    group.bench_function("batch", |b| {
        b.iter(|| {
            let handles: Vec<Disposable> = (0..1024)
                .map(|_| ctx.effect(|| {}).expect("effect"))
                .collect();
            for handle in handles {
                handle.dispose().expect("dispose");
            }
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    context_benches,
    service_benches,
    scope_benches,
    effect_benches
);
criterion_main!(benches);
