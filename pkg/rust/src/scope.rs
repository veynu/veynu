use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use ecow::EcoVec;
use smol_str::SmolStr;

use crate::lifetime::Lifetime;
use crate::snapshot::Snapshot;
use crate::{Disposable, Error, Result, Service};

#[derive(Default)]
pub(crate) struct Scope {
    inner: Snapshot<Inner>,
}

#[derive(Clone, Default)]
struct Inner {
    services: HashMap<SmolStr, Weak<Entry>>,
    links: EcoVec<Link>,
}

#[derive(Clone)]
struct Link {
    target: Weak<Scope>,
    count: usize,
}

struct Entry {
    active: AtomicBool,
    value: Box<dyn Any + Send + Sync>,
}

impl Inner {
    fn link(&mut self, target: &Weak<Scope>) {
        if let Some(i) = self
            .links
            .iter()
            .position(|link| link.target.ptr_eq(target))
        {
            self.links.make_mut()[i].count += 1;
        } else {
            self.links.push(Link {
                target: target.clone(),
                count: 1,
            });
        }
    }

    fn unlink(&mut self, target: &Weak<Scope>) {
        let i = self
            .links
            .iter()
            .position(|link| link.target.ptr_eq(target))
            .expect("registered target must remain linked until disposal");
        if self.links[i].count > 1 {
            self.links.make_mut()[i].count -= 1;
        } else if self.links.len() == 1 {
            self.links = EcoVec::new();
        } else {
            self.links.remove(i);
        }
    }
}

impl Entry {
    fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    fn resolve(weak: &Weak<Self>) -> Option<Arc<Self>> {
        let entry = weak.upgrade()?;
        entry.is_active().then_some(entry)
    }
}

impl Scope {
    pub(crate) fn lookup<S: Service + ?Sized, T>(
        &self,
        name: &SmolStr,
        map: impl FnOnce(&Arc<S>) -> T,
    ) -> Result<Option<T>> {
        let inner = self.inner.read();
        let mut found = inner.services.get(name).and_then(Entry::resolve);

        for link in &inner.links {
            let Some(scope) = link.target.upgrade() else {
                continue;
            };
            let snapshot = scope.inner.read();
            let Some(weak) = snapshot.services.get(name) else {
                continue;
            };
            if found
                .as_ref()
                .is_some_and(|entry| Arc::as_ptr(entry) == weak.as_ptr())
            {
                continue;
            }
            let Some(entry) = Entry::resolve(weak) else {
                continue;
            };
            if found.as_ref().is_some_and(|entry| entry.is_active()) {
                return Err(Error::DuplicateService(name.clone()));
            }
            found = Some(entry);
        }

        Ok(found.and_then(|entry| entry.value.downcast_ref::<Arc<S>>().map(map)))
    }

    pub(crate) fn join(
        self: &Arc<Self>,
        target: &Arc<Self>,
        lifetime: &Arc<Lifetime>,
    ) -> Result<Disposable> {
        if Arc::ptr_eq(self, target) {
            return lifetime.effect(|| {});
        }

        let target = Arc::downgrade(target);
        let scope = Arc::downgrade(self);
        let mut active = lifetime.prepare()?;
        self.inner.write().link(&target);
        Ok(active.effect(move || {
            if let Some(scope) = scope.upgrade() {
                scope.inner.write().unlink(&target);
            }
        }))
    }

    pub(crate) fn extend(&self, source: &Self, lifetime: &Arc<Lifetime>) -> Result<()> {
        // Read the source snapshot before locking the receiver so opposite
        // imports cannot deadlock on a cache miss.
        let pending: Vec<(SmolStr, Weak<Entry>)> = if std::ptr::eq(self, source) {
            Vec::new()
        } else {
            let inner = source.inner.read();
            inner
                .services
                .iter()
                .map(|(name, weak)| (name.clone(), weak.clone()))
                .collect()
        };

        let mut retained = Vec::new();
        // Keep upgrades past both guards. Dropping the last entry reference
        // can run a service destructor that reenters the context.
        let _active = lifetime.active()?;
        if pending.is_empty() {
            return Ok(());
        }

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
        if !pending.is_empty() {
            inner.services.extend(pending);
        }
        Ok(())
    }

    pub(crate) fn provide<S: Service + ?Sized>(
        self: &Arc<Self>,
        lifetime: &Arc<Lifetime>,
        service: Arc<S>,
    ) -> Result<Disposable> {
        let name = S::name();
        let entry = Arc::new(Entry {
            active: AtomicBool::new(true),
            value: Box::new(service),
        });
        let weak = Arc::downgrade(&entry);

        let previous;

        // Drop the previous entry outside both locks in case its service
        // destructor calls back into the context.
        let mut active = lifetime.prepare()?;
        let mut inner = self.inner.write();
        previous = inner.services.get(&name).and_then(Weak::upgrade);
        if previous.as_ref().is_some_and(|entry| entry.is_active()) {
            return Err(Error::DuplicateService(name));
        }

        let cleanup_name = name.clone();
        let scope = Arc::downgrade(self);
        inner.services.insert(name, weak);
        drop(inner);
        Ok(active.effect(move || {
            let scope = scope.upgrade();
            let mut inner = scope.as_ref().map(|scope| scope.inner.write());

            entry.active.store(false, Ordering::Release);

            if let Some(inner) = inner.as_mut()
                && inner
                    .services
                    .get(&cleanup_name)
                    .is_some_and(|current| current.as_ptr() == Arc::as_ptr(&entry))
            {
                inner.services.remove(&cleanup_name);
            }
        }))
    }
}
