---
"veynu-go": minor:breaking
---

Require Go 1.27.0 or later and identify services solely by exact Go type. When upgrading from v0.1.0, remove named keys and move service calls to `Context`. For `db` of type `*sql.DB`, update calls as follows.

- `DB.Provide(ctx, db)` → `ctx.Provide(db)`
- `DB.Get(ctx)` → `ctx.Get[*sql.DB]()`
- `DB.Has(ctx)` → `ctx.Has[*sql.DB]()`
- `DB.Require(ctx)` → `ctx.Require[*sql.DB]()`

Use `ctx.Provide[Cache](impl)` to register a concrete implementation by interface. To distinguish two `*sql.DB` instances in one scope, define separate wrapper types such as `type PrimaryDB struct{ *sql.DB }` and `type ReplicaDB struct{ *sql.DB }`. Aliases preserve the original type’s identity.
