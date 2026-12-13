# veynu

A lightweight, thread-safe Rust library for scope isolation and resource lifecycle management, independent of any async runtime.

[![Crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)
[![MIT license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [简体中文](README.zh-CN.md)

## Introduction

`Context` combines a Scope with a Fiber. A Scope decides what is visible, and a Fiber decides what is owned and when it is cleaned up. Cloning a Context shares both. `fork` shares the Scope but creates a new Fiber, so a child sees the same services while cleaning up its own registrations independently. `extend` creates a fresh Scope under a new Fiber and starts empty. Disposing a child releases only its own registrations, and a parent disposing later cleans up the children still registered. `join` copies weak entry references from another Scope into the receiver, which keeps imported services visible without transferring ownership.

## Getting Started

Run [`cargo run --example app`](examples/app.rs) for a minimal effect demo. The snippet below walks through scope isolation.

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

    let isolated = app.extend()?;
    assert!(isolated.get::<Config>().is_none());

    let view = isolated.join(&app)?;
    assert!(view.get::<Config>().is_some());

    registration.dispose()?;
    assert!(view.get::<Config>().is_none());

    app.dispose()?;
    Ok(())
}
```

## Features

- Isolate services with `extend` and import them explicitly with `join`
- Forked and extended children dispose separately, the parent cleans up the rest
- `has` checks for a live service, `get` returns an option, and `require` returns `Error::MissingService` on a miss. All support concrete services and `Arc<dyn Trait>`.
- `downgrade` creates a `WeakContext`. `upgrade` succeeds while both Scope and Fiber live, even after disposal.
- `Context::state` snapshots `Active`, `Disposing`, or `Disposed`. `Context::is_active` is true only for `Active`, and `Context::is_disposed` is true only for `Disposed`.
- Thread-safe contexts with synchronous operations
- `thiserror` errors are always available. `miette` diagnostics are off by default. Add `features = ["miette"]` to the `veynu` dependency to enable them.

### Scopes

| Operation | Visibility | Ownership |
| --- | --- | --- |
| `clone` | Same Scope and services | Same Fiber |
| `fork` | Parent Scope | New Fiber owns its registrations |
| `extend` | Fresh empty Scope | New Fiber owns its registrations |
| `join` | Receiver Scope stores weak references to source registrations | Cleanup stays with the original Fiber |

Importing the same registration twice has no effect. If a name maps to a different active registration, the whole `join` fails and the receiver stays unchanged. Services added to the source scope later need another import. A lookup that overlaps unregistration may still return an `Arc` if it finds the entry active. Once unregistration completes, subsequent lookups in the original scope and all importing scopes miss that entry. Previously acquired `Arc`s remain valid.

Call `Context::dispose` explicitly to run cleanups in reverse registration order. Dropping a `Context` runs no cleanup callbacks. After disposal, the Scope still allows lookups of services owned by other Fibers. A `WeakContext` can still upgrade while both the Scope and Fiber live.

`effect` registers a cleanup directly. `effect_with` reserves its place before calling setup with a `Disposable`. Dropping a `Disposable` leaves the registration in place. Call `Disposable::dispose` to cancel a pending reservation or run a committed effect’s cleanup.

Both `Disposable::dispose` and `Context::dispose` can cancel a reservation without waiting for setup. If cancellation or context teardown wins, `effect_with` runs the returned cleanup immediately, exactly once, and returns a spent handle. A setup panic propagates and rolls back only the reservation. Registrations made inside setup remain independent.

`Disposable::is_disposed` becomes `true` on cancellation, removal, or Fiber expiry. Repeated cancellation succeeds even during teardown. While a committed effect’s cleanup is running, the effect still counts as registered and `is_disposed` returns `false`. This does not guarantee that the resource is still usable.

`Context::dispose` succeeds and the context reaches `Disposed` only after all setup and cleanup callbacks in the context and its descendants have ended. Disposal does not wait for external callbacks or background tasks unless the registered cleanup waits for them.

If setup or cleanup is still running, even for a cancelled registration, disposal stops before earlier registrations and returns `DisposalBusy` without waiting. The context stays `Disposing` and rejects registrations. Retry `Context::dispose` after the callback ends. A panicking cleanup is consumed and skipped on retry.

## Contributing

Bug reports are welcome through [GitHub Issues](https://github.com/veynu/veynu/issues).

## License

Released under the [MIT License](LICENSE).
