use std::fmt;
use std::sync::{Arc, Weak};

use smol_str::SmolStr;
use trexa::Key;

use crate::effect::{Disposable, Effect};
use crate::fiber::{Fiber, Resource};
use crate::scope::{Entry, EntryState, Scope};
use crate::{Error, Result, Service, State};

/// A handle to a scope and its resource lifetime.
///
/// Clones share one scope and one fiber, so every handle observes the same
/// services and disposal state. The type is `Send + Sync` and works on any
/// thread without a runtime. Dropping a handle does not invoke cleanup
/// callbacks. Call [`Self::dispose`] to run them.
#[derive(Clone, Default)]
pub struct Context {
    pub(crate) scope: Arc<Scope>,
    pub(crate) fiber: Arc<Fiber>,
}

impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state();
        f.debug_struct("Context").field("state", &state).finish()
    }
}

/// A reference that keeps neither the scope nor the fiber alive.
///
/// Capture a `WeakContext` in a callback stored by the same context to avoid
/// a reference cycle. [`Self::upgrade`] can succeed after disposal if both
/// the scope and the fiber still exist.
#[derive(Clone)]
pub struct WeakContext {
    scope: Weak<Scope>,
    fiber: Weak<Fiber>,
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
            fiber: self.fiber.upgrade()?,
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
            fiber: Arc::downgrade(&self.fiber),
        }
    }

    /// Takes a snapshot of the fiber state, which may change concurrently.
    #[inline]
    pub fn state(&self) -> State {
        self.fiber.lock().state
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
    pub fn fork(&self) -> Result<Self> {
        Ok(Self {
            scope: Arc::clone(&self.scope),
            fiber: self.fiber.child()?,
        })
    }

    /// Creates a child context with a fresh, empty scope.
    ///
    /// Services from this scope are not visible there. Disposal rules match
    /// [`fork`][Self::fork].
    #[inline]
    pub fn extend(&self) -> Result<Self> {
        Ok(Self {
            scope: Arc::new(Scope::default()),
            fiber: self.fiber.child()?,
        })
    }

    /// Imports the live services of `source` into this context.
    ///
    /// Later registrations in `source` are not imported. Identical entries
    /// are skipped and inactive entries can be replaced. If two distinct live
    /// entries share a name, [`Error::DuplicateService`] aborts the entire import.
    ///
    /// Imports follow the original registration's lifetime. The source fiber
    /// need not be active. The receiver must be active even for an empty source
    /// or a shared scope. Returns a clone of the receiver.
    pub fn join(&self, source: &Self) -> Result<Self> {
        if !self.fiber.lock().state.is_active() {
            return Err(Error::ContextInactive);
        }
        if Arc::ptr_eq(&self.scope, &source.scope) {
            return Ok(self.clone());
        }

        // Release the source lock before locking the receiver so opposite
        // joins cannot deadlock.
        let pending: Vec<(SmolStr, Weak<Entry>)> = {
            let services = source.scope.services.read();
            services
                .iter()
                .map(|(name, weak)| (name.clone(), weak.clone()))
                .collect()
        };

        if pending.is_empty() {
            return Ok(self.clone());
        }

        let mut retained: Vec<Arc<Entry>> = Vec::with_capacity(pending.len() * 2);
        // Keep upgrades past both guards. Dropping the last entry reference
        // can run a service destructor that reenters the context.
        {
            let inner = self.fiber.lock();
            if !inner.state.is_active() {
                return Err(Error::ContextInactive);
            }

            let mut services = self.scope.services.write();
            let mut is_active = |weak: &Weak<Entry>| {
                let Some(entry) = weak.upgrade() else {
                    return false;
                };
                let active = entry.state.is_active();
                retained.push(entry);
                active
            };
            let pending = pending
                .into_iter()
                .filter_map(|(name, weak)| {
                    let target = services.get(&name);
                    if target.is_some_and(|target| Weak::ptr_eq(target, &weak)) {
                        return None;
                    }
                    let occupied = target.is_some_and(&mut is_active);
                    if !is_active(&weak) {
                        return None;
                    }
                    if occupied {
                        return Some(Err(Error::DuplicateService(name)));
                    }
                    Some(Ok((name, weak)))
                })
                .collect::<Result<Vec<_>>>()?;
            services.extend(pending);
        }

        Ok(self.clone())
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
        let name = S::name();
        let entry = Arc::new(Entry {
            state: EntryState::active(),
            value: Box::new(service),
        });
        let weak = Arc::downgrade(&entry);
        let cleanup = {
            let scope = Arc::downgrade(&self.scope);
            let name = name.clone();
            Box::new(move || {
                let scope = scope.upgrade();
                let mut services = scope.as_ref().map(|scope| scope.services.write());

                entry.state.deactivate();

                if let Some(services) = services.as_mut()
                    && services
                        .get(&name)
                        .is_some_and(|current| current.as_ptr() == Arc::as_ptr(&entry))
                {
                    services.remove(&name);
                }
            })
        };

        let previous;

        // Drop the previous entry outside both locks in case its service
        // destructor calls back into the context.
        let key = {
            let mut inner = self.fiber.lock();
            if !inner.state.is_active() {
                return Err(Error::ContextInactive);
            }

            let mut services = self.scope.services.write();
            previous = services.get(&name).and_then(Weak::upgrade);
            if previous
                .as_ref()
                .is_some_and(|entry| entry.state.is_active())
            {
                return Err(Error::DuplicateService(name));
            }

            services.reserve(1);
            inner.resources.reserve(1);
            let key = inner.resources.push_back(Resource::Effect(cleanup));
            services.insert(name, weak);
            key
        };

        Ok(Disposable::new(Arc::downgrade(&self.fiber), key))
    }

    /// Returns the live service of type `S` from this scope.
    ///
    /// Returns `None` if the name is absent, inactive, or registered with a
    /// different type. Queries read the scope even after context disposal.
    /// A concurrent removal can end visibility during lookup. The returned
    /// `Arc` keeps the service alive independently of its registration.
    pub fn get<S: Service + ?Sized>(&self) -> Option<Arc<S>> {
        self.lookup(&S::name(), Arc::clone)
    }

    /// Checks for a live service of type `S` using [`Self::get`] semantics.
    /// A later lookup may see a different registration or none at all.
    pub fn has<S: Service + ?Sized>(&self) -> bool {
        self.lookup::<S, _>(&S::name(), |_| ()).is_some()
    }

    /// Like [`Self::get`], but returns [`Error::MissingService`] if lookup fails.
    pub fn require<S: Service + ?Sized>(&self) -> Result<Arc<S>> {
        let name = S::name();
        self.lookup(&name, Arc::clone)
            .ok_or(Error::MissingService { name })
    }

    fn lookup<S: Service + ?Sized, T>(
        &self,
        name: &SmolStr,
        map: impl FnOnce(&Arc<S>) -> T,
    ) -> Option<T> {
        let entry = self.scope.services.read().get(name)?.upgrade()?;
        if !entry.state.is_active() {
            return None;
        }
        entry.value.downcast_ref::<Arc<S>>().map(map)
    }

    /// Registers `effect` as a cleanup run when the context is disposed or
    /// the returned [`Disposable`] is disposed, whichever comes first.
    ///
    /// Context disposal runs remaining effects in reverse registration order.
    /// Registration fails with [`Error::ContextInactive`] once disposal starts.
    /// A cleanup panic propagates and consumes the effect.
    pub fn effect(&self, effect: impl FnOnce() + Send + 'static) -> Result<Disposable> {
        let effect: Effect = Box::new(effect);
        let key = {
            let mut inner = self.fiber.lock();
            if !inner.state.is_active() {
                return Err(Error::ContextInactive);
            }
            inner.resources.reserve(1);
            inner.resources.push_back(Resource::Effect(effect))
        };
        Ok(Disposable::new(Arc::downgrade(&self.fiber), key))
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
        // Keep the reservation through setup and any immediate cleanup, even
        // during unwinding. Only a committed effect takes over the slot.
        struct Pending<'a> {
            fiber: Option<&'a Fiber>,
            key: Key,
        }

        impl Drop for Pending<'_> {
            fn drop(&mut self) {
                if let Some(fiber) = self.fiber {
                    fiber.lock().resources.remove(self.key);
                }
            }
        }

        let key = {
            let mut inner = self.fiber.lock();
            if !inner.state.is_active() {
                return Err(Error::ContextInactive);
            }
            inner.resources.reserve(1);
            inner.resources.push_back(Resource::Pending)
        };
        let mut pending = Pending {
            fiber: Some(&self.fiber),
            key,
        };
        let handle = Disposable::new(Arc::downgrade(&self.fiber), key);
        let cleanup = setup(handle.clone());
        let mut inner = self.fiber.lock();
        if inner.state.is_active() && matches!(inner.resources[key], Resource::Pending) {
            inner.resources[key] = Resource::Effect(Box::new(cleanup));
            pending.fiber = None;
            return Ok(handle);
        }
        inner.resources[key] = Resource::Cancelled;
        drop(inner);
        cleanup();
        Ok(handle)
    }

    /// Disposes the context and every child lifetime it opened.
    ///
    /// Success guarantees that all setup and cleanup callbacks here and in
    /// descendants have ended. Repeated disposal after success is a no-op.
    /// Disposal proceeds in reverse registration order and stops at unfinished
    /// setup or cleanup with [`Error::DisposalBusy`]. Reaching pending setup
    /// cancels its registration. A cleanup panic propagates and consumes that
    /// cleanup. In either case the context stays in [`State::Disposing`] and
    /// rejects registrations. Retry disposal after the callback ends.
    #[inline]
    pub fn dispose(&self) -> Result<()> {
        self.fiber.dispose()
    }
}

impl PartialEq for Context {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.scope, &other.scope) && Arc::ptr_eq(&self.fiber, &other.fiber)
    }
}

impl Eq for Context {}
