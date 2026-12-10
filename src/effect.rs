use std::{future::Future, pin::Pin, sync::Arc};

use parking_lot::Mutex;

pub enum Effect {
    Sync(Mutex<Box<dyn FnOnce() + Send + 'static>>),
    Async(Mutex<Pin<Box<dyn Future<Output = ()> + Send + 'static>>>),
}

impl Effect {
    pub const fn is_sync(&self) -> bool {
        matches!(self, Self::Sync(..))
    }
    pub const fn is_async(&self) -> bool {
        matches!(self, Self::Async(..))
    }

    pub fn from_sync(effect: impl FnOnce() + Send + 'static) -> Self {
        Self::Sync(Mutex::new(Box::new(effect)))
    }

    pub fn from_future(future: impl Future<Output = ()> + Send + 'static) -> Self {
        Self::Async(Mutex::new(Box::pin(future)))
    }

    pub(crate) async fn run(self) {
        match self {
            Self::Sync(effect) => (effect.into_inner())(),
            Self::Async(future) => future.into_inner().await,
        }
    }
}

#[derive(Clone)]
pub struct Disposable(Arc<Mutex<Option<Effect>>>);

impl Disposable {
    pub(crate) fn new(effect: Effect) -> Self {
        Self(Arc::new(Mutex::new(Some(effect))))
    }

    pub async fn dispose(&self) {
        let effect = self.0.lock().take();
        let Some(effect) = effect else {
            return;
        };
        effect.run().await;
    }
}
