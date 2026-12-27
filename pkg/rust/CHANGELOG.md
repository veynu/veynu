# Changelog

## [0.6.0]

### Breaking Changes

- [`3ee0293`](https://github.com/veynu/veynu/commit/3ee0293e37bbe1ec114d72c8990e395b46ac26fd) Remove `Disposable::is_disposed`. There is no replacement for querying an individual registration’s state. To cancel a registration, call `Disposable::dispose` directly. Repeated cancellation succeeds even during teardown.

## [0.5.0]

### Breaking Changes

- [`abe7888`](https://github.com/veynu/veynu/commit/abe7888e254343032d5479d1bab785f07b803853) Change the license from MIT to MITNC 1.0 (MIT + NO CLAUDE). Before redistributing, review the exclusions in Section 2 of `LICENSE` and include the copyright notice and license terms with your copies.

## [0.4.2]

### Bug Fixes

- [`df42d76`](https://github.com/veynu/veynu/commit/df42d76072880d9186c1b9f861ae1fc5c53dd320) Prevent in-flight lookups from resolving newly registered services through a `join` link after its last handle is explicitly disposed.
- [`df42d76`](https://github.com/veynu/veynu/commit/df42d76072880d9186c1b9f861ae1fc5c53dd320) Remove expired service names during repeated `extend` imports to limit memory growth in long-lived scopes.

## [0.4.1]

### Performance Improvements

- [`39192ce`](https://github.com/veynu/veynu/commit/39192ce2a53d748c1122e7ee102273b3f7349ec5) Reduce contention during concurrent service lookups and avoid redundant work when multiple links resolve to the same registration.

## [0.4.0]

### Breaking Changes

- [`0d9a9f8`](https://github.com/veynu/veynu/commit/0d9a9f827f87a673221ba886eae5fe95a29c095a) Replace `Error::DisposalBusy` with `Error::ContextBusy` and change the miette diagnostic code from `veynu::disposal_busy` to `veynu::context_busy`. Update matches and diagnostic filters.
- [`0d9a9f8`](https://github.com/veynu/veynu/commit/0d9a9f827f87a673221ba886eae5fe95a29c095a) Rename the context hierarchy operations to clarify ownership. `fork` becomes `child` (shares the scope), `extend` becomes `isolate` (fresh empty scope), and the previous `join(&source)` snapshot import becomes `extend(&source)`. The new `fork` returns an isolated child holding a snapshot of the current live local services.
- [`0d9a9f8`](https://github.com/veynu/veynu/commit/0d9a9f827f87a673221ba886eae5fe95a29c095a) `Context::join(&other)` now registers a weak dynamic link from the receiver's scope to the target scope and returns a `Disposable` for the receiver's lifetime. That lifetime owns cleanup of the link, and disposing the handle removes the link early. The handle does not own the link, so dropping it leaves the link active. Lookups scan the receiver's local services plus the local services of each directly linked scope without following further links. Each call adds an independent link, while linking the same scope has no visible effect. The target scope is held weakly. The receiver must be active and the target lifetime need not be. For snapshots, migrate the old `join` call to `extend`.
- [`0d9a9f8`](https://github.com/veynu/veynu/commit/0d9a9f827f87a673221ba886eae5fe95a29c095a) `Context::get` now returns `Result<Option<Arc<S>>>` and `Context::has` returns `Result<bool>`. Lookups scan the receiver's scope and its directly linked scopes and return `Error::DuplicateService` when two distinct live registrations share a name, even of different types, while the same registration reached several ways counts once. Propagate the new `Result` at call sites.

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
