---
"veynu": minor:breaking
---

Make the container thread-safe.

`Context` is now `Send + Sync` and can be shared across threads. Migration steps:

- Replace `Rc` with `Arc` in values passed to `provide` and returned by `get`.
- `Plugin` and `Service` must be `Send + Sync`, and errors returned from `Plugin::setup` must be `Send + Sync`.
- Setup and cleanup futures must be `Send`.
- Locks now use `parking_lot` 0.13, which raises the MSRV to Rust 1.95.
- veynu still runs without an async runtime.
