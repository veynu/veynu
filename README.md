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

use smol_str::SmolStr;
use veynu::{Context, Service};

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
- Typed access to concrete services and `Arc<dyn Trait>`
- `Disposable` handles for explicit unregistration
- Hierarchical LIFO cleanup through explicit disposal
- Thread-safe contexts with synchronous operations

### Scopes

| Operation | Visibility | Ownership |
| --- | --- | --- |
| `clone` | Same Scope and services | Same Fiber |
| `fork` | Parent Scope | New Fiber owns its registrations |
| `extend` | Fresh empty Scope | New Fiber owns its registrations |
| `join` | Receiver Scope stores weak references to source registrations | Cleanup stays with the original Fiber |

Importing the same registration twice has no effect. If a name maps to a different active registration, the whole `join` fails and the receiver stays unchanged. Services added to the source scope later need another import. Once the original registration is disposed, every scope that imported it loses access to the service.

If `dispose` returns `FiberBusy`, retry after the running cleanup finishes.

## Contributing

Bug reports are welcome through [GitHub Issues](https://github.com/veynu/veynu/issues).

## License

Released under the [MIT License](LICENSE).
