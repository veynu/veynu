# veynu

A runtime-free plugin and service container for Rust. It owns resource lifetimes and leaves scheduling to the host.

[![crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)

[English](README.md) | [简体中文](README.zh-CN.md)

## Features

- 🧩 Synchronous `provide`, visible immediately
- 🎯 Isolation by name, no fallback
- 🪄 `Rc<dyn Trait>` support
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
use std::{error::Error as StdError, rc::Rc};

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

#[async_trait(?Send)]
impl Plugin for Report {
    fn name(&self) -> &str {
        "report"
    }

    fn inject(&self) -> Vec<Dependency> {
        vec![Dependency::required("clock")]
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn StdError>> {
        // `inject` guarantees this is present, so a `None` here means the lookup name is wrong.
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
        app.provide(Rc::new(SystemClock) as Rc<dyn Clock>)?;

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
- **`Service`** — anything with `name()` that is `Any + 'static`. `Box<S>` and `Arc<S>` are covered.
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
| Repeated `dispose()` | A no-op once the fiber is not `Active`. |

`Error` variants: `Closed` / `Duplicate` / `Missing` / `Setup`.

## Design

- **No runtime.** veynu never spawns, blocks, or polls; you provide the executor.
- **No scheduling.** Start, stop, restart, ordering, and retries are host policies — see [`examples/app.rs`](examples/app.rs).
- **No cleanup in `Drop`, and no `Send`.** Disposal is always explicit and async, and everything stays on one thread.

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
