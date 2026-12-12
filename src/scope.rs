use std::any::Any;
use std::collections::HashMap;
use std::sync::Weak;

use parking_lot::RwLock;
use smol_str::SmolStr;

#[derive(Default)]
pub(crate) struct Scope {
    pub(crate) services: RwLock<HashMap<SmolStr, Weak<Entry>>>,
}

pub(crate) struct Entry {
    pub(crate) state: RwLock<State>,
    pub(crate) value: Box<dyn Any + Send + Sync>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Active,
    Inactive,
}

impl State {
    #[inline]
    pub const fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }
    #[inline]
    pub const fn is_inactive(&self) -> bool {
        matches!(self, Self::Inactive)
    }
}
