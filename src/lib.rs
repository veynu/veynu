//! Lightweight isolation and lifetime management for synchronous,
//! thread-safe use, independent of any async runtime.
//!
//! Every [`Context`] combines two halves. A scope holds services by name and
//! is shared visibility, so cloning a context yields another handle to the
//! same services. A fiber owns registrations and child lifetimes.
//! [`Context::fork`] opens a child lifetime sharing the current scope,
//! [`Context::extend`] opens one with a fresh scope, and [`Context::join`]
//! imports the live services of another context. Disposal is explicit and
//! runs cleanups in reverse registration order, children before parents.
//!
//! [`Context::provide`] and [`Context::effect`] register resources and
//! return a [`Disposable`]. [`Context::get`] resolves a [`Service`] by type.
//! [`Context::dispose`] tears the context down. Errors surface as [`Error`]
//! through [`Result`].

mod context;
pub use context::Context;
mod effect;
pub use effect::{Disposable, Effect};
mod error;
pub use error::Error;
mod fiber;
mod scope;
mod service;
pub use service::Service;

pub use smol_str::SmolStr;

pub type Result<T> = std::result::Result<T, Error>;
