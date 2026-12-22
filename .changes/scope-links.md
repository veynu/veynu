---
"veynu": minor:breaking
---

`Context::join(&other)` now registers a weak dynamic link from the receiver's scope to the target scope and returns a `Disposable` that owns the link independently. Lookups scan the receiver's local services plus the local services of each directly linked scope without following further links. Each call adds an independent link, linking the same scope has no visible effect, and the target scope is held weakly. The receiver must be active; the target fiber need not be. Dropping the handle leaves the link active; `Disposable::dispose` removes only that link. Migrate code that treated the old snapshot result as a `Context`.
