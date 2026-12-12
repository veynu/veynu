# Changelog

## [0.2.0]

### What's Changed

- [`2d324c2`](https://github.com/veynu/veynu/commit/2d324c2950308e0fa882c47ce53c855e0e6f2b2d) Re-export `SmolStr` from `veynu` so applications can implement `Service::name` without a direct dependency on `smol_str`.

### Breaking Changes

- [`87a7814`](https://github.com/veynu/veynu/commit/87a7814c5784b9013a7386775e22d0d251ec761b) veynu now separates service visibility from resource ownership. Contexts can share or isolate services, and each child lifetime supports independent, synchronous cleanup in reverse registration order.
- [`7eb8dbd`](https://github.com/veynu/veynu/commit/7eb8dbd2747d51ae19400b16fe5edb5d9d3215a7) Make `Context` thread-safe with `Send + Sync` support. Services use `Arc` for shared ownership, allowing concurrent access, registration, and cleanup across threads.

## [0.1.1]

### docs

- [`a94a3ae`](https://github.com/veynu/veynu/commit/a94a3ae28a92bc7466bee4d4fc7dc6e27ac428a3) Use shields.io for the docs.rs badge.
