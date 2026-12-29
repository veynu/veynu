---
"veynu-go": minor:breaking
---

Remove `Disposable.IsDisposed`. There is no replacement for querying an individual registration’s state. Call `Disposable.Dispose` directly to cancel a registration. Repeated cancellation returns `nil` even during teardown.
