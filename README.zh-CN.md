# veynu

一个轻量、线程安全的 Rust 作用域隔离与资源生命周期管理库，不依赖任何 async runtime。

[![Crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)
[![MIT license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [简体中文](README.zh-CN.md)

## 简介

`Context` 由 Scope 与 Fiber 组成。Scope 决定什么可见，Fiber 决定什么被拥有、何时清理。克隆 Context 两者共享。`fork` 共享 Scope 但创建新 Fiber，子级看到同样的服务，自己的注册独立清理。`extend` 在新 Fiber 下创建全新 Scope，从空开始。子级 dispose 只释放自己的注册，父级随后 dispose 会清理仍未释放的子级。`join` 把另一个 Scope 的弱条目引用复制进接收方，让导入的服务保持可见，而不转移所有权。

## 快速开始

运行 [`cargo run --example app`](examples/app.rs) 查看最小 effect 示例。下面的代码则演示作用域隔离。

```rust
use std::{error::Error, sync::Arc};

use smol_str::SmolStr;
use veynu::{Context, Service};

struct Config;

impl Service for Config {
    fn name() -> SmolStr {
        "config".into()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let app = Context::new();
    let registration = app.provide(Arc::new(Config))?;

    let isolated = app.extend()?;
    assert!(isolated.get::<Config>().is_none());

    let view = isolated.join(&app)?;
    assert!(view.get::<Config>().is_some());

    registration.dispose()?;
    assert!(view.get::<Config>().is_none());

    app.dispose()?;
    Ok(())
}
```

## 特性

- 使用 `extend` 隔离服务，通过 `join` 显式导入
- fork 与 extend 出的子级可单独 dispose，剩余子级由父级清理
- 对具体服务与 `Arc<dyn Trait>` 的类型化访问
- `Disposable` 句柄支持显式注销
- 通过显式 dispose 实现分层 LIFO 清理
- 线程安全的 context，操作全部同步

### 作用域

| 操作 | 可见性 | 所有权 |
| --- | --- | --- |
| `clone` | 同一 Scope 与服务 | 同一 Fiber |
| `fork` | 父级 Scope | 新 Fiber 拥有自己的注册 |
| `extend` | 全新空 Scope | 新 Fiber 拥有自己的注册 |
| `join` | 接收方 Scope 保存来源注册的弱引用 | 清理仍由原 Fiber 负责 |

重复导入同一注册没有副作用。若同名服务对应不同的有效注册，整个 `join` 都会失败，接收方保持原样。来源作用域后续新增的服务需要再次导入。原注册注销后，所有导入它的作用域都无法再获取该服务。

`dispose` 返回 `FiberBusy` 时，等正在执行的清理结束后重试。

## 参与贡献

欢迎通过 [GitHub Issues](https://github.com/veynu/veynu/issues) 反馈问题。

## 许可证

基于 [MIT License](LICENSE) 发布。
