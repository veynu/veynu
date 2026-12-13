---
"veynu": minor:breaking
---

Replace `Error::FiberDisposed` with `Error::ContextInactive` and `Error::FiberBusy` with `Error::DisposalBusy`. Update diagnostic codes from `veynu::fiber_disposed` to `veynu::context_inactive` and from `veynu::fiber_busy` to `veynu::disposal_busy`. Enable the `miette` feature to keep diagnostics, now off by default. `thiserror` errors remain available, and `Error` now implements `Clone`, `PartialEq`, and `Eq`.
