use std::{hint::black_box, sync::Arc};

use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use smol_str::SmolStr;
use veynu::{Context, Disposable, Service};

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
    group.bench_function("fork", |b| {
        b.iter_batched_ref(
            Context::new,
            |root| root.fork().expect("fork"),
            BatchSize::LargeInput,
        );
    });
    group.bench_function("extend", |b| {
        b.iter_batched_ref(
            Context::new,
            |root| root.extend().expect("extend"),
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
        b.iter(|| black_box(hit.get::<Svc>().is_some()));
    });
    let miss = Context::new();
    group.bench_function("get_miss", |b| {
        b.iter(|| black_box(miss.get::<Svc>().is_some()));
    });
    group.finish();
}

fn scope_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("scope");
    let provider = Context::new();
    provider.provide(Arc::new(Svc)).expect("provide");
    group.bench_function("join_first", |b| {
        b.iter_batched_ref(
            Context::new,
            |consumer| consumer.join(&provider).expect("join"),
            BatchSize::LargeInput,
        );
    });
    let consumer = Context::new();
    consumer.join(&provider).expect("join");
    group.bench_function("join_repeat", |b| {
        b.iter(|| black_box(consumer.join(&provider).expect("join")));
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
