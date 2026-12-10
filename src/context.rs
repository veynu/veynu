use std::{any::Any, collections::HashMap, sync::Arc};

use parking_lot::Mutex;
use smol_str::SmolStr;

use crate::effect::{Disposable, Effect};
use crate::fiber::{Fiber, FiberState};
use crate::{Error, Plugin, Result, Service};

type Value = Arc<dyn Any + Send + Sync>;
type Slot = Arc<Mutex<Option<Value>>>;
type Slots = HashMap<SmolStr, Slot>;

#[derive(Clone)]
pub struct Context {
    services: Arc<Mutex<Slots>>,
    isolated: Arc<Slots>,
    root: Fiber,
    fiber: Fiber,
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

impl Context {
    pub fn new() -> Self {
        let fiber = Fiber::new();
        Self {
            services: Arc::default(),
            isolated: Arc::default(),
            root: fiber.clone(),
            fiber,
        }
    }

    pub fn root(&self) -> Self {
        Self {
            isolated: Arc::default(),
            fiber: self.root.clone(),
            ..self.clone()
        }
    }

    pub fn isolate(&self, name: &str) -> Self {
        let mut isolated = (*self.isolated).clone();
        isolated.insert(SmolStr::new(name), Slot::default());
        Self {
            isolated: Arc::new(isolated),
            ..self.clone()
        }
    }

    pub fn fork(&self) -> Result<Self> {
        if !self.is_active() {
            return Err(Error::Closed);
        }
        let child = Self {
            fiber: Fiber::new(),
            ..self.clone()
        };
        let fiber = child.fiber.clone();
        self.fiber
            .effect(Effect::from_future(async move { fiber.dispose().await }))
            .map_err(|_| Error::Closed)?;
        Ok(child)
    }

    pub fn state(&self) -> FiberState {
        self.fiber.state()
    }

    pub fn is_active(&self) -> bool {
        self.state() == FiberState::Active
    }

    pub async fn dispose(&self) {
        self.fiber.dispose().await;
    }

    pub fn provide<S: Service + ?Sized>(&self, service: Arc<S>) -> Result<()> {
        if !self.is_active() {
            return Err(Error::Closed);
        }
        let name = SmolStr::new(service.name());
        let slot = match self.isolated.get(&name) {
            Some(slot) => slot.clone(),
            None => {
                let mut services = self.services.lock();
                services.entry(name.clone()).or_default().clone()
            }
        };

        let value: Value = Arc::new(service);
        let cleanup = Effect::from_sync({
            let (slot, value) = (slot.clone(), value.clone());
            move || {
                let removed = {
                    let mut slot = slot.lock();
                    let same = slot
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &value));
                    if same { slot.take() } else { None }
                };
                drop(removed);
            }
        });

        let mut slot = slot.lock();
        if slot.is_some() {
            let active = self.is_active();
            drop(slot);
            if active {
                return Err(Error::Duplicate(name));
            }
            return Err(Error::Closed);
        }

        match self.fiber.effect(cleanup) {
            Ok(_) => {
                *slot = Some(value);
                Ok(())
            }
            Err(cleanup) => {
                drop(slot);
                drop(cleanup);
                drop(value);
                Err(Error::Closed)
            }
        }
    }

    pub fn get<T: Service + ?Sized>(&self, name: &str) -> Option<Arc<T>> {
        let slot = match self.isolated.get(name) {
            Some(slot) => Some(slot.clone()),
            None => {
                let services = self.services.lock();
                services.get(name).cloned()
            }
        }?;
        let value = slot.lock().clone()?;
        value.downcast_ref::<Arc<T>>().cloned()
    }

    pub async fn plugin<P: Plugin>(&self, plugin: P) -> Result<Self> {
        if !self.is_active() {
            return Err(Error::Closed);
        }

        let name = SmolStr::new(plugin.name());
        let missing = |name: &str| {
            let slot = match self.isolated.get(name) {
                Some(slot) => Some(slot.clone()),
                None => {
                    let services = self.services.lock();
                    services.get(name).cloned()
                }
            };
            slot.is_none_or(|slot| slot.lock().is_none())
        };
        let missing_service = plugin
            .inject()
            .into_iter()
            .find(|d| d.is_required() && missing(d.name()));
        if let Some(dep) = missing_service {
            return Err(Error::Missing {
                plugin: name,
                service: SmolStr::new(dep.name()),
            });
        }

        let child = self.fork()?;
        let setup = plugin.setup(&child).await;
        drop(plugin);

        if let Err(source) = setup {
            child.dispose().await;
            return Err(Error::Setup {
                plugin: name,
                source,
            });
        }

        if !child.is_active() {
            return Err(Error::Closed);
        }

        Ok(child)
    }

    pub async fn effect(&self, effect: Effect) -> Result<Disposable> {
        match self.fiber.effect(effect) {
            Ok(disposable) => Ok(disposable),
            Err(effect) => {
                effect.run().await;
                Err(Error::Closed)
            }
        }
    }
}
