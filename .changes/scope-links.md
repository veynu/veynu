---
"veynu": minor:breaking
---

`Context::join(&other)` now registers a weak dynamic link from the receiver's scope to the target scope and returns a `Disposable` for the receiver's fiber. That fiber owns cleanup of the link, and disposing the handle removes the link early. The handle does not own the link, so dropping it leaves the link active. Lookups scan the receiver's local services plus the local services of each directly linked scope without following further links. Each call adds an independent link, while linking the same scope has no visible effect. The target scope is held weakly. The receiver must be active and the target fiber need not be. For snapshots, migrate the old `join` call to `extend`.
