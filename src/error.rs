use miette::Diagnostic;
use smol_str::SmolStr;
use thiserror::Error;

#[derive(Debug, Error, Diagnostic)]
#[non_exhaustive]
pub enum Error {
    #[error("context is closed")]
    #[diagnostic(
        code(veynu::closed),
        help("the context or one of its parents has been disposed")
    )]
    Closed,

    #[error("service `{0}` is already provided")]
    #[diagnostic(
        code(veynu::duplicate),
        help("each service name can only be provided once per scope; use isolate() to shadow it")
    )]
    Duplicate(SmolStr),

    #[error("plugin `{plugin}` requires missing service `{service}`")]
    #[diagnostic(
        code(veynu::missing),
        help("provide `{service}` before mounting `{plugin}`")
    )]
    Missing { plugin: SmolStr, service: SmolStr },

    #[error("plugin `{plugin}` setup failed")]
    #[diagnostic(code(veynu::setup))]
    Setup {
        plugin: SmolStr,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}
