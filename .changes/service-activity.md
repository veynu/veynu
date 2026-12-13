---
"veynu": patch:perf
---

Service lookups now check atomic activity flags, avoiding a read lock on each service entry.
