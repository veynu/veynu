---
"veynu": minor:breaking
---

Rename the context hierarchy operations to clarify ownership. `fork` becomes `child` (shares the scope), `extend` becomes `isolate` (fresh empty scope), and the previous `join(&source)` snapshot import becomes `extend(&source)`. The new `fork` returns an isolated child holding a snapshot of the current live local services. Migrate `fork()` to `child()`, `extend()` to `isolate()`, and `join(&source)` to `extend(&source)`.
