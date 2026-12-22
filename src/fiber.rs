use std::mem;
use std::sync::{Arc, Weak};

use parking_lot::{Mutex, MutexGuard};
use trexa::{FastList, Key};

use crate::effect::{Disposable, Effect};
use crate::{Error, Result};

enum Slot {
    Child(Arc<Fiber>),
    Effect(Effect),
    Pending,
    Cancelled,
    Cleaning,
}

/// A snapshot of a context’s lifecycle.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The context accepts registrations and new children.
    #[default]
    Active,
    /// Disposal has started and may need to be retried.
    Disposing,
    /// Disposal has finished for this context and its descendants.
    Disposed,
}

impl State {
    /// Returns whether this state is [`Self::Active`].
    #[inline]
    pub const fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }
    /// Returns whether this state is [`Self::Disposed`].
    #[inline]
    pub const fn is_disposed(&self) -> bool {
        matches!(self, Self::Disposed)
    }
}

struct Parent {
    fiber: Weak<Fiber>,
    key: Key,
}

#[derive(Default)]
struct Inner {
    state: State,
    parent: Option<Parent>,
    slots: FastList<Slot>,
}

#[derive(Default)]
pub(crate) struct Fiber {
    inner: Mutex<Inner>,
}

impl Fiber {
    pub(crate) fn state(&self) -> State {
        self.inner.lock().state
    }

    fn active(&self) -> Result<MutexGuard<'_, Inner>> {
        let inner = self.inner.lock();
        if !inner.state.is_active() {
            return Err(Error::ContextInactive);
        }
        Ok(inner)
    }

    pub(crate) fn while_active<T>(&self, action: impl FnOnce() -> Result<T>) -> Result<T> {
        let _inner = self.active()?;
        action()
    }

    pub(crate) fn register(
        self: &Arc<Self>,
        prepare: impl FnOnce() -> Result<Effect>,
    ) -> Result<Disposable> {
        let mut inner = self.active()?;
        inner.slots.reserve(1);
        let effect = prepare()?;
        let key = inner.slots.push_back(Slot::Effect(effect));
        Ok(Disposable::new(Arc::downgrade(self), key))
    }

    pub(crate) fn effect_with<F, D>(self: &Arc<Self>, setup: F) -> Result<Disposable>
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
                    fiber.inner.lock().slots.remove(self.key);
                }
            }
        }

        let key = {
            let mut inner = self.active()?;
            inner.slots.reserve(1);
            inner.slots.push_back(Slot::Pending)
        };
        let mut pending = Pending {
            fiber: Some(self),
            key,
        };
        let handle = Disposable::new(Arc::downgrade(self), key);
        let cleanup = setup(handle.clone());
        let mut inner = self.inner.lock();
        if inner.state.is_active() && matches!(inner.slots[key], Slot::Pending) {
            inner.slots[key] = Slot::Effect(Box::new(cleanup));
            pending.fiber = None;
            return Ok(handle);
        }
        inner.slots[key] = Slot::Cancelled;
        drop(inner);
        cleanup();
        Ok(handle)
    }

    pub(crate) fn slot_disposed(&self, key: Key) -> bool {
        matches!(
            self.inner.lock().slots.get(key),
            None | Some(Slot::Cancelled)
        )
    }

    pub(crate) fn dispose_slot(&self, key: Key) -> Result<()> {
        let mut inner = self.inner.lock();
        let active = inner.state.is_active();
        match inner.slots.get_mut(key) {
            Some(slot @ Slot::Pending) => {
                *slot = Slot::Cancelled;
            }
            Some(Slot::Effect(_)) if active => Cleanup {
                inner: &mut inner,
                key,
            }
            .invoke(),
            Some(Slot::Effect(_) | Slot::Cleaning) => return Err(Error::ContextBusy),
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn child(self: &Arc<Self>) -> Result<Arc<Self>> {
        let child = Arc::new(Self::default());
        let mut parent = self.active()?;

        parent.slots.reserve(1);
        let key = parent.slots.push_back(Slot::Child(Arc::clone(&child)));

        {
            let mut child_inner = child.inner.lock();
            child_inner.parent = Some(Parent {
                fiber: Arc::downgrade(self),
                key,
            });
        }

        drop(parent);
        Ok(child)
    }

    pub(crate) fn dispose(&self) -> Result<()> {
        let mut inner = self.inner.lock();
        if inner.state.is_disposed() {
            return Ok(());
        }
        inner.state = State::Disposing;

        while let Some(key) = inner.slots.back_key() {
            match &mut inner.slots[key] {
                slot @ Slot::Pending => {
                    *slot = Slot::Cancelled;
                    return Err(Error::ContextBusy);
                }
                Slot::Cancelled | Slot::Cleaning => return Err(Error::ContextBusy),
                Slot::Effect(_) => {
                    Cleanup {
                        inner: &mut inner,
                        key,
                    }
                    .invoke();
                }
                Slot::Child(child) => {
                    let child = Arc::clone(child);
                    drop(inner);
                    child.dispose()?;
                    inner = self.inner.lock();
                }
            }
        }

        let parent = inner
            .parent
            .as_ref()
            .and_then(|parent| parent.fiber.upgrade().map(|fiber| (parent.key, fiber)));
        if let Some((key, parent_fiber)) = parent {
            // Lock parent before child as in child creation. Another disposer
            // may finish detaching the child while its lock is released.
            drop(inner);

            let mut parent_inner = parent_fiber.inner.lock();
            let mut inner = self.inner.lock();
            if inner.state.is_disposed() {
                return Ok(());
            }
            inner.parent = None;
            inner.state = State::Disposed;
            let removed = parent_inner.slots.remove(key);
            drop(inner);
            drop(parent_inner);
            drop(removed);
            return Ok(());
        }
        inner.parent = None;
        inner.state = State::Disposed;
        Ok(())
    }
}

struct Cleanup<'a, 'm> {
    inner: &'a mut MutexGuard<'m, Inner>,
    key: Key,
}

impl Cleanup<'_, '_> {
    #[inline]
    fn invoke(self) {
        let slot = &mut self.inner.slots[self.key];
        // Leave a busy sentinel while user code runs unlocked. The guard
        // relocks before Drop removes the slot, including on unwind.
        let Slot::Effect(effect) = mem::replace(slot, Slot::Cleaning) else {
            unreachable!()
        };
        MutexGuard::unlocked(self.inner, effect);
    }
}

impl Drop for Cleanup<'_, '_> {
    fn drop(&mut self) {
        self.inner.slots.remove(self.key);
    }
}
