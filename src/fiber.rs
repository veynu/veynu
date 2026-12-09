use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use crate::effect::{Disposable, Effect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiberState {
    Active,
    Disposing,
    Disposed,
}

struct FiberInner {
    state: Cell<FiberState>,
    effects: RefCell<Vec<Disposable>>,
}

#[derive(Clone)]
pub(crate) struct Fiber {
    inner: Rc<FiberInner>,
}

impl Fiber {
    pub(crate) fn new() -> Self {
        Self {
            inner: Rc::new(FiberInner {
                state: Cell::new(FiberState::Active),
                effects: RefCell::new(Vec::new()),
            }),
        }
    }

    pub(crate) fn state(&self) -> FiberState {
        self.inner.state.get()
    }

    pub(crate) fn effect(&self, effect: Effect) -> std::result::Result<Disposable, Effect> {
        if self.state() != FiberState::Active {
            return Err(effect);
        }

        let disposable = Disposable::new(effect);
        self.inner.effects.borrow_mut().push(disposable.clone());
        Ok(disposable)
    }

    pub(crate) async fn dispose(&self) {
        if self.state() != FiberState::Active {
            return;
        }

        self.inner.state.set(FiberState::Disposing);
        let effects = self.inner.effects.take();
        for effect in effects.into_iter().rev() {
            effect.dispose().await;
        }
        self.inner.state.set(FiberState::Disposed);
    }
}
