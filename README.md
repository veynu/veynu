# Veynu

Veynu manages service visibility and resource cleanup in Rust and Go.

[English](README.md) | [简体中文](README.zh-CN.md)

Give each plugin an isolated scope and link it to the app’s shared services. When you unload a plugin, dispose of its context to remove its registrations and run its cleanup callbacks. Other plugins keep running.

## Guides

- [Rust](pkg/rust/README.md) (Rust 1.95+)
- [Go](pkg/go/README.md) (Go 1.27.0+)

## Contributing

Bug reports are welcome through [GitHub Issues](https://github.com/veynu/veynu/issues).

## License

[MITNC 1.0 (MIT + NO CLAUDE)](https://github.com/the-shop/mitnc) — see [LICENSE](LICENSE).
