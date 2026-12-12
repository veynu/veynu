use std::sync::{Arc, Weak};

use parking_lot::{Mutex, MutexGuard};
use trexa::{FastList, Key};

use crate::Error;
use crate::Result;
use crate::effect::{Cleanup, Effect};

pub(crate) enum Resource {
    Fiber(Arc<Fiber>),
    Effect(Option<Effect>),
}

#[derive(Default)]
pub(crate) enum State {
    #[default]
    Active,
    Disposing,
    Disposed,
}

impl State {
    #[inline]
    pub const fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }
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
pub(crate) struct Inner {
    pub(crate) state: State,
    parent: Option<Parent>,
    pub(crate) resources: FastList<Resource>,
}

#[derive(Default)]
pub(crate) struct Fiber {
    inner: Mutex<Inner>,
}

impl Fiber {
    #[inline]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock()
    }

    pub(crate) fn child(self: &Arc<Self>) -> Result<Arc<Self>> {
        let child = Arc::new(Self::new());
        let mut parent = self.inner.lock();
        if !parent.state.is_active() {
            return Err(Error::FiberDisposed);
        }

        parent.resources.reserve(1);
        let key = parent
            .resources
            .push_back(Resource::Fiber(Arc::clone(&child)));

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

        while let Some(key) = inner.resources.back_key() {
            match &mut inner.resources[key] {
                Resource::Effect(slot) => {
                    let effect = slot.take().ok_or(Error::FiberBusy)?;
                    Cleanup {
                        inner: &mut inner,
                        key,
                    }
                    .invoke(effect);
                }
                Resource::Fiber(child) => {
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
            drop(inner);

            let removed = parent_fiber.lock().resources.remove(key);
            drop(removed);
            drop(parent_fiber);

            inner = self.inner.lock();
        }
        inner.parent = None;
        inner.state = State::Disposed;
        Ok(())
    }
}
