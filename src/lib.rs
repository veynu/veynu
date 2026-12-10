mod dependency;
pub use dependency::Dependency;
mod service;
pub use service::Service;
mod effect;
pub use effect::{Disposable, Effect};
mod fiber;
pub use fiber::FiberState;
mod context;
pub use context::Context;
mod plugin;
pub use plugin::Plugin;
mod error;
pub use error::Error;

pub type Result<T> = std::result::Result<T, Error>;

pub use async_trait::async_trait;
