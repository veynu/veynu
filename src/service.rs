use std::any::Any;

use std::sync::Arc;

pub trait Service: Any + Send + Sync + 'static {
    fn name(&self) -> &str;
}

impl<S: Service> Service for Box<S> {
    fn name(&self) -> &str {
        (**self).name()
    }
}

impl<S: Service> Service for Arc<S> {
    fn name(&self) -> &str {
        (**self).name()
    }
}
