use std::sync::Arc;

use parking_lot::Mutex;

use crate::effect::{Disposable, Effect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiberState {
    Active,
    Disposing,
    Disposed,
}

struct FiberInner {
    state: Mutex<State>,
}

struct State {
    state: FiberState,
    effects: Vec<Disposable>,
}

#[derive(Clone)]
pub(crate) struct Fiber {
    inner: Arc<FiberInner>,
}

impl Fiber {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(FiberInner {
                state: Mutex::new(State {
                    state: FiberState::Active,
                    effects: Vec::new(),
                }),
            }),
        }
    }

    pub(crate) fn state(&self) -> FiberState {
        self.inner.state.lock().state
    }

    pub(crate) fn effect(&self, effect: Effect) -> std::result::Result<Disposable, Effect> {
        let mut state = self.inner.state.lock();
        if state.state != FiberState::Active {
            return Err(effect);
        }

        let disposable = Disposable::new(effect);
        state.effects.push(disposable.clone());
        Ok(disposable)
    }

    pub(crate) async fn dispose(&self) {
        let effects = {
            let mut state = self.inner.state.lock();
            if state.state != FiberState::Active {
                return;
            }
            state.state = FiberState::Disposing;
            std::mem::take(&mut state.effects)
        };

        for effect in effects.into_iter().rev() {
            effect.dispose().await;
        }

        self.inner.state.lock().state = FiberState::Disposed;
    }
}
