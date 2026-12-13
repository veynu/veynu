# Changelog

## [0.3.0]

### New Features

- [`56b7227`](https://github.com/veynu/veynu/commit/56b72270b5a2d51901d75bb0ce8934067dc76535) `Context::effect_with` gives setup its own `Disposable`. If cancelled during setup, the effect runs its cleanup as soon as setup returns.
- [`56b7227`](https://github.com/veynu/veynu/commit/56b72270b5a2d51901d75bb0ce8934067dc76535) Read the current `State` with `Context::state` or check `Context::is_active`, `Context::is_disposed`, and `Disposable::is_disposed`. Use `Context::downgrade` and `WeakContext::upgrade` to avoid reference cycles. `Debug` now shows lifecycle information for `Context`, `WeakContext`, and `Disposable`.
- [`56b7227`](https://github.com/veynu/veynu/commit/56b72270b5a2d51901d75bb0ce8934067dc76535) Check service availability with `Context::has`. `Context::require` returns `Error::MissingService` when no live registration matches the requested name and type.

### Enhancements

- [`56b7227`](https://github.com/veynu/veynu/commit/56b72270b5a2d51901d75bb0ce8934067dc76535) `Context::dispose` returns `Error::DisposalBusy` when it encounters unfinished setup or cleanup, even for cancelled registrations. Retry after the callback ends. Success guarantees that all setup and cleanup callbacks in the context and its descendants have finished.

### Performance Improvements

- [`56b7227`](https://github.com/veynu/veynu/commit/56b72270b5a2d51901d75bb0ce8934067dc76535) Service lookups now check atomic activity flags, avoiding a read lock on each service entry.

### Breaking Changes

- [`56b7227`](https://github.com/veynu/veynu/commit/56b72270b5a2d51901d75bb0ce8934067dc76535) Replace `Error::FiberDisposed` with `Error::ContextInactive` and `Error::FiberBusy` with `Error::DisposalBusy`. Update diagnostic codes from `veynu::fiber_disposed` to `veynu::context_inactive` and from `veynu::fiber_busy` to `veynu::disposal_busy`. Enable the `miette` feature to keep diagnostics, now off by default. `thiserror` errors remain available, and `Error` now implements `Clone`, `PartialEq`, and `Eq`.

## [0.2.0]

### What's Changed

- [`2d324c2`](https://github.com/veynu/veynu/commit/2d324c2950308e0fa882c47ce53c855e0e6f2b2d) Re-export `SmolStr` from `veynu` so applications can implement `Service::name` without a direct dependency on `smol_str`.

### Breaking Changes

- [`87a7814`](https://github.com/veynu/veynu/commit/87a7814c5784b9013a7386775e22d0d251ec761b) veynu now separates service visibility from resource ownership. Contexts can share or isolate services, and each child lifetime supports independent, synchronous cleanup in reverse registration order.
- [`7eb8dbd`](https://github.com/veynu/veynu/commit/7eb8dbd2747d51ae19400b16fe5edb5d9d3215a7) Make `Context` thread-safe with `Send + Sync` support. Services use `Arc` for shared ownership, allowing concurrent access, registration, and cleanup across threads.

## [0.1.1]

### docs

- [`a94a3ae`](https://github.com/veynu/veynu/commit/a94a3ae28a92bc7466bee4d4fc7dc6e27ac428a3) Use shields.io for the docs.rs badge.
