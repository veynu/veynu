use std::fmt;
use std::mem;
use std::sync::Weak;

use parking_lot::MutexGuard;
use trexa::Key;

use crate::fiber::{Fiber, Inner, Resource};
use crate::{Error, Result};

/// A user cleanup registered with a context.
///
/// Effects are boxed closures so that [`crate::Context::effect`] accepts a
/// closure directly. They are invoked at most once.
pub type Effect = Box<dyn FnOnce() + Send + 'static>;

/// A handle to one registration inside a context.
///
/// Clones share a weak reference to the registration. Dropping the handle
/// leaves the registration in place.
#[derive(Clone)]
pub struct Disposable {
    fiber: Weak<Fiber>,
    key: Key,
}

impl fmt::Debug for Disposable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let disposed = self.is_disposed();
        f.debug_struct("Disposable")
            .field("disposed", &disposed)
            .finish()
    }
}

impl Disposable {
    #[inline]
    pub(crate) const fn new(fiber: Weak<Fiber>, key: Key) -> Self {
        Self { fiber, key }
    }

    /// Returns whether the registration was cancelled, removed, or lost its fiber.
    /// Cancellation counts immediately, even during setup or its immediate
    /// cleanup. A committed effect counts only once its cleanup ends.
    pub fn is_disposed(&self) -> bool {
        self.fiber.upgrade().is_none_or(|fiber| {
            matches!(
                fiber.lock().resources.get(self.key),
                None | Some(Resource::Cancelled)
            )
        })
    }

    /// Cancels a pending registration without interrupting setup, or runs a
    /// committed cleanup once.
    /// Repeated cancellation and disposal of a removed registration are no-ops.
    ///
    /// Returns [`Error::DisposalBusy`] if committed cleanup is running or context
    /// disposal has claimed the remaining effects. In the latter case, retry
    /// [`crate::Context::dispose`]. A cleanup panic propagates after removal.
    pub fn dispose(&self) -> Result<()> {
        let Some(fiber) = self.fiber.upgrade() else {
            return Ok(());
        };
        let mut inner = fiber.lock();
        let active = inner.state.is_active();
        match inner.resources.get_mut(self.key) {
            Some(slot @ Resource::Pending) => {
                *slot = Resource::Cancelled;
            }
            Some(Resource::Effect(_)) if active => Cleanup {
                inner: &mut inner,
                key: self.key,
            }
            .invoke(),
            Some(Resource::Effect(_) | Resource::Disposing) => return Err(Error::DisposalBusy),
            _ => {}
        }
        Ok(())
    }
}

pub(crate) struct Cleanup<'a, 'm> {
    pub(crate) inner: &'a mut MutexGuard<'m, Inner>,
    pub(crate) key: Key,
}

impl Cleanup<'_, '_> {
    #[inline]
    pub(crate) fn invoke(self) {
        let slot = &mut self.inner.resources[self.key];
        // Leave a busy sentinel while user code runs unlocked. The guard
        // relocks before Drop removes the slot, including on unwind.
        let Resource::Effect(effect) = mem::replace(slot, Resource::Disposing) else {
            unreachable!()
        };
        MutexGuard::unlocked(self.inner, effect);
    }
}

impl Drop for Cleanup<'_, '_> {
    fn drop(&mut self) {
        self.inner.resources.remove(self.key);
    }
}
