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
/// Disposing it unregisters the service and runs its cleanup. The handle is
/// weak, so it never keeps the context alive, and disposing it twice is a
/// no-op.
#[derive(Clone)]
pub struct Disposable {
    fiber: Weak<Fiber>,
    key: Key,
}

impl Disposable {
    #[inline]
    pub(crate) const fn new(fiber: Weak<Fiber>, key: Key) -> Self {
        Self { fiber, key }
    }

    pub fn dispose(&self) -> Result<()> {
        let Some(fiber) = self.fiber.upgrade() else {
            return Ok(());
        };
        let mut inner = fiber.lock();
        let active = inner.state.is_active();
        let Some(Resource::Effect(slot)) = inner.resources.get_mut(self.key) else {
            return Ok(());
        };
        if !active {
            return Err(Error::FiberBusy);
        }
        let effect = slot.take().ok_or(Error::FiberBusy)?;
        Cleanup {
            inner: &mut inner,
            key: self.key,
        }
        .invoke(effect);
        Ok(())
    }
}

pub(crate) struct Cleanup<'a, 'm> {
    pub(crate) inner: &'a mut MutexGuard<'m, Inner>,
    pub(crate) key: Key,
}

impl Cleanup<'_, '_> {
    #[inline]
    pub(crate) fn invoke(self, effect: Effect) {
        MutexGuard::unlocked(self.inner, effect);
    }
}

impl Drop for Cleanup<'_, '_> {
    fn drop(&mut self) {
        self.inner.resources.remove(self.key);
    }
}
