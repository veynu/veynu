use smol_str::SmolStr;

#[non_exhaustive]
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum Error {
    #[error("service `{0}` is already provided in this scope")]
    #[diagnostic(
        code(veynu::duplicate_service),
        help("reuse the registered service or unregister it before providing it again")
    )]
    DuplicateService(SmolStr),

    #[error("context is disposed")]
    #[diagnostic(
        code(veynu::fiber_disposed),
        help("use an active context to provide, fork, or register effects")
    )]
    FiberDisposed,

    #[error("context is busy disposing")]
    #[diagnostic(
        code(veynu::fiber_busy),
        help(
            "Retry after the running cleanup finishes. If context disposal has started, retry Context::dispose"
        )
    )]
    FiberBusy,
}
