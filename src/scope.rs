use std::any::Any;
use std::collections::HashMap;
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::RwLock;
use smol_str::SmolStr;

#[derive(Default)]
pub(crate) struct Scope {
    pub(crate) services: RwLock<HashMap<SmolStr, Weak<Entry>>>,
}

pub(crate) struct Entry {
    pub(crate) state: EntryState,
    pub(crate) value: Box<dyn Any + Send + Sync>,
}

// Joined scopes share this one-way transition. An Arc can keep an entry
// alive after deactivation has ended its visibility.
pub(crate) struct EntryState(AtomicBool);

impl EntryState {
    #[inline]
    pub(crate) const fn active() -> Self {
        Self(AtomicBool::new(true))
    }

    #[inline]
    pub(crate) fn is_active(&self) -> bool {
        // An acquire that observes false synchronizes with the release below
        // and sees preceding writes. A racing load may still read true.
        self.0.load(Ordering::Acquire)
    }

    #[inline]
    pub(crate) fn deactivate(&self) {
        self.0.store(false, Ordering::Release);
    }
}
