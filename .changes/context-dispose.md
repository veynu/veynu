---
"veynu": patch:enhance
---

`Context::dispose` returns `Error::DisposalBusy` when it encounters unfinished setup or cleanup, even for cancelled registrations. Retry after the callback ends. Success guarantees that all setup and cleanup callbacks in the context and its descendants have finished.
