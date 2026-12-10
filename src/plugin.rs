use std::{error::Error, sync::Arc};

use async_trait::async_trait;

use crate::{Context, Dependency};

#[async_trait]
pub trait Plugin: Send + Sync + 'static {
    fn name(&self) -> &str;

    fn inject(&self) -> Vec<Dependency> {
        Vec::new()
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn Error + Send + Sync>>;
}

#[async_trait]
impl<P: ?Sized + Plugin> Plugin for Arc<P> {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn inject(&self) -> Vec<Dependency> {
        (**self).inject()
    }
    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn Error + Send + Sync>> {
        (**self).setup(ctx).await
    }
}

#[async_trait]
impl<P: ?Sized + Plugin> Plugin for Box<P> {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn inject(&self) -> Vec<Dependency> {
        (**self).inject()
    }
    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn Error + Send + Sync>> {
        (**self).setup(ctx).await
    }
}
