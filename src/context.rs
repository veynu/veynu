use std::{any::Any, cell::RefCell, collections::HashMap, rc::Rc};

use smol_str::SmolStr;

use crate::effect::{Disposable, Effect};
use crate::fiber::{Fiber, FiberState};
use crate::{Error, Plugin, Result, Service};

type Value = Rc<dyn Any>;
type Slot = Rc<RefCell<Option<Value>>>;
type Slots = HashMap<SmolStr, Slot>;

#[derive(Clone)]
pub struct Context {
    services: Rc<RefCell<Slots>>,
    isolated: Rc<Slots>,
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
            services: Rc::default(),
            isolated: Rc::default(),
            root: fiber.clone(),
            fiber,
        }
    }

    pub fn root(&self) -> Self {
        Self {
            isolated: Rc::default(),
            fiber: self.root.clone(),
            ..self.clone()
        }
    }

    pub fn isolate(&self, name: &str) -> Self {
        let mut isolated = (*self.isolated).clone();
        isolated.insert(SmolStr::new(name), Slot::default());
        Self {
            isolated: Rc::new(isolated),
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

    pub fn provide<S: Service + ?Sized>(&self, service: Rc<S>) -> Result<()> {
        if !self.is_active() {
            return Err(Error::Closed);
        }
        let slot = match self.isolated.get(service.name()) {
            Some(slot) => slot.clone(),
            None => self
                .services
                .borrow_mut()
                .entry(SmolStr::new(service.name()))
                .or_default()
                .clone(),
        };
        if slot.borrow().is_some() {
            return Err(Error::Duplicate(SmolStr::new(service.name())));
        }

        let value: Value = Rc::new(service);
        let cleanup = Effect::from_sync({
            let (slot, value) = (slot.clone(), value.clone());
            move || {
                let removed = {
                    let mut slot = slot.borrow_mut();
                    if slot.as_ref().is_some_and(|c| Rc::ptr_eq(c, &value)) {
                        slot.take()
                    } else {
                        None
                    }
                };
                drop(removed);
            }
        });
        self.fiber.effect(cleanup).map_err(|_| Error::Closed)?;
        *slot.borrow_mut() = Some(value);
        Ok(())
    }

    pub fn get<T: Service + ?Sized>(&self, name: &str) -> Option<Rc<T>> {
        let slot = match self.isolated.get(name) {
            Some(slot) => slot.clone(),
            None => self.services.borrow().get(name)?.clone(),
        };
        let value = slot.borrow().clone()?;
        value.downcast_ref::<Rc<T>>().cloned()
    }

    pub async fn plugin<P: Plugin>(&self, plugin: P) -> Result<Self> {
        if !self.is_active() {
            return Err(Error::Closed);
        }

        let name = SmolStr::new(plugin.name());
        let missing = |name: &str| match self.isolated.get(name) {
            Some(slot) => slot.borrow().is_none(),
            None => self
                .services
                .borrow()
                .get(name)
                .is_none_or(|slot| slot.borrow().is_none()),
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
