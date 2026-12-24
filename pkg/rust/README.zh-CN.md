# Veynu Rust

Veynu 为 Rust 提供线程安全的服务作用域和同步资源清理机制，无需异步运行时。

[![Crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)
[![MITNC 1.0 license](https://img.shields.io/badge/license-MITNC%201.0-blue.svg)](https://github.com/veynu/veynu/blob/main/LICENSE)

[English](https://github.com/veynu/veynu/blob/main/pkg/rust/README.md) | [简体中文](https://github.com/veynu/veynu/blob/main/pkg/rust/README.zh-CN.md) | [项目首页](https://github.com/veynu/veynu/blob/main/README.zh-CN.md)

## 安装

需要 Rust 1.95 或更高版本。

```sh
cargo add veynu
```

## 用法

在应用中注册配置服务。隔离的上下文起初查不到该服务，通过 `join` 链接作用域后才能访问。注销后，两个上下文都查不到该服务。

```rust
use std::{error::Error, sync::Arc};

use veynu::{Context, Service, SmolStr};

struct Config;

impl Service for Config {
    fn name() -> SmolStr {
        "config".into()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let app = Context::new();
    let registration = app.provide(Arc::new(Config))?;

    let isolated = app.isolate()?;
    assert!(isolated.get::<Config>()?.is_none());

    let link = isolated.join(&app)?;
    assert!(isolated.get::<Config>()?.is_some());

    registration.dispose()?;
    assert!(isolated.get::<Config>()?.is_none());

    link.dispose()?;

    app.dispose()?;
    Ok(())
}
```

在仓库根目录运行 [`cargo run --example app`](https://github.com/veynu/veynu/blob/main/pkg/rust/examples/app.rs)，查看如何用 `effect` 注册清理函数。

## 作用域与生命周期

每个 `Context` 都有一个 Scope 和一个 Lifetime。Scope 决定你能查到哪些服务，Lifetime 负责管理注册和清理。你可以单独释放子上下文，释放父上下文时会一并清理剩余的子上下文。

| 操作 | 可见性 | 所有权 |
| --- | --- | --- |
| `clone` | 同一 Scope 与服务 | 同一 Lifetime |
| `child` | 父级 Scope | 新 Lifetime 拥有自己的注册 |
| `isolate` | 全新空 Scope | 新 Lifetime 拥有自己的注册 |
| `extend` | 来源作用域中有效本地注册的弱引用快照 | 清理仍由原 Lifetime 负责 |
| `fork` | 当前作用域中有效本地注册的独立快照 | 新 Lifetime 拥有自己的注册，导入项仍由原 Lifetime 清理 |
| `join` | 本地服务加上直接链接作用域的本地服务 | 接收方 Lifetime 负责清理新注册和链接 |

`extend` 和 `fork` 的快照都不包含仅通过 `join` 可见的服务。使用 `extend` 重复导入同一注册没有副作用。若同名服务对应不同的有效注册，整个 `extend` 都会失败，接收方保持原样。来源作用域后续新增的服务不会被导入。如需隔离快照可使用 `fork`，如需实时访问目标 Scope 可使用 `join`。

`receiver.join(&target)` 在接收方 Scope 中注册一个指向目标 Scope 的链接，并返回可单独移除此链接的 `Disposable`。接收方必须活跃，目标 Lifetime 无需活跃。查询合并接收方自身的有效服务与各直接链接作用域的本地服务，不会继续追踪更深的链接。注册始终留在发起它的上下文中。

每次调用都会新增独立链接，链接同一作用域没有可见效果。共享接收方 Scope 的克隆和子上下文都能看到该链接。接收方的 Lifetime 负责在释放时移除链接。丢弃返回的句柄不会移除链接。`Disposable::dispose` 只移除该链接。目标 Scope 仅被弱引用。若查询范围内两个不同的有效注册同名，查询返回 `Error::DuplicateService`。释放其中一个注册即可恢复。

## 服务查询

`get` 返回 `Result<Option<_>>`，`has` 返回 `Result<bool>`，`require` 在找不到服务时返回 `Error::MissingService`。三者均支持具体服务与 `Arc<dyn Trait>`。查询范围内若存在两个不同的有效注册同名（即使类型不同），查询返回 `Error::DuplicateService`。同一注册经多条路径出现只算一个。

查询与注销同时进行时，查询仍可能返回 `Arc`。注销完成后，无论在本地查询，还是通过导入或链接查询，都找不到该条目。已获取的 `Arc` 仍然有效。

## 状态与清理

- `Context::state` 返回当前状态快照，取值为 `Active`、`Disposing` 或 `Disposed`。`Context::is_active` 仅在状态为 `Active` 时返回 `true`，`Context::is_disposed` 仅在状态为 `Disposed` 时返回 `true`。
- `downgrade` 创建 `WeakContext`。只要 Scope 和 Lifetime 都还存活，`upgrade` 就能成功，即使上下文已释放。

显式调用 `Context::dispose` 会按注册顺序的逆序清理资源。丢弃 `Context` 不会执行清理回调。释放后仍可通过 Scope 查询其他 Lifetime 拥有的服务。

`effect` 直接注册清理函数。`effect_with` 先预留位置，再将 `Disposable` 传给初始化函数。丢弃 `Disposable` 不会撤销注册。显式调用 `Disposable::dispose` 可取消尚未提交的预留，或执行已提交注册的清理函数。

调用 `Disposable::dispose` 或 `Context::dispose` 都可以取消预留，无需等待初始化结束。若预留已取消或上下文已开始释放，`effect_with` 会在初始化返回后立即执行一次清理函数，并返回已失效的句柄。初始化时的 panic 会继续传播，回滚范围仅限本次预留，初始化期间的其他注册仍然独立。

注册取消、移除或所属 Lifetime 销毁后，`Disposable::is_disposed` 返回 `true`。即使上下文正在释放，重复取消也会成功。已提交的清理函数执行期间，对应的注册仍未移除，`is_disposed` 返回 `false`。这并不保证资源仍可使用。

只有当前上下文及其所有后代的初始化和清理回调都已结束，`Context::dispose` 才会成功，上下文才会进入 `Disposed` 状态。除非注册的清理函数主动等待，否则释放操作不会等待外部回调或后台任务结束。

遇到尚未结束的初始化或清理时，即使注册已取消，释放操作也会立即返回 `ContextBusy`，不会继续清理更早的注册。上下文保持 `Disposing` 状态并拒绝新注册。回调结束后需重新调用 `Context::dispose`。发生 panic 的清理回调不会再次执行。

## 错误处理

`thiserror` 错误始终可用。`miette` 诊断默认关闭，在 `veynu` 依赖中添加 `features = ["miette"]` 即可启用。

## 参与贡献

欢迎通过 [GitHub Issues](https://github.com/veynu/veynu/issues) 反馈问题。

## 许可证

[MITNC 1.0 (MIT + NO CLAUDE)](https://github.com/the-shop/mitnc)，详见 [LICENSE](https://github.com/veynu/veynu/blob/main/LICENSE)。
