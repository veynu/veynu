use std::any::Any;

use smol_str::SmolStr;

/// A service that can be registered in a [`crate::Context`].
///
/// The name is static: the type itself identifies the registration, so
/// [`crate::Context::get`] takes no name argument. Implement it for concrete
/// types and, independently, for object-safe trait objects such as
/// `dyn Clock`.
pub trait Service: Any + Send + Sync + 'static {
    /// Returns the stable name used for registration and lookup in a scope.
    fn name() -> SmolStr;
}
