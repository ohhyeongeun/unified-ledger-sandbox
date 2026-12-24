"""A simplified model of today's correspondent banking, for comparison.

The same legs as an atomic payment are settled one by one, each as its own
step, each screened again by the bank that runs it, with time passing in
between (messages, cut-off times, time zones). If a later step fails, the
earlier steps have already happened, and the money is stuck part-way until
someone sends it back by hand.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from .errors import LedgerError
from .ledger import Burn, Mint, Transaction, UnifiedLedger


@dataclass
class LegacyResult:
    completed_steps: int
    total_steps: int
    failed_reason: str = ""
    elapsed_hours: float = 0.0
    stuck: list = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return not self.failed_reason


def run_sequentially(
    ledger: UnifiedLedger, tx: Transaction, hours_per_step: float = 6.0
) -> LegacyResult:
    result = LegacyResult(0, len(tx.legs))
    for i, leg in enumerate(tx.legs):
        if isinstance(leg, Mint):
            signer = ledger.asset(leg.asset).issuer
        elif isinstance(leg, Burn):
            signer = leg.holder
        else:
            signer = leg.frm
        step = Transaction(
            legs=[leg],
            authorized_by={signer},
            kind=f"legacy_step_{i + 1}",
            memo=tx.memo,
            metadata=tx.metadata,
        )
        ledger.clock.advance(hours=hours_per_step)
        result.elapsed_hours += hours_per_step
        try:
            ledger.execute(step)
        except LedgerError as exc:
            result.failed_reason = f"step {i + 1} failed: {exc}"
            result.stuck = [leg for leg in tx.legs[:i]]
            return result
        result.completed_steps += 1
    return result
