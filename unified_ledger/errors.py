"""Errors raised by the sandbox ledger.

Every error that stops a transaction is raised *before* any balance changes,
so a failed transaction leaves the ledger exactly as it was.
"""


class LedgerError(Exception):
    """Base class for all sandbox errors."""


class UnknownEntity(LedgerError):
    """A currency, asset, participant or hold id was not registered."""


class InsufficientFunds(LedgerError):
    """A debit would take an available balance below zero."""


class NotEligible(LedgerError):
    """A participant may not hold, issue or redeem this asset."""


class ComplianceViolation(LedgerError):
    """A compliance rule (KYC, sanctions, limits) rejected the transaction."""

    def __init__(self, reasons):
        self.reasons = list(reasons)
        super().__init__("; ".join(self.reasons))


class RouteNotFound(LedgerError):
    """No chain of correspondent quotes connects two currencies."""


class ContractError(LedgerError):
    """A programmable contract was used in a way its rules do not allow."""
