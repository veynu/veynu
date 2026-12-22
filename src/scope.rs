use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use parking_lot::RwLock;
use smol_str::SmolStr;
use trexa::FastList;

use crate::fiber::Fiber;
use crate::{Disposable, Error, Result, Service};

#[derive(Default)]
pub(crate) struct Scope {
    inner: RwLock<Inner>,
}

#[derive(Default)]
struct Inner {
    services: HashMap<SmolStr, Weak<Entry>>,
    links: FastList<Weak<Scope>>,
}

struct Entry {
    active: AtomicBool,
    value: Box<dyn Any + Send + Sync>,
}

impl Entry {
    fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }
}

impl Scope {
    fn local(&self, name: &SmolStr) -> Option<Arc<Entry>> {
        let entry = self.inner.read().services.get(name)?.upgrade()?;
        entry.is_active().then_some(entry)
    }

    pub(crate) fn lookup<S: Service + ?Sized, T>(
        &self,
        name: &SmolStr,
        map: impl FnOnce(&Arc<S>) -> T,
    ) -> Result<Option<T>> {
        let (local, links) = {
            let inner = self.inner.read();
            (
                inner.services.get(name).and_then(Weak::upgrade),
                inner.links.values().cloned().collect::<Vec<_>>(),
            )
        };
        let mut found = local.filter(|entry| entry.is_active());

        for link in links {
            let Some(scope) = link.upgrade() else {
                continue;
            };
            let Some(entry) = scope.local(name) else {
                continue;
            };
            if let Some(existing) = &found {
                if Arc::ptr_eq(existing, &entry) {
                    continue;
                }
                if existing.is_active() {
                    return Err(Error::DuplicateService(name.clone()));
                }
            }
            found = Some(entry);
        }

        Ok(found.and_then(|entry| entry.value.downcast_ref::<Arc<S>>().map(map)))
    }

    pub(crate) fn join(
        self: &Arc<Self>,
        target: &Arc<Self>,
        fiber: &Arc<Fiber>,
    ) -> Result<Disposable> {
        if Arc::ptr_eq(self, target) {
            return fiber.register(|| Ok(Box::new(|| {})));
        }

        let target = Arc::downgrade(target);
        let scope = Arc::downgrade(self);
        fiber.register(|| {
            let mut inner = self.inner.write();
            inner.links.reserve(1);
            let key = inner.links.push_back(target);
            Ok(Box::new(move || {
                if let Some(scope) = scope.upgrade() {
                    scope.inner.write().links.remove(key);
                }
            }))
        })
    }

    pub(crate) fn extend(&self, source: &Self, fiber: &Fiber) -> Result<()> {
        if std::ptr::eq(self, source) {
            return Ok(());
        }
        // Release the source lock before locking the receiver so opposite
        // imports cannot deadlock.
        let pending: Vec<(SmolStr, Weak<Entry>)> = {
            let inner = source.inner.read();
            inner
                .services
                .iter()
                .map(|(name, weak)| (name.clone(), weak.clone()))
                .collect()
        };

        if pending.is_empty() {
            return Ok(());
        }

        let mut retained: Vec<Arc<Entry>> = Vec::with_capacity(pending.len() * 2);
        // Keep upgrades past both guards. Dropping the last entry reference
        // can run a service destructor that reenters the context.
        fiber.while_active(|| {
            let mut inner = self.inner.write();
            let mut is_active = |weak: &Weak<Entry>| {
                let Some(entry) = weak.upgrade() else {
                    return false;
                };
                let active = entry.is_active();
                retained.push(entry);
                active
            };
            let pending = pending
                .into_iter()
                .filter_map(|(name, weak)| {
                    let target = inner.services.get(&name);
                    if target.is_some_and(|target| Weak::ptr_eq(target, &weak)) {
                        return None;
                    }
                    let occupied = target.is_some_and(&mut is_active);
                    if !is_active(&weak) {
                        return None;
                    }
                    if occupied {
                        return Some(Err(Error::DuplicateService(name)));
                    }
                    Some(Ok((name, weak)))
                })
                .collect::<Result<Vec<_>>>()?;
            inner.services.extend(pending);
            Ok(())
        })
    }

    pub(crate) fn provide<S: Service + ?Sized>(
        self: &Arc<Self>,
        fiber: &Arc<Fiber>,
        service: Arc<S>,
    ) -> Result<Disposable> {
        let name = S::name();
        let entry = Arc::new(Entry {
            active: AtomicBool::new(true),
            value: Box::new(service),
        });
        let weak = Arc::downgrade(&entry);

        let mut previous = None;

        // Drop the previous entry outside both locks in case its service
        // destructor calls back into the context.
        fiber.register(|| {
            let mut inner = self.inner.write();
            previous = inner.services.get(&name).and_then(Weak::upgrade);
            if previous.as_ref().is_some_and(|entry| entry.is_active()) {
                return Err(Error::DuplicateService(name));
            }

            let cleanup_name = name.clone();
            let cleanup_entry = Arc::clone(&entry);
            let scope = Arc::downgrade(self);
            inner.services.insert(name, weak);
            Ok(Box::new(move || {
                let scope = scope.upgrade();
                let mut inner = scope.as_ref().map(|scope| scope.inner.write());

                cleanup_entry.active.store(false, Ordering::Release);

                if let Some(inner) = inner.as_mut()
                    && inner
                        .services
                        .get(&cleanup_name)
                        .is_some_and(|current| current.as_ptr() == Arc::as_ptr(&cleanup_entry))
                {
                    inner.services.remove(&cleanup_name);
                }
            }))
        })
    }
}
