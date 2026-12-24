use std::fmt;
use std::sync::{Arc, Weak};

use crate::effect::Disposable;
use crate::lifetime::Lifetime;
use crate::scope::Scope;
use crate::{Error, Result, Service, State};

/// A handle to a scope and its resource lifetime.
///
/// Clones share one scope and one lifetime, so every handle observes the same
/// services and disposal state. The type is `Send + Sync` and works on any
/// thread without a runtime. Dropping a handle does not invoke cleanup
/// callbacks. Call [`Self::dispose`] to run them.
#[derive(Clone, Default)]
pub struct Context {
    scope: Arc<Scope>,
    lifetime: Arc<Lifetime>,
}

impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state();
        f.debug_struct("Context").field("state", &state).finish()
    }
}

/// A reference that keeps neither the scope nor the lifetime alive.
///
/// Capture a `WeakContext` in a callback stored by the same context to avoid
/// a reference cycle. [`Self::upgrade`] can succeed after disposal if both
/// the scope and the lifetime still exist.
#[derive(Clone)]
pub struct WeakContext {
    scope: Weak<Scope>,
    lifetime: Weak<Lifetime>,
}

impl fmt::Debug for WeakContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.upgrade().map(|context| context.state());
        f.debug_struct("WeakContext")
            .field("state", &state)
            .finish()
    }
}

impl WeakContext {
    /// Returns a handle if both halves still exist, even after disposal.
    #[inline]
    pub fn upgrade(&self) -> Option<Context> {
        Some(Context {
            scope: self.scope.upgrade()?,
            lifetime: self.lifetime.upgrade()?,
        })
    }
}

impl Context {
    /// Creates an empty root context.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a weak handle suitable for capture in a cleanup callback.
    #[inline]
    pub fn downgrade(&self) -> WeakContext {
        WeakContext {
            scope: Arc::downgrade(&self.scope),
            lifetime: Arc::downgrade(&self.lifetime),
        }
    }

    /// Takes a snapshot of the lifetime state, which may change concurrently.
    #[inline]
    pub fn state(&self) -> State {
        self.lifetime.state()
    }

    /// Returns whether the context currently accepts registrations.
    #[inline]
    pub fn is_active(&self) -> bool {
        self.state().is_active()
    }

    /// Returns whether disposal has finished, including child disposal.
    #[inline]
    pub fn is_disposed(&self) -> bool {
        self.state().is_disposed()
    }

    /// Creates a child lifetime sharing this scope. Registrations made through
    /// either context are visible to both.
    ///
    /// Disposing the child removes its registrations without disposing
    /// the parent. Disposing the parent also disposes the child.
    #[inline]
    pub fn child(&self) -> Result<Self> {
        Ok(Self {
            scope: Arc::clone(&self.scope),
            lifetime: self.lifetime.child()?,
        })
    }

    /// Creates a child context with a fresh, empty scope.
    ///
    /// Services from this scope are not visible there. Disposal rules match
    /// [`child`][Self::child].
    #[inline]
    pub fn isolate(&self) -> Result<Self> {
        Ok(Self {
            scope: Arc::new(Scope::default()),
            lifetime: self.lifetime.child()?,
        })
    }

    /// Imports the live local services of `source` into this context as a
    /// snapshot.
    ///
    /// Services linked from `source` are not imported. Later registrations in
    /// `source` are not imported. Identical entries
    /// are skipped and inactive entries can be replaced. If two distinct live
    /// entries share a name, [`Error::DuplicateService`] aborts the entire import.
    ///
    /// Imports follow the original registration's lifetime. The source context
    /// need not be active. The receiver must be active even for an empty source
    /// or a shared scope. Returns a clone of the receiver.
    pub fn extend(&self, source: &Self) -> Result<Self> {
        self.scope.extend(&source.scope, &self.lifetime)?;
        Ok(self.clone())
    }

    /// Creates a child context with an independent snapshot of the current live
    /// local services in this scope.
    ///
    /// Linked services are not copied. Later registrations and changes in this
    /// scope do not propagate to the child. Equivalent to
    /// [`isolate`][Self::isolate] followed by [`extend`][Self::extend] from
    /// this context, so disposal rules and import lifetimes match those
    /// operations.
    #[inline]
    pub fn fork(&self) -> Result<Self> {
        let child = self.isolate()?;
        child.scope.extend(&self.scope, &child.lifetime)?;
        Ok(child)
    }

