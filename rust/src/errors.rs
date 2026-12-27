use thiserror::Error;

/// Errors raised by the sandbox ledger.
///
/// Every error that stops a transaction is raised *before* any balance changes,
/// so a failed transaction leaves the ledger exactly as it was.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LedgerError {
    #[error("{0}")]
    General(String),

    #[error("{0}")]
    UnknownEntity(String),

    #[error("{0}")]
    InsufficientFunds(String),

    #[error("{0}")]
    NotEligible(String),

    #[error("{}", .0.join("; "))]
    ComplianceViolation(Vec<String>),

    #[error("{0}")]
    RouteNotFound(String),

    #[error("{0}")]
    ContractError(String),

    #[error("{0}")]
    InvalidValue(String),
}
