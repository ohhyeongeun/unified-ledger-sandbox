"""Programmable payments: small "smart contracts" written in plain Python.

A conditional payment locks the payer's funds now and settles later, only
when a named event is confirmed by an agreed confirmer (an "oracle"), such
as a shipping firm saying goods arrived. If the deadline passes first, the
lock is released and the payer keeps the money.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime
from enum import Enum

from .crossborder import QuoteBook, plan_cross_border_payment
from .errors import ContractError
from .ledger import UnifiedLedger


class EventBoard:
    """Where confirmers record that something happened."""

    def __init__(self):
        self.events: dict[str, dict] = {}

    def confirm(self, event: str, by: str, at: datetime) -> None:
        self.events[event] = {"by": by, "at": at}

    def confirmed_by(self, event: str) -> str | None:
        record = self.events.get(event)
        return record["by"] if record else None


class State(str, Enum):
    LOCKED = "locked"
    SETTLED = "settled"
    REFUNDED = "refunded"


@dataclass
class ConditionalPayment:
    ledger: UnifiedLedger
    quotes: QuoteBook
    events: EventBoard
    payer: str
    payer_bank: str
    payee: str
    payee_bank: str
    amount: int
    send_currency: str
    receive_currency: str
    event: str
    confirmer: str
    deadline: datetime
    memo: str = ""
    metadata: dict = field(default_factory=dict)
    state: State = State.LOCKED
    hold_id: str = ""
    settled_tx: str = ""

    @classmethod
    def open(cls, ledger, quotes, events, **terms) -> "ConditionalPayment":
        contract = cls(ledger=ledger, quotes=quotes, events=events, **terms)
        # Check the whole payment now, so the payer knows it would settle.
        plan = contract._plan(consume=[])
        ledger.validate(plan.transaction)
        hold = ledger.place_hold(
            ledger.deposit_asset(contract.payer_bank, contract.send_currency),
            contract.payer,
            contract.amount,
            purpose=f"conditional payment on '{contract.event}'",
        )
        contract.hold_id = hold.id
        return contract

    def _plan(self, consume):
        return plan_cross_border_payment(
            self.ledger,
            self.quotes,
            payer=self.payer,
            payer_bank=self.payer_bank,
            payee=self.payee,
            payee_bank=self.payee_bank,
            amount=self.amount,
            send_currency=self.send_currency,
            receive_currency=self.receive_currency,
            memo=self.memo,
            metadata={**self.metadata, "condition": self.event},
            consume_holds=consume,
        )

    def poke(self):
        """Run the contract's rules once. Anyone may call this; the rules
        decide what happens, not the caller."""
        if self.state is not State.LOCKED:
            return self.state
        now = self.ledger.clock.now()
        if self.events.confirmed_by(self.event) == self.confirmer:
            plan = self._plan(consume=[self.hold_id])
            entry = self.ledger.execute(plan.transaction)
            self.settled_tx = entry.tx_id
            self.state = State.SETTLED
        elif now >= self.deadline:
            self.ledger.release_hold(self.hold_id)
            self.state = State.REFUNDED
        return self.state

    def cancel(self, by: str):
        if self.state is not State.LOCKED:
            raise ContractError("only a locked payment can be cancelled")
        if by != self.payee:
            raise ContractError("only the payee may let the payer off early")
        self.ledger.release_hold(self.hold_id)
        self.state = State.REFUNDED
        return self.state