    /// Links the scope of `other` into this scope until the returned handle or
    /// this context is disposed.
    ///
    /// Lookups consider this scope and the local services of each directly
    /// linked scope, without following their links. Distinct live entries with
    /// the same name cause [`Error::DuplicateService`]. Repeated joins each add
    /// an independent link, joining this same scope has no visible effect, and
    /// only this context must be active. The target scope stays weakly
    /// referenced and may be disposed or dropped later.
    pub fn join(&self, other: &Self) -> Result<Disposable> {
        self.scope.join(&other.scope, &self.lifetime)
    }

    /// Registers `service` in this scope under its [`Service::name`].
    ///
    /// A live entry with the same name causes [`Error::DuplicateService`].
    /// An inactive entry can be replaced. Registration fails with
    /// [`Error::ContextInactive`] once disposal starts.
    ///
    /// The context owns the registration. Call [`Disposable::dispose`] to
    /// remove it early. Existing service handles remain valid.
    pub fn provide<S: Service + ?Sized>(&self, service: Arc<S>) -> Result<Disposable> {
        self.scope.provide(&self.lifetime, service)
    }

    /// Resolves the live service of type `S` from this scope.
    ///
    /// Scans this scope and the local services of each directly linked scope by
    /// name. Returns `Ok(None)` if the name is absent or its unique live entry
    /// has a different type. Distinct live entries with the same name cause
    /// [`Error::DuplicateService`]. Queries read the scope even after context
    /// disposal. A concurrent removal can end visibility during lookup. The
    /// returned `Arc` keeps the service alive independently of its registration.
    pub fn get<S: Service + ?Sized>(&self) -> Result<Option<Arc<S>>> {
        self.scope.lookup(&S::name(), Arc::clone)
    }

    /// Checks for a live service of type `S` using [`Self::get`] semantics.
    /// Returns [`Error::DuplicateService`] when the name is ambiguous. A later
    /// lookup may see a different registration or none at all.
    pub fn has<S: Service + ?Sized>(&self) -> Result<bool> {
        self.scope
            .lookup::<S, _>(&S::name(), |_| ())
            .map(|entry| entry.is_some())
    }

    /// Like [`Self::get`], but returns [`Error::MissingService`] if lookup
    /// yields `Ok(None)`. Duplicate names propagate as
    /// [`Error::DuplicateService`].
    pub fn require<S: Service + ?Sized>(&self) -> Result<Arc<S>> {
        let name = S::name();
        self.scope
            .lookup(&name, Arc::clone)?
            .ok_or(Error::MissingService { name })
    }

    /// Registers `effect` as a cleanup run when the context is disposed or
    /// the returned [`Disposable`] is disposed, whichever comes first.
    ///
    /// Context disposal runs remaining effects in reverse registration order.
    /// Registration fails with [`Error::ContextInactive`] once disposal starts.
    /// A cleanup panic propagates and consumes the effect.
    pub fn effect(&self, effect: impl FnOnce() + Send + 'static) -> Result<Disposable> {
        self.lifetime.effect(effect)
    }

    /// Reserves a place in disposal order, then calls `setup` with its handle.
    /// Returns [`Error::ContextInactive`] without calling `setup` if disposal
    /// has already started.
    ///
    /// Cancellation during setup leaves setup running. If cancelled or if
    /// context disposal starts before commit, the returned cleanup runs
    /// immediately and the handle is already disposed. Otherwise the cleanup
    /// is registered like [`Self::effect`].
    ///
    /// Panics propagate. A setup panic removes only the reservation. A cleanup
    /// that panics is never retried.
    ///
    /// ```
    /// let context = veynu::Context::new();
    /// let handle = context.effect_with(|handle| {
    ///     handle.dispose().unwrap();
    ///     || println!("cancelled during setup")
    /// })?;
    /// assert!(handle.is_disposed());
    /// # Ok::<(), veynu::Error>(())
    /// ```
    pub fn effect_with<F, D>(&self, setup: F) -> Result<Disposable>
    where
        F: FnOnce(Disposable) -> D,
        D: FnOnce() + Send + 'static,
    {
        self.lifetime.effect_with(setup)
    }

    /// Disposes the context and every child lifetime it opened.
    ///
    /// Success guarantees that all setup and cleanup callbacks here and in
    /// descendants have ended. Repeated disposal after success is a no-op.
    /// Disposal proceeds in reverse registration order and stops at unfinished
    /// setup or cleanup with [`Error::ContextBusy`]. Reaching pending setup
    /// cancels its registration. A cleanup panic propagates and consumes that
    /// cleanup. In either case the context stays in [`State::Disposing`] and
    /// rejects registrations. Retry disposal after the callback ends.
    #[inline]
    pub fn dispose(&self) -> Result<()> {
        self.lifetime.dispose()
    }
}

impl PartialEq for Context {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.scope, &other.scope) && Arc::ptr_eq(&self.lifetime, &other.lifetime)
    }
}

impl Eq for Context {}
