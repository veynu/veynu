---
"veynu": minor:breaking
---

Make `Context` thread-safe with `Send + Sync` support. Services use `Arc` for shared ownership, allowing concurrent access, registration, and cleanup across threads.
