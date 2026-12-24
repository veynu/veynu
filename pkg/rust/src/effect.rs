use std::fmt;
use std::sync::Weak;

use trexa::Key;

use crate::Result;
use crate::lifetime::Lifetime;

/// A user cleanup registered with a context.
///
/// Effects are boxed closures so that [`crate::Context::effect`] accepts a
/// closure directly. They are invoked at most once.
pub type Effect = Box<dyn FnOnce() + Send + 'static>;

/// A handle to one registration inside a context.
///
/// Clones share a weak reference to the registration. Dropping the handle
/// leaves the registration in place.
#[derive(Clone)]
pub struct Disposable {
    lifetime: Weak<Lifetime>,
    key: Key,
}

impl fmt::Debug for Disposable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let disposed = self.is_disposed();
        f.debug_struct("Disposable")
            .field("disposed", &disposed)
            .finish()
    }
}

impl Disposable {
    #[inline]
    pub(crate) const fn new(lifetime: Weak<Lifetime>, key: Key) -> Self {
        Self { lifetime, key }
    }

    /// Returns whether the registration was cancelled, removed, or lost its owner.
    /// Cancellation counts immediately, even during setup or its immediate
    /// cleanup. A committed effect counts only once its cleanup ends.
    pub fn is_disposed(&self) -> bool {
        self.lifetime
            .upgrade()
            .is_none_or(|lifetime| lifetime.slot_disposed(self.key))
    }

    /// Cancels a pending registration without interrupting setup, or runs a
    /// committed cleanup once.
    /// Repeated cancellation and disposal of a removed registration are no-ops.
    ///
    /// Returns [`Error::ContextBusy`][crate::Error::ContextBusy] if committed
    /// cleanup is running or context disposal has claimed the remaining
    /// effects. In the latter case, retry [`crate::Context::dispose`]. A cleanup
    /// panic propagates after removal.
    pub fn dispose(&self) -> Result<()> {
        let Some(lifetime) = self.lifetime.upgrade() else {
            return Ok(());
        };
        lifetime.dispose_slot(self.key)
    }
}
