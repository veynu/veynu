use std::{error::Error as StdError, sync::Arc};

use async_trait::async_trait;
use futures::executor::block_on;
use veynu::{Context, Dependency, Effect, Plugin, Service};

struct Config;
impl Service for Config {
    fn name(&self) -> &str {
        "config"
    }
}

#[async_trait]
impl Plugin for Config {
    fn name(&self) -> &str {
        "config"
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn StdError + Send + Sync>> {
        ctx.provide(Arc::new(Config))?;
        Ok(())
    }
}

struct DbPlugin;
#[async_trait]
impl Plugin for DbPlugin {
    fn name(&self) -> &str {
        "db"
    }

    fn inject(&self) -> Vec<Dependency> {
        vec![Dependency::required("config")]
    }

    async fn setup(&self, ctx: &Context) -> Result<(), Box<dyn StdError + Send + Sync>> {
        ctx.get::<Config>("config").ok_or("no config")?;
        ctx.effect(Effect::from_sync(|| println!("db closed")))
            .await?;
        Ok(())
    }
}

struct MailPlugin;
#[async_trait]
impl Plugin for MailPlugin {
    fn name(&self) -> &str {
        "mail"
    }

    fn inject(&self) -> Vec<Dependency> {
        vec![Dependency::required("smtp")]
    }

    async fn setup(&self, _ctx: &Context) -> Result<(), Box<dyn StdError + Send + Sync>> {
        Ok(())
    }
}
struct App {
    root: Context,
    plugins: Vec<(Arc<dyn Plugin>, Option<Context>)>,
}

impl App {
    fn new() -> Self {
        Self {
            root: Context::new(),
            plugins: Vec::new(),
        }
    }
    fn add(&mut self, plugin: Arc<dyn Plugin>) {
        self.plugins.push((plugin, None));
    }
    fn start(&mut self) {
        for (plugin, slot) in &mut self.plugins {
            if slot.is_some() {
                continue;
            }
            match block_on(self.root.plugin(plugin.clone())) {
                Ok(child) => {
                    println!("{} started", plugin.name());
                    *slot = Some(child);
                }
                Err(err) => println!("{} failed: {err}", plugin.name()),
            }
        }
    }
    fn stop(&mut self, name: &str) {
        if let Some((_, slot)) = self.plugins.iter_mut().find(|(p, _)| p.name() == name)
            && let Some(ctx) = slot.take()
        {
            block_on(ctx.dispose());
            println!("{name} stopped");
        }
    }
    fn shutdown(&mut self) {
        for (_, slot) in self.plugins.iter_mut().rev() {
            if let Some(ctx) = slot.take() {
                block_on(ctx.dispose());
            }
        }
        block_on(self.root.dispose());
    }
}

fn main() {
    let mut app = App::new();
    app.add(Arc::new(Config));
    app.add(Arc::new(DbPlugin));
    app.start();
    app.stop("db");
    app.start();
    app.add(Arc::new(MailPlugin));
    app.start();
    app.shutdown();
}
