# Veynu

Veynu 帮助 Rust 和 Go 开发者控制服务的可见范围和资源的清理时机。

[English](README.md) | [简体中文](README.zh-CN.md)

为每个插件创建独立的作用域，再链接到应用的共享服务。卸载插件时，释放它的上下文即可移除该插件的注册并执行清理回调，其他插件可以继续运行。

## 使用指南

- [Rust](pkg/rust/README.zh-CN.md) (Rust 1.95+)
- [Go](pkg/go/README.zh-CN.md) (Go 1.27.0+)

## 参与贡献

欢迎通过 [GitHub Issues](https://github.com/veynu/veynu/issues) 反馈问题。

## 许可证

[MITNC 1.0 (MIT + NO CLAUDE)](https://github.com/the-shop/mitnc)，详见 [LICENSE](LICENSE)。
