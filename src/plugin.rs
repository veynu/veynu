use std::{error::Error, sync::Arc};

use async_trait::async_trait;

use crate::{Context, Dependency};

#[async_trait(?Send)]
pub trait Plugin: 'static {
    fn name(&self) -> &str;

    fn inject(&self) -> Vec<Dependency> {
        Vec::new()
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn Error>>;
}

#[async_trait(?Send)]
impl<P: ?Sized + Plugin> Plugin for Arc<P> {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn inject(&self) -> Vec<Dependency> {
        (**self).inject()
    }
    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn Error>> {
        (**self).setup(ctx).await
    }
}

#[async_trait(?Send)]
impl<P: ?Sized + Plugin> Plugin for Box<P> {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn inject(&self) -> Vec<Dependency> {
        (**self).inject()
    }
    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn Error>> {
        (**self).setup(ctx).await
    }
}
