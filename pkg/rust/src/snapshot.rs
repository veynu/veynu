use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use arc_swap::{ArcSwapOption, Guard};
use parking_lot::{Mutex, MutexGuard};

#[derive(Default)]
pub(crate) struct Snapshot<T> {
    data: Mutex<Arc<T>>,
    cache: ArcSwapOption<T>,
}

impl<T> Snapshot<T> {
    pub(crate) fn read(&self) -> impl Deref<Target = T> + '_ {
        let cached = self.cache.load();
        if cached.is_some() {
            return Read(cached);
        }
        drop(cached);

        let data = self.data.lock();
        if self.cache.load().is_none() {
            self.cache.store(Some(Arc::clone(&data)));
        }
        Read(self.cache.load())
    }

    pub(crate) fn write(&self) -> impl DerefMut<Target = T> + '_
    where
        T: Clone,
    {
        Write {
            data: self.data.lock(),
            cache: Some(&self.cache),
        }
    }
}

struct Read<T>(Guard<Option<Arc<T>>>);

impl<T> Deref for Read<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.0.as_deref().expect("snapshot must be published")
    }
}

struct Write<'a, T> {
    data: MutexGuard<'a, Arc<T>>,
    cache: Option<&'a ArcSwapOption<T>>,
}

impl<T> Deref for Write<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.data
    }
}

impl<T: Clone> DerefMut for Write<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        if let Some(cache) = self.cache.take()
            && cache.load().is_some()
        {
            cache.store(None);
        }
        Arc::make_mut(&mut self.data)
    }
}

#[cfg(test)]
mod tests {
    use super::Snapshot;

    #[test]
    fn published_read_survives_concurrent_write() {
        let snapshot = Snapshot::<(u32, u32)>::default();
        let old = snapshot.read();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut data = snapshot.write();
                assert_eq!(*data, (0, 0));
                assert!(snapshot.cache.load().is_some());
                data.0 = 1;
                assert!(snapshot.cache.load().is_none());
                data.1 = 2;
            });
        });
        assert_eq!(*old, (0, 0));
        assert_eq!(*snapshot.read(), (1, 2));
    }
}
