"""Compliance rules that run *before* settlement.

In today's correspondent banking each bank in a chain screens a payment on
its own, one after another. On a shared ledger the checks can run once, on
the whole bundle, before any money moves. These rules are deliberately
simple stand-ins for real KYC and sanctions screening.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from .errors import ComplianceViolation
from .ledger import Burn, Transfer, leg_parties
from .model import Role


class Rule:
    name = "rule"

    def check(self, tx, ledger) -> list[str]:  # pragma: no cover - interface
        raise NotImplementedError


@dataclass
class KycRule(Rule):
    """Every customer in a transaction must have been verified by its bank."""

    verified: set = field(default_factory=set)
    name: str = "kyc"

    def verify(self, customer_id: str) -> None:
        self.verified.add(customer_id)

    def check(self, tx, ledger):
        problems = []
        for leg in tx.legs:
            for pid in leg_parties(leg):
                p = ledger.participant(pid)
                if p.role is Role.CUSTOMER and pid not in self.verified:
                    problems.append(f"{pid} has not passed KYC")
        return sorted(set(problems))


@dataclass
class SanctionsRule(Rule):
    """No party may be on the (fictional) sanctions list."""

    listed: set = field(default_factory=set)
    name: str = "sanctions"

    def check(self, tx, ledger):
        parties = set().union(*(leg_parties(leg) for leg in tx.legs))
        return [f"{pid} is on the sanctions list" for pid in sorted(parties & self.listed)]


@dataclass
class LargeValueRule(Rule):
    """Payments at or above a threshold must state their purpose.

    Only customer payments count: money leaving someone (transfers and
    burns) in a transaction that involves a customer. Issuance, lending and
    interbank liquidity moves are left alone."""

    thresholds: dict = field(default_factory=dict)  # currency code -> minor units
    name: str = "large_value"

    def check(self, tx, ledger):
        problems = []
        if tx.metadata.get("purpose"):
            return problems
        parties = set().union(*(leg_parties(leg) for leg in tx.legs))
        if not any(ledger.participant(p).role is Role.CUSTOMER for p in parties):
            return problems
        for leg in tx.legs:
            if not isinstance(leg, (Transfer, Burn)):
                continue
            code = ledger.asset(leg.asset).currency
            limit = self.thresholds.get(code)
            if limit is not None and leg.amount >= limit:
                problems.append(
                    f"{ledger.fmt(leg.asset, leg.amount)} needs a stated purpose "
                    f"(threshold {ledger.currencies[code].format(limit)})"
                )
        return problems


class Compliance:
    """Runs every rule and rejects the transaction if any rule objects."""

    def __init__(self, rules=None):
        self.rules = list(rules or [])
        self.screened = 0

    def add(self, rule: Rule) -> Rule:
        self.rules.append(rule)
        return rule

    def find(self, name: str):
        return next(r for r in self.rules if r.name == name)

    def check(self, tx, ledger) -> None:
        self.screened += 1
        problems = []
        for rule in self.rules:
            problems.extend(f"[{rule.name}] {p}" for p in rule.check(tx, ledger))
        if problems:
            raise ComplianceViolation(problems)
