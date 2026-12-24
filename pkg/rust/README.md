# Veynu Rust

Veynu provides thread-safe service scopes and synchronous resource cleanup in Rust. It requires no async runtime.

[![Crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)
[![MITNC 1.0 license](https://img.shields.io/badge/license-MITNC%201.0-blue.svg)](https://github.com/veynu/veynu/blob/main/LICENSE)

[English](https://github.com/veynu/veynu/blob/main/pkg/rust/README.md) | [简体中文](https://github.com/veynu/veynu/blob/main/pkg/rust/README.zh-CN.md) | [Project home](https://github.com/veynu/veynu)

## Installation

Requires Rust 1.95 or later.

```sh
cargo add veynu
```

## Usage

Register a configuration service in the app. An isolated context can see it only after `join` links the scopes. Disposing the registration removes the service from both views.

```rust
use std::{error::Error, sync::Arc};

use veynu::{Context, Service, SmolStr};

struct Config;

impl Service for Config {
    fn name() -> SmolStr {
        "config".into()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let app = Context::new();
    let registration = app.provide(Arc::new(Config))?;

    let isolated = app.isolate()?;
    assert!(isolated.get::<Config>()?.is_none());

    let link = isolated.join(&app)?;
    assert!(isolated.get::<Config>()?.is_some());

    registration.dispose()?;
    assert!(isolated.get::<Config>()?.is_none());

    link.dispose()?;

    app.dispose()?;
    Ok(())
}
```

From the repository root, run [`cargo run --example app`](https://github.com/veynu/veynu/blob/main/pkg/rust/examples/app.rs) to see how `effect` registers a cleanup.

## Scopes and lifetimes

Each `Context` has a Scope that determines which services you can see and a Lifetime that tracks registrations and cleanup. You can dispose of each child independently. Disposing the parent cleans up the remaining children.

| Operation | Visibility | Ownership |
| --- | --- | --- |
| `clone` | Same Scope and services | Same Lifetime |
| `child` | Parent Scope | New Lifetime owns its registrations |
| `isolate` | Fresh empty Scope | New Lifetime owns its registrations |
| `extend` | Weak references to the source scope’s live local registrations | Cleanup stays with the original Lifetime |
| `fork` | Independent snapshot of the current scope’s live local registrations | New Lifetime owns its registrations. Imports keep the original cleanup |
| `join` | Local services plus the local services of directly linked scopes | The receiver’s Lifetime cleans up new registrations and the link |

Both `extend` and `fork` exclude services visible only through `join`. Importing the same registration twice with `extend` has no effect. If a name maps to a different active registration, the whole `extend` fails and the receiver stays unchanged. Services added to the source scope later are not imported. Use `fork` for an isolated snapshot or `join` for live access to the target Scope.

`receiver.join(&target)` registers one link from the receiver's Scope to the target Scope and returns a `Disposable` for it. The receiver must be active. The target Lifetime need not be. Lookups combine the receiver's own live services with the local services of each directly linked scope, without following further links. Registrations stay local to the context that makes them.

Each call adds an independent link, and linking the same scope has no visible effect. Clones and children sharing the receiver’s Scope see the link. The receiver’s Lifetime removes it on disposal. Dropping the returned handle leaves the link active. `Disposable::dispose` removes only that link. The target Scope is held weakly. A lookup that sees two distinct live registrations with the same name returns `Error::DuplicateService`. Disposing either registration resolves it.

## Service lookup

`get` returns `Result<Option<_>>`, `has` returns `Result<bool>`, and `require` returns `Error::MissingService` on a miss. All support concrete services and `Arc<dyn Trait>`. Two distinct live registrations sharing a name, even of different types, make the lookup return `Error::DuplicateService`, while the same registration reached several ways counts once.

A lookup that overlaps unregistration may still return an `Arc`. Once unregistration finishes, the entry disappears from local, imported, and linked views. Previously acquired `Arc`s remain valid.

## State and cleanup

- `Context::state` snapshots `Active`, `Disposing`, or `Disposed`. `Context::is_active` is true only for `Active`, and `Context::is_disposed` is true only for `Disposed`.
- `downgrade` creates a `WeakContext`. `upgrade` succeeds while both the Scope and the Lifetime exist, even after disposal.

Call `Context::dispose` explicitly to run cleanups in reverse registration order. Dropping a `Context` runs no cleanup callbacks. After disposal, the Scope still allows lookups of services owned by other Lifetimes.

`effect` registers a cleanup directly. `effect_with` reserves its place before calling setup with a `Disposable`. Dropping a `Disposable` leaves the registration in place. Call `Disposable::dispose` to cancel a pending reservation or run a committed effect’s cleanup.

Both `Disposable::dispose` and `Context::dispose` can cancel a reservation without waiting for setup. If cancellation or context teardown wins, `effect_with` runs the returned cleanup immediately, exactly once, and returns a spent handle. A setup panic propagates and rolls back only the reservation. Registrations made inside setup remain independent.

`Disposable::is_disposed` becomes `true` when the registration is cancelled or removed, or when its owning Lifetime is dropped. Repeated cancellation succeeds even during teardown. While a committed effect’s cleanup is running, the effect still counts as registered and `is_disposed` returns `false`. This does not guarantee that the resource is still usable.

`Context::dispose` succeeds and the context reaches `Disposed` only after all setup and cleanup callbacks in the context and its descendants have ended. Disposal does not wait for external callbacks or background tasks unless the registered cleanup waits for them.

If setup or cleanup is still running, even for a cancelled registration, disposal stops before earlier registrations and returns `ContextBusy` without waiting. The context stays `Disposing` and rejects registrations. Retry `Context::dispose` after the callback ends. A panicking cleanup is consumed and skipped on retry.

## Errors

`thiserror` errors are always available. `miette` diagnostics are off by default. Add `features = ["miette"]` to the `veynu` dependency to enable them.

## Contributing

Bug reports are welcome through [GitHub Issues](https://github.com/veynu/veynu/issues).

## License

[MITNC 1.0 (MIT + NO CLAUDE)](https://github.com/the-shop/mitnc) — see [LICENSE](https://github.com/veynu/veynu/blob/main/LICENSE).
