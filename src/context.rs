use std::sync::{Arc, Weak};

use parking_lot::RwLock;
use smol_str::SmolStr;

use crate::effect::{Disposable, Effect};
use crate::fiber::{Fiber, Resource};
use crate::scope::{Entry, Scope, State};
use crate::{Error, Result, Service};

/// A handle to a scope and its resource lifetime.
///
/// Clones share one scope and one fiber, so every handle observes the same
/// services and disposal state. The type is `Send + Sync` and works on any
/// thread without a runtime.
#[derive(Clone, Default)]
pub struct Context {
    pub(crate) scope: Arc<Scope>,
    pub(crate) fiber: Arc<Fiber>,
}

impl Context {
    /// Creates an empty root context.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a child context that shares this scope, so services visible
    /// here stay visible there.
    ///
    /// Disposing the child does not affect this context. Disposing this
    /// context disposes the child.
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
    /// The set of names is a snapshot taken now, so later registrations in
    /// `source` are not picked up. A source entry already present here with
    /// the same identity is skipped. A live entry of the same name with a
    /// different identity is a [`Error::DuplicateService`] conflict, an
    /// inactive one is replaced. Imported services remain tied to their
    /// source lifetime, so disposing them there also removes them here.
    ///
    /// Returns a clone of this receiver. Joining a context with its own
    /// scope, or with an empty source, also returns that clone.
    pub fn join(&self, source: &Self) -> Result<Self> {
        if !self.fiber.lock().state.is_active() {
            return Err(Error::FiberDisposed);
        }
        if Arc::ptr_eq(&self.scope, &source.scope) {
            return Ok(self.clone());
        }

        // The source read lock ends before receiver locks so that a join
        // joining back the other way cannot deadlock. `retained` and the
        // upgrade results must outlive the guards because dropping an `Arc`
        // can run the entry cleanup, which takes the same write lock.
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
        // Retained upgrades must outlive the fiber guard, their drop can
        // reenter through the cleanup closure under that lock.
        {
            let inner = self.fiber.lock();
            if !inner.state.is_active() {
                return Err(Error::FiberDisposed);
            }

            let mut services = self.scope.services.write();
            let mut is_active = |weak: &Weak<Entry>| {
                let Some(entry) = weak.upgrade() else {
                    return false;
                };
                let active = entry.state.read().is_active();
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
    /// A live registration of the same name is a
    /// [`Error::DuplicateService`] conflict, an inactive one is replaced.
    /// On success the receiver keeps the registration and the returned
    /// [`Disposable`] removes it early and runs its cleanup. Providing
    /// into a disposed or disposing context fails with
    /// [`Error::FiberDisposed`].
    pub fn provide<S: Service + ?Sized>(&self, service: Arc<S>) -> Result<Disposable> {
        let name = S::name();
        let entry = Arc::new(Entry {
            state: RwLock::new(State::Active),
            value: Box::new(service),
        });
        let weak = Arc::downgrade(&entry);
        let cleanup = {
            let scope = Arc::downgrade(&self.scope);
            let name = name.clone();
            Box::new(move || {
                let scope = scope.upgrade();
                let mut services = scope.as_ref().map(|scope| scope.services.write());

                *entry.state.write() = State::Inactive;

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

        // `previous` must outlive the fiber and services guards, its drop can
        // run the replaced entry cleanup through the same locks.
        let key = {
            let mut inner = self.fiber.lock();
            if !inner.state.is_active() {
                return Err(Error::FiberDisposed);
            }

            let mut services = self.scope.services.write();
            previous = services.get(&name).and_then(Weak::upgrade);
            if previous
                .as_ref()
                .is_some_and(|entry| entry.state.read().is_active())
            {
                return Err(Error::DuplicateService(name));
            }

            services.reserve(1);
            inner.resources.reserve(1);
            let key = inner.resources.push_back(Resource::Effect(Some(cleanup)));
            services.insert(name, weak);
            key
        };

        Ok(Disposable::new(Arc::downgrade(&self.fiber), key))
    }

    /// Returns the live service of type `S` from this scope.
    ///
    /// Scope visibility follows how the context was created, so a forked
    /// handle sees the parent scope and an extended one does not. Returns
    /// `None` for a missing, already disposed, or type-mismatched name.
    /// This succeeds on a disposed context, it only reads the scope.
    pub fn get<S: Service + ?Sized>(&self) -> Option<Arc<S>> {
        let name = S::name();
        let weak = {
            let services = self.scope.services.read();
            services.get(&name).cloned()
        }?;

        let entry = weak.upgrade()?;
        let state = entry.state.read();
        if state.is_inactive() {
            return None;
        }

        let value = entry.value.downcast_ref::<Arc<S>>()?.clone();
        drop(state);
        Some(value)
    }

    /// Registers `effect` as a cleanup run when the context is disposed or
    /// the returned [`Disposable`] is disposed, whichever comes first.
    ///
    /// Effects run in reverse registration order. Registering into a
    /// disposed or disposing context fails with
    /// [`Error::FiberDisposed`].
    pub fn effect(&self, effect: impl FnOnce() + Send + 'static) -> Result<Disposable> {
        let effect: Effect = Box::new(effect);

        let key = {
            let mut inner = self.fiber.lock();
            if !inner.state.is_active() {
                return Err(Error::FiberDisposed);
            }
            inner.resources.reserve(1);
            inner.resources.push_back(Resource::Effect(Some(effect)))
        };

        Ok(Disposable::new(Arc::downgrade(&self.fiber), key))
    }

    /// Disposes the context and every child lifetime it opened.
    ///
    /// Cleanups run in reverse registration order. Disposing twice is a
    /// no-op. While a cleanup is running, other [`Disposable`] handles of
    /// this context report [`Error::FiberBusy`] and a re-entrant
    /// `dispose` reports it too, retry after the cleanup finishes. An
    /// effect that panicked mid-run is consumed and does not run again.
    /// Calls on an already disposed context fail with
    /// [`Error::FiberDisposed`].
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
