use std::{cell::Cell, future::Future, pin::Pin, rc::Rc};

pub enum Effect {
    Sync(Box<dyn FnOnce() + 'static>),
    Async(Pin<Box<dyn Future<Output = ()> + 'static>>),
}

impl Effect {
    pub const fn is_sync(&self) -> bool {
        matches!(self, Self::Sync(..))
    }
    pub const fn is_async(&self) -> bool {
        matches!(self, Self::Async(..))
    }

    pub fn from_sync(effect: impl FnOnce() + 'static) -> Self {
        Self::Sync(Box::new(effect))
    }

    pub fn from_future(future: impl Future<Output = ()> + 'static) -> Self {
        Self::Async(Box::pin(future))
    }

    pub(crate) async fn run(self) {
        match self {
            Self::Sync(effect) => effect(),
            Self::Async(future) => future.await,
        }
    }
}

#[derive(Clone)]
pub struct Disposable(Rc<Cell<Option<Effect>>>);

impl Disposable {
    pub(crate) fn new(effect: Effect) -> Self {
        Self(Rc::new(Cell::new(Some(effect))))
    }

    pub async fn dispose(&self) {
        let Some(effect) = self.0.take() else {
            return;
        };
        effect.run().await;
    }
}
