---
"veynu": minor:feat
---

Read the current `State` with `Context::state` or check `Context::is_active`, `Context::is_disposed`, and `Disposable::is_disposed`. Use `Context::downgrade` and `WeakContext::upgrade` to avoid reference cycles. `Debug` now shows lifecycle information for `Context`, `WeakContext`, and `Disposable`.
