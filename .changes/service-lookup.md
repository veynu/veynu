---
"veynu": minor:breaking
---

`Context::get` now returns `Result<Option<Arc<S>>>` and `Context::has` returns `Result<bool>`. Lookups scan the receiver's scope and its directly linked scopes and return `Error::DuplicateService` when two distinct live registrations share a name, even of different types, while the same registration reached several ways counts once. Propagate the new `Result` at call sites.
