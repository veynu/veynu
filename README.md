# veynu

A lightweight, thread-safe Rust library for scope isolation and resource lifecycle management, independent of any async runtime.

[![Crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)
[![MIT license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [简体中文](README.zh-CN.md)

## Introduction

`Context` combines a Scope with a Lifetime. A Scope decides what is visible, and a Lifetime decides what is owned and when it is cleaned up. Cloning a Context shares both. `child` shares the Scope but creates a new Lifetime, so a child sees the same services while cleaning up its own registrations independently. `isolate` creates a fresh Scope under a new Lifetime and starts empty. `extend` imports a snapshot of another scope's currently live services as weak references, while `fork` combines isolation with such a snapshot. `join` links another scope into the receiver for live lookup and returns a `Disposable` that owns the link. Disposing a child releases only its own registrations, and a parent disposing later cleans up the children still registered.

## Getting Started

Run [`cargo run --example app`](pkg/rust/examples/app.rs) for a minimal effect demo. The snippet below walks through scope isolation.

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

## Features

- Isolate services with `isolate`, snapshot them with `fork` or `extend`, and link another scope for live lookup with `join`
- Child, isolated, and forked children dispose separately, the parent cleans up the rest
- `get` returns `Result<Option<_>>`, `has` returns `Result<bool>`, and `require` returns `Error::MissingService` on a miss. All support concrete services and `Arc<dyn Trait>`. Two distinct live registrations sharing a name, even of different types, make the lookup return `Error::DuplicateService`, while the same registration reached several ways counts once.
- `downgrade` creates a `WeakContext`. `upgrade` succeeds while both the Scope and the Lifetime exist, even after disposal.
- `Context::state` snapshots `Active`, `Disposing`, or `Disposed`. `Context::is_active` is true only for `Active`, and `Context::is_disposed` is true only for `Disposed`.
- Thread-safe contexts with synchronous operations
- `thiserror` errors are always available. `miette` diagnostics are off by default. Add `features = ["miette"]` to the `veynu` dependency to enable them.

### Scopes

| Operation | Visibility | Ownership |
| --- | --- | --- |
| `clone` | Same Scope and services | Same Lifetime |
| `child` | Parent Scope | New Lifetime owns its registrations |
| `isolate` | Fresh empty Scope | New Lifetime owns its registrations |
| `extend` | Snapshot of the source's currently live services as weak references | Cleanup stays with the original Lifetime |
| `fork` | Independent snapshot of the current Scope's live services | New Lifetime owns its registrations; imports keep the original cleanup |
| `join` | Local services plus the local services of directly linked scopes | The receiver's Lifetime owns new registrations and the link |

Importing the same registration twice with `extend` has no effect. If a name maps to a different active registration, the whole `extend` fails and the receiver stays unchanged. Services added to the source scope later are not imported; use `fork` for an isolated snapshot or `join` for live access to the target Scope.

`receiver.join(&target)` registers one link from the receiver's Scope to the target Scope and returns a `Disposable` for it. The receiver must be active; the target Lifetime need not be. Lookups combine the receiver's own live services with the local services of each directly linked scope, without following further links. Registrations stay local to the context that makes them. Each call adds an independent link, and linking the same scope has no visible effect. Links belong to the receiver's shared Scope and Lifetime, so clones and children observe them and disposing the Lifetime removes them. Dropping the returned handle leaves the link active; `Disposable::dispose` removes only that link. The target Scope is held weakly. A lookup that sees two distinct live registrations with the same name returns `Error::DuplicateService`; disposing either registration resolves it.

A lookup that overlaps unregistration may still return an `Arc` if it finds the entry active. Once unregistration completes, subsequent lookups in the original scope, in any scope that imported the registration, and in any scope that links the scope holding it miss that entry. Previously acquired `Arc`s remain valid.

Call `Context::dispose` explicitly to run cleanups in reverse registration order. Dropping a `Context` runs no cleanup callbacks. After disposal, the Scope still allows lookups of services owned by other Lifetimes. A `WeakContext` can still upgrade while both the Scope and Lifetime live.

`effect` registers a cleanup directly. `effect_with` reserves its place before calling setup with a `Disposable`. Dropping a `Disposable` leaves the registration in place. Call `Disposable::dispose` to cancel a pending reservation or run a committed effect’s cleanup.

Both `Disposable::dispose` and `Context::dispose` can cancel a reservation without waiting for setup. If cancellation or context teardown wins, `effect_with` runs the returned cleanup immediately, exactly once, and returns a spent handle. A setup panic propagates and rolls back only the reservation. Registrations made inside setup remain independent.

`Disposable::is_disposed` becomes `true` when the registration is cancelled or removed, or when its owning Lifetime is dropped. Repeated cancellation succeeds even during teardown. While a committed effect’s cleanup is running, the effect still counts as registered and `is_disposed` returns `false`. This does not guarantee that the resource is still usable.

`Context::dispose` succeeds and the context reaches `Disposed` only after all setup and cleanup callbacks in the context and its descendants have ended. Disposal does not wait for external callbacks or background tasks unless the registered cleanup waits for them.

If setup or cleanup is still running, even for a cancelled registration, disposal stops before earlier registrations and returns `ContextBusy` without waiting. The context stays `Disposing` and rejects registrations. Retry `Context::dispose` after the callback ends. A panicking cleanup is consumed and skipped on retry.

## Contributing

Bug reports are welcome through [GitHub Issues](https://github.com/veynu/veynu/issues).

## License

Released under the [MIT License](LICENSE).
