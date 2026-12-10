# veynu

A runtime-free plugin and service container for Rust. It owns resource lifetimes and leaves scheduling to the host.

[![crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)

[English](README.md) | [简体中文](README.zh-CN.md)

## Features

- 🧩 Synchronous `provide`, visible immediately
- 🎯 Isolation by name, no fallback
- 🪄 `Arc<dyn Trait>` support
- 🧹 Explicit async `dispose`, LIFO cleanup
- 🚫 No async runtime required

## Installation

```toml
[dependencies]
veynu = "0.1"
async-trait = "0.1"

[dev-dependencies]
futures = "0.3"
```

## Quick Start

```rust
use std::{error::Error as StdError, sync::Arc};

use async_trait::async_trait;
use futures::executor::block_on;
use veynu::{Context, Dependency, Effect, Plugin, Service};

trait Clock: Service {
    fn now(&self) -> u32;
}

struct SystemClock;

impl Service for SystemClock {
    fn name(&self) -> &str {
        "clock"
    }
}

impl Clock for SystemClock {
    fn now(&self) -> u32 {
        42
    }
}

struct Report;

#[async_trait]
impl Plugin for Report {
    fn name(&self) -> &str {
        "report"
    }

    fn inject(&self) -> Vec<Dependency> {
        vec![Dependency::required("clock")]
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn StdError + Send + Sync>> {
        // `inject` is checked before setup, but a concurrent disposal may still remove the service.
        let clock = ctx.get::<dyn Clock>("clock").ok_or("clock missing")?;
        // Cleanup registered here runs when this child context is disposed.
        ctx.effect(Effect::from_sync(|| println!("report closed")))
            .await?;
        println!("report sees clock = {}", clock.now());
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn StdError>> {
    block_on(async {
        let app = Context::new();
        app.provide(Arc::new(SystemClock) as Arc<dyn Clock>)?;

        let report = app.plugin(Report).await?;
        println!("state = {:?}", report.state());

        report.dispose().await;
        app.dispose().await;
        Ok(())
    })
}
```

Output:

```text
report sees clock = 42
state = Active
report closed
```

## Concepts

- **`Context`** — the handle you work with: a service table plus a fiber. `new()` creates a root, `fork()` adds a child that dies with its parent, `isolate(name)` opens a slot that shadows the global table, `root()` returns to the root fiber.
- **`Service`** — anything with `name()` that is `Any + Send + Sync + 'static`. `Box<S>` and `Arc<S>` are covered.
- **`Plugin`** — `name()` plus optional `inject()` dependencies and an async `setup()` that receives a fresh child context.
- **`Dependency`** — a service name with a mode: `required()` fails mounting when absent, `optional()` never blocks.
- **`Effect`** — cleanup attached to a fiber, via `from_sync` or `from_future`. `Context::effect` returns a `Disposable`.

Full API on [docs.rs](https://docs.rs/veynu).

## Lifecycle

| Rule | Behavior |
| --- | --- |
| Cleanup order | Effects run in **reverse** registration order (LIFO). |
| Parent and child | Disposing a parent disposes its forked children. |
| Setup failure | The child context is disposed, so everything `setup` registered is rolled back. |
| Effect on a closed context | The cleanup runs immediately and `effect()` returns `Error::Closed`. |
| `dispose()` on `root()` | Disposes the entire tree, since it targets the root fiber. |
| Repeated `dispose()` | A no-op once the fiber is not `Active`; a concurrent second call does not wait for the first to finish. |

`Error` variants: `Closed` / `Duplicate` / `Missing` / `Setup`.

## Design

- **No executor.** veynu never spawns or calls `block_on`; the host drives every async call. Short `parking_lot::Mutex` critical sections may block briefly.
- **No scheduling.** Start, stop, restart, ordering, and retries are host policies — see [`examples/app.rs`](examples/app.rs).
- **No cleanup in `Drop`.** Disposal is always explicit and async. `Context`, `Effect`, `Disposable`, `Error`, and plugin values are `Send + Sync`; setup and disposal futures are `Send`.

## Example

See [`examples/app.rs`](examples/app.rs) for a small host that drives mounting and shutdown itself.

```console
$ cargo run --example app
config started
db started
db closed
db stopped
db started
mail failed: plugin `mail` requires missing service `smtp`
db closed
```

## License

MIT — see [LICENSE](LICENSE).
