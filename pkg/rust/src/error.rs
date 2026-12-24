use smol_str::SmolStr;

/// Errors from service lookup, registration, and context disposal.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[cfg_attr(feature = "miette", derive(miette::Diagnostic))]
pub enum Error {
    /// A different live registration already uses this service name, whether
    /// registered locally or exposed by a directly linked scope.
    #[error("service `{0}` is already provided in this scope or a directly linked scope")]
    #[cfg_attr(
        feature = "miette",
        diagnostic(
            code(veynu::duplicate_service),
            help(
                "reuse the live service, unregister the conflicting registration, or dispose the conflicting link"
            )
        )
    )]
    DuplicateService(
        /// The conflicting service name.
        SmolStr,
    ),

    /// No live service matches the requested name and type.
    #[error("service `{name}` is missing from this scope")]
    #[cfg_attr(
        feature = "miette",
        diagnostic(
            code(veynu::missing_service),
            help("provide the requested service or join a scope that provides it")
        )
    )]
    MissingService {
        /// The requested service name.
        name: SmolStr,
    },

    /// The operation requires an active context and disposal has started.
    #[error("context disposal has started or completed")]
    #[cfg_attr(
        feature = "miette",
        diagnostic(
            code(veynu::context_inactive),
            help("retry the operation with an active context")
        )
    )]
    ContextInactive,

    /// Disposal encountered unfinished setup or cleanup, or the context
    /// is already responsible for disposing the requested effect.
    #[error("setup, cleanup, or disposal is still in progress")]
    #[cfg_attr(
        feature = "miette",
        diagnostic(
            code(veynu::context_busy),
            help(
                "Retry after setup or cleanup finishes. If context disposal has started, retry Context::dispose"
            )
        )
    )]
    ContextBusy,
}
