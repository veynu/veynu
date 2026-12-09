# veynu

无运行时依赖的 Rust 插件/服务容器。它只负责资源的归属与回收，调度交给 host。

[![crates.io](https://img.shields.io/crates/v/veynu.svg)](https://crates.io/crates/veynu)
[![docs.rs](https://img.shields.io/docsrs/veynu)](https://docs.rs/veynu)

[English](README.md) | [简体中文](README.zh-CN.md)

## 特性

- 🧩 同步 `provide`，立即可见
- 🎯 按名字隔离，且不回退
- 🪄 支持 `Rc<dyn Trait>`
- 🧹 显式 async `dispose`，LIFO 清理
- 🚫 不依赖 async runtime

## 安装

```toml
[dependencies]
veynu = "0.1"
async-trait = "0.1"

[dev-dependencies]
futures = "0.3"
```

## 快速开始

```rust
use std::{error::Error as StdError, rc::Rc};

use async_trait::async_trait;
use futures::executor::block_on;
use veynu::{Context, Dependency, Effect, Plugin, Service};

trait Clock: Service {
    fn now(&self) -> u32;
}

struct SystemClock;

impl Service for SystemClock {
    fn name(&self) -> &str {
        "clock"
    }
}

impl Clock for SystemClock {
    fn now(&self) -> u32 {
        42
    }
}

struct Report;

#[async_trait(?Send)]
impl Plugin for Report {
    fn name(&self) -> &str {
        "report"
    }

    fn inject(&self) -> Vec<Dependency> {
        vec![Dependency::required("clock")]
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn StdError>> {
        // inject 已经保证了 clock 存在，这里拿到 None 说明名字写错了。
        let clock = ctx.get::<dyn Clock>("clock").ok_or("clock missing")?;
        // 这里注册的清理会在子 context 被 dispose 时执行。
        ctx.effect(Effect::from_sync(|| println!("report closed")))
            .await?;
        println!("report sees clock = {}", clock.now());
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn StdError>> {
    block_on(async {
        let app = Context::new();
        app.provide(Rc::new(SystemClock) as Rc<dyn Clock>)?;

        let report = app.plugin(Report).await?;
        println!("state = {:?}", report.state());

        report.dispose().await;
        app.dispose().await;
        Ok(())
    })
}
```

输出：

```text
report sees clock = 42
state = Active
report closed
```

## 核心概念

- **`Context`** —— 你直接打交道的句柄：一张服务表加一个 fiber。`new()` 建根，`fork()` 建会随父级一起清理的子级，`isolate(name)` 开一个遮蔽全局表的槽，`root()` 回到根 fiber。
- **`Service`** —— 有 `name()` 且满足 `Any + 'static` 的任何东西。`Box<S>` 和 `Arc<S>` 已覆盖。
- **`Plugin`** —— `name()`，可选的 `inject()` 依赖，以及拿到新子 context 的 async `setup()`。
- **`Dependency`** —— 服务名加模式：`required()` 缺失时挂载失败，`optional()` 永不阻塞。
- **`Effect`** —— 挂在 fiber 上的清理动作，由 `from_sync` 或 `from_future` 构造；`Context::effect` 返回 `Disposable`。

完整 API 见 [docs.rs](https://docs.rs/veynu)。

## 生命周期

| 规则 | 行为 |
| --- | --- |
| 清理顺序 | effect 按注册顺序的**逆序**执行（LIFO）。 |
| 父子关系 | dispose 父级会连带 dispose fork 出来的子级。 |
| setup 失败 | 子 context 被 dispose，`setup` 期间注册的一切都会回滚。 |
| 关闭后再调 effect | cleanup 立即执行，`effect()` 返回 `Error::Closed`。 |
| 对 `root()` 调 `dispose()` | 清掉整棵树，因为它指向根 fiber。 |
| 重复 `dispose()` | fiber 不是 `Active` 后就是空操作。 |

`Error` 的变体：`Closed` / `Duplicate` / `Missing` / `Setup`。

## 设计取舍

- **不带运行时。** veynu 从不 spawn、不阻塞、不 poll，executor 由你提供。
- **不管调度。** 启动、停止、重启、顺序、重试都是 host 的策略 —— 见 [`examples/app.rs`](examples/app.rs)。
- **不在 `Drop` 里清理，也不要求 `Send`。** 释放永远显式且 async，整个容器保持在单线程上。

## 示例

见 [`examples/app.rs`](examples/app.rs)：一个小 host，自己驱动挂载与关闭。

```console
$ cargo run --example app
config started
db started
db closed
db stopped
db started
mail failed: plugin `mail` requires missing service `smtp`
db closed
```

## 许可证

MIT，详见 [LICENSE](LICENSE)。
