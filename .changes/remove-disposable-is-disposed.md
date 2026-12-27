---
"veynu": minor:breaking
---

Remove `Disposable::is_disposed`. There is no replacement for querying an individual registration’s state. To cancel a registration, call `Disposable::dispose` directly. Repeated cancellation succeeds even during teardown.
