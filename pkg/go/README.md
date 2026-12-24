# Veynu Go

Use Veynu to control which Go components can see a service and clean up registrations and resources when a component stops.

[English](README.md) | [简体中文](README.zh-CN.md) | [Project home](../../README.md)

## Installation

Requires Go 1.27.0 or later. Once a version with the `Context` methods below is published, run this command in your Go module to install it.

```sh
go get github.com/veynu/veynu/pkg/go
```

## Quick start

The parent and child share a scope. The child owns the port registration, so the parent can read the port until you dispose of the child.

Save this as `example.go` at the repository root.

```go
package main

import (
	"fmt"

	"github.com/veynu/veynu/pkg/go"
)

func check(err error) {
	if err != nil {
		panic(err)
	}
}

func main() {
	root := veynu.New()
	defer func() { check(root.Dispose()) }()

	child, err := root.Child()
	check(err)
	type Port int
	_, err = child.Provide(Port(8080))
	check(err)
	value, err := root.Require[Port]()
	check(err)
	fmt.Println(value)

	check(child.Dispose())
	ok, err := root.Has[Port]()
	check(err)
	fmt.Println(ok)
}
```

Run from the repository root to use the local module.

```sh
cd pkg/go
go run ../../example.go
```

Expected output

```text
8080
false
```

## Service lookup

Upgrading from v0.1.0 requires Go 1.27.0 or later. Remove named key declarations and move service calls to `Context`. The following examples assume `db` has static type `*sql.DB`.

| v0.1.0 | After upgrading |
| --- | --- |
| `DB.Provide(ctx, db)` | `ctx.Provide(db)` |
| `DB.Get(ctx)` | `ctx.Get[*sql.DB]()` |
| `DB.Has(ctx)` | `ctx.Has[*sql.DB]()` |
| `DB.Require(ctx)` | `ctx.Require[*sql.DB]()` |

- Each scope allows one service per type. Lookup requires an exact match with the registered type. To look up a concrete implementation `impl` through an interface, register it with `ctx.Provide[Cache](impl)` and call `ctx.Get[Cache]()`.
- To distinguish two `*sql.DB` instances, define separate wrapper types such as `type PrimaryDB struct{ *sql.DB }` and `type ReplicaDB struct{ *sql.DB }`. An alias like `type PrimaryDB = *sql.DB` has the same type identity as `*sql.DB`.
- If the requested type is missing, `Get` and `Has` return `ok == false` and `Require` returns `ErrMissingService`.
- Registering the same type twice in one scope or finding distinct live registrations for the same type returns `ErrDuplicateService`. A single registration reached through several paths counts once.
- Check errors with `errors.Is`.

## Choosing a scope

| Operation | Service visibility |
| --- | --- |
| `Child()` | Share the parent’s scope with a separate lifetime. |
| `Isolate()` | Start with an empty scope. |
| `Fork()` | Start a new scope with a snapshot of the parent’s current registrations. |
| `Join(other)` | Follow changes through a direct weak link. Lookup stops after one hop. Dispose of the returned handle to remove that link. |
| `Extend(source)` | Import a snapshot of the source registrations atomically. A duplicate service type aborts the entire import. |

`Fork` and `Extend` ignore links created by `Join`. Removing the original registration removes it from the snapshot. Later additions and replacements stay out of the snapshot.

## Cleanup and concurrency

Calling `Dispose` removes registrations, runs callbacks, and disposes of children in reverse registration order. Veynu never calls `Close` on a service automatically. To release resources, register a cleanup callback with `Effect`.

With `EffectWith`, your setup function receives a `Disposable` and returns a cleanup callback. If you cancel the registration or context disposal starts during setup, Veynu runs the returned callback as soon as setup finishes.

For early removal or cleanup, call `Dispose` on the corresponding handle. Keep strong references to the contexts you need and call `Dispose` explicitly. Garbage collection does not run cleanup callbacks.

You can share contexts across goroutines. Synchronize access to service values yourself. Once disposal starts, new registrations return `ErrContextInactive`. If setup or cleanup is still running, `Dispose` may return `ErrContextBusy`. Retry after that work finishes.

## API documentation and tests

Run these commands in `pkg/go`.

```sh
go doc -all .
go test ./...
```

## License

[MITNC 1.0 (MIT + NO CLAUDE)](https://github.com/the-shop/mitnc) — see [LICENSE](https://github.com/veynu/veynu/blob/main/LICENSE).
