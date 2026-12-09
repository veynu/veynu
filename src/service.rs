use std::{any::Any, sync::Arc};

pub trait Service: Any + 'static {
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
