# Veynu Go

用 Veynu 控制哪些 Go 组件能访问服务，并在组件退出时撤销注册、释放资源。

[English](README.md) | [简体中文](README.zh-CN.md) | [项目首页](../../README.zh-CN.md)

## 安装

需要 Go 1.27.0 或更高版本。支持下列 `Context` 方法的版本发布后，在你的 Go 项目中运行以下命令安装。

```sh
go get github.com/veynu/veynu/pkg/go
```

## 快速开始

父子上下文共享作用域，端口注册归子上下文所有。父上下文能读到端口，直到子上下文释放时撤销这条注册。

将以下代码保存为仓库根目录下的 `example.go`。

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

从仓库根目录运行，Go 会使用本地模块。

```sh
cd pkg/go
go run ../../example.go
```

预期输出

```text
8080
false
```

## 服务查找

从 v0.1.0 升级需要 Go 1.27.0 或更高版本。删除具名键声明，将服务操作移到 `Context` 上。假设 `db` 的静态类型是 `*sql.DB`。

| v0.1.0 | 升级后 |
| --- | --- |
| `DB.Provide(ctx, db)` | `ctx.Provide(db)` |
| `DB.Get(ctx)` | `ctx.Get[*sql.DB]()` |
| `DB.Has(ctx)` | `ctx.Has[*sql.DB]()` |
| `DB.Require(ctx)` | `ctx.Require[*sql.DB]()` |

- 每个作用域中，每种类型只能注册一个服务。查找时类型必须与注册时的类型完全一致。要按接口查找具体实现 `impl`，请用 `ctx.Provide[Cache](impl)` 注册，再调用 `ctx.Get[Cache]()`。
- 要区分两个 `*sql.DB` 实例，请定义不同的包装类型，例如 `type PrimaryDB struct{ *sql.DB }` 和 `type ReplicaDB struct{ *sql.DB }`。类型别名 `type PrimaryDB = *sql.DB` 与 `*sql.DB` 是同一类型。
- 找不到指定类型时，`Get` 和 `Has` 返回 `ok == false`，`Require` 返回 `ErrMissingService`。
- 在同一作用域重复注册同一类型，或查到该类型的多条有效注册时，会返回 `ErrDuplicateService`。通过多条路径查到同一条注册只算一次。
- 用 `errors.Is` 判断错误。

## 选择作用域

| 操作 | 服务可见性 |
| --- | --- |
| `Child()` | 与父上下文共享作用域，单独管理生命周期。 |
| `Isolate()` | 创建空作用域。 |
| `Fork()` | 新作用域从父作用域当前的注册快照开始。 |
| `Join(other)` | 通过弱引用跟踪目标作用域的变化，仅查看目标作用域自身的注册。释放返回的句柄即可断开这条连接。 |
| `Extend(source)` | 原子导入源作用域的注册快照。服务类型冲突时整次导入失败。 |

`Fork` 和 `Extend` 不沿 `Join` 连接查找。原注册撤销后，快照中的对应服务也会消失。后续新增或替换的注册不会同步到快照。

## 资源清理与并发

调用 `Dispose` 时，上下文按注册顺序的逆序撤销注册、执行回调并释放子上下文。Veynu 不会自动调用服务的 `Close`。需要释放资源时，请用 `Effect` 注册清理回调。

用 `EffectWith` 时，初始化函数接收一个 `Disposable`，并返回清理回调。如果在初始化期间取消注册或开始释放上下文，初始化结束后就会立即执行返回的清理回调。

要提前撤销注册或执行清理，可调用相应句柄的 `Dispose`。请保留对所需上下文的强引用，并显式调用 `Dispose`。垃圾回收不会执行清理回调。

多个 goroutine 可以共享上下文。服务值本身的并发访问由你负责同步。上下文开始释放后，新增注册会返回 `ErrContextInactive`。如果初始化或清理仍在进行，`Dispose` 可能返回 `ErrContextBusy`，等操作结束后再试。

## API 文档与测试

在 `pkg/go` 目录中运行以下命令。

```sh
go doc -all .
go test ./...
```

## 许可证

[MITNC 1.0 (MIT + NO CLAUDE)](https://github.com/the-shop/mitnc)，详见 [LICENSE](https://github.com/veynu/veynu/blob/main/LICENSE)。
