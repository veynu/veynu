---
"veynu": minor:breaking
---

Replace `Error::DisposalBusy` with `Error::ContextBusy` and change the miette diagnostic code from `veynu::disposal_busy` to `veynu::context_busy`. The variant now also covers cleanup or disposal still in progress. Update matches and diagnostic filters.
