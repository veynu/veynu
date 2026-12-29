# Changelog

## [0.3.0]

### Breaking Changes

- [`d524a2e`](https://github.com/veynu/veynu/commit/d524a2e934e444b6a6efe9280cf39b62db603426) Remove `Disposable.IsDisposed`. There is no replacement for querying an individual registration’s state. Call `Disposable.Dispose` directly to cancel a registration. Repeated cancellation returns `nil` even during teardown.

## [0.2.0]

### Breaking Changes

- [`abe7888`](https://github.com/veynu/veynu/commit/abe7888e254343032d5479d1bab785f07b803853) Require Go 1.27.0 or later and identify services solely by exact Go type. When upgrading from v0.1.0, remove named keys and move service calls to `Context`. For `db` of type `*sql.DB`, update calls as follows.
    
    - `DB.Provide(ctx, db)` → `ctx.Provide(db)`
    - `DB.Get(ctx)` → `ctx.Get[*sql.DB]()`
    - `DB.Has(ctx)` → `ctx.Has[*sql.DB]()`
    - `DB.Require(ctx)` → `ctx.Require[*sql.DB]()`
    
    Use `ctx.Provide[Cache](impl)` to register a concrete implementation by interface. To distinguish two `*sql.DB` instances in one scope, define separate wrapper types such as `type PrimaryDB struct{ *sql.DB }` and `type ReplicaDB struct{ *sql.DB }`. Aliases preserve the original type’s identity.
- [`abe7888`](https://github.com/veynu/veynu/commit/abe7888e254343032d5479d1bab785f07b803853) Change the license from MIT to MITNC 1.0 (MIT + NO CLAUDE). Before redistributing, review the exclusions in Section 2 of `LICENSE` and include the copyright notice and license terms with your copies.

## [0.1.0]

### New Features

- [`df42d76`](https://github.com/veynu/veynu/commit/df42d76072880d9186c1b9f861ae1fc5c53dd320) Introduce Veynu for Go 1.24 and later with typed service lookup, isolated scopes, live links between scopes, and explicit cleanup in reverse registration order.
