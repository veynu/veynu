use std::{error::Error, sync::Arc};

use smol_str::SmolStr;
use veynu::{Context, Service};

struct Config {
    name: &'static str,
}

impl Service for Config {
    fn name() -> SmolStr {
        "config".into()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let app = Context::new();
    app.provide(Arc::new(Config { name: "demo" }))?;

    let config = app.get::<Config>().expect("config was just registered");
    println!("Starting {}", config.name);

    app.effect(move || println!("Stopping {}", config.name))?;

    app.dispose()?;
    Ok(())
}
