//! Lightweight isolation and lifetime management for synchronous,
//! thread-safe use, independent of any async runtime.
//!
//! Every [`Context`] combines a scope that indexes services by name and a
//! lifetime that owns registrations and child lifetimes. Clones share both.
//! Dropping a handle does not run effects. Call [`Context::dispose`] explicitly.
//! [`Context::child`] opens a child lifetime sharing the current scope,
//! [`Context::isolate`] opens one with a fresh scope, [`Context::extend`]
//! imports a snapshot of another scope, [`Context::fork`] combines isolation
//! with a snapshot, and [`Context::join`] links another scope for live lookup.
//! [`WeakContext::upgrade`]
//! succeeds while both halves live, even after disposal. [`Context::state`]
//! snapshots the lifetime state. [`Context::is_disposed`] tests for [`State::Disposed`].
//!
//! [`Context::provide`] registers a [`Service`]. [`Context::has`], [`Context::get`]
//! and [`Context::require`] scan the scope and its directly linked scopes by
//! name and report [`Error::DuplicateService`] for conflicting live entries.
//! [`Context::dispose`] cleans up registrations in reverse order. [`Context::effect`] registers a
//! cleanup directly. [`Context::effect_with`] reserves its place before setup
//! and passes setup a [`Disposable`]. Cancellation leaves setup running and
//! runs its cleanup once when setup returns. A setup panic rolls back only
//! the reservation. Disposal stops at unfinished setup or cleanup, including
//! cancelled registrations, with [`Error::ContextBusy`]. Retry after the callback
//! ends. Successful disposal and [`State::Disposed`] guarantee all setup and
//! cleanup callbacks in the context and its descendants have ended.

mod context;
pub use context::{Context, WeakContext};
mod effect;
pub use effect::{Disposable, Effect};
mod error;
pub use error::Error;
mod lifetime;
pub use lifetime::State;
mod scope;
mod service;
pub use service::Service;
mod snapshot;

pub use smol_str::SmolStr;

/// The result of a fallible context or registration operation.
pub type Result<T> = std::result::Result<T, Error>;
