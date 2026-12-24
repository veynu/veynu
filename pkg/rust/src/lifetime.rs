use std::mem;
use std::sync::{Arc, Weak};

use parking_lot::{Mutex, MutexGuard};
use trexa::{FastList, Key};

use crate::effect::{Disposable, Effect};
use crate::{Error, Result};

enum Slot {
    Child(Arc<Lifetime>),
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
    lifetime: Weak<Lifetime>,
    key: Key,
}

#[derive(Default)]
struct Inner {
    state: State,
    parent: Option<Parent>,
    slots: FastList<Slot>,
}

#[derive(Default)]
pub(crate) struct Lifetime {
    inner: Mutex<Inner>,
}

pub(crate) struct Active<'a> {
    lifetime: &'a Arc<Lifetime>,
    inner: MutexGuard<'a, Inner>,
}

impl Active<'_> {
    pub(crate) fn effect(&mut self, effect: impl FnOnce() + Send + 'static) -> Disposable {
        let key = self.inner.slots.push_back(Slot::Effect(Box::new(effect)));
        Disposable::new(Arc::downgrade(self.lifetime), key)
    }
}

impl Lifetime {
    pub(crate) fn state(&self) -> State {
        self.inner.lock().state
    }

    pub(crate) fn active(self: &Arc<Self>) -> Result<Active<'_>> {
        let inner = self.inner.lock();
        if !inner.state.is_active() {
            return Err(Error::ContextInactive);
        }
        Ok(Active {
            lifetime: self,
            inner,
        })
    }

    pub(crate) fn prepare(self: &Arc<Self>) -> Result<Active<'_>> {
        let mut active = self.active()?;
        active.inner.slots.reserve(1);
        Ok(active)
    }

    pub(crate) fn effect(
        self: &Arc<Self>,
        effect: impl FnOnce() + Send + 'static,
    ) -> Result<Disposable> {
        Ok(self.prepare()?.effect(effect))
    }

    pub(crate) fn effect_with<F, D>(self: &Arc<Self>, setup: F) -> Result<Disposable>
    where
        F: FnOnce(Disposable) -> D,
        D: FnOnce() + Send + 'static,
    {
        let key = self.prepare()?.inner.slots.push_back(Slot::Pending);
        let mut pending = SlotGuard::new(self, key);
        let handle = Disposable::new(Arc::downgrade(self), key);
        let cleanup = setup(handle.clone());
        let mut inner = self.inner.lock();
        if inner.state.is_active() && matches!(inner.slots[key], Slot::Pending) {
            inner.slots[key] = Slot::Effect(Box::new(cleanup));
            pending.key = None;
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
            Some(Slot::Effect(_)) if active => drop(self.cleanup(inner, key)),
            Some(Slot::Effect(_) | Slot::Cleaning) => return Err(Error::ContextBusy),
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn child(self: &Arc<Self>) -> Result<Arc<Self>> {
        let child = Arc::new(Self::default());
        let mut parent = self.prepare()?;
        let key = parent
            .inner
            .slots
            .push_back(Slot::Child(Arc::clone(&child)));

        {
            let mut child_inner = child.inner.lock();
            child_inner.parent = Some(Parent {
                lifetime: Arc::downgrade(self),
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
                Slot::Effect(_) => inner = self.cleanup(inner, key),
                Slot::Child(child) => {
                    let child = Arc::clone(child);
                    drop(inner);
                    child.dispose()?;
                    inner = self.inner.lock();
                }
            }
        }

        self.finish(inner);
        Ok(())
    }

    fn cleanup<'a>(&'a self, mut inner: MutexGuard<'a, Inner>, key: Key) -> MutexGuard<'a, Inner> {
        // Leave a busy sentinel while user code runs unlocked. The guard
        // removes the slot on unwind.
        let Slot::Effect(effect) = mem::replace(&mut inner.slots[key], Slot::Cleaning) else {
            unreachable!()
        };
        drop(inner);
        let mut guard = SlotGuard::new(self, key);
        effect();
        let mut inner = self.inner.lock();
        guard.key = None;
        inner.slots.remove(key);
        inner
    }

    fn finish(&self, mut inner: MutexGuard<'_, Inner>) {
        let parent = inner.parent.as_ref().and_then(|parent| {
            parent
                .lifetime
                .upgrade()
                .map(|lifetime| (parent.key, lifetime))
        });
        if let Some((key, parent_lifetime)) = parent {
            drop(inner);

            let mut parent_inner = parent_lifetime.inner.lock();
            let mut inner = self.inner.lock();
            if inner.state.is_disposed() {
                return;
            }
            inner.parent = None;
            inner.state = State::Disposed;
            let removed = parent_inner.slots.remove(key);
            drop(inner);
            drop(parent_inner);
            drop(removed);
            return;
        }
        inner.parent = None;
        inner.state = State::Disposed;
    }
}

struct SlotGuard<'a> {
    lifetime: &'a Lifetime,
    key: Option<Key>,
}

impl<'a> SlotGuard<'a> {
    fn new(lifetime: &'a Lifetime, key: Key) -> Self {
        Self {
            lifetime,
            key: Some(key),
        }
    }
}

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        if let Some(key) = self.key {
            self.lifetime.inner.lock().slots.remove(key);
        }
    }
}
