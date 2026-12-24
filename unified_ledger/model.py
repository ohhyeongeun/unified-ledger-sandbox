"""Core data types: currencies, participants and tokenised assets.

All amounts in this sandbox are integers in *minor units* (like cents), so no
floating-point rounding can create or destroy money.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum


@dataclass(frozen=True)
class Currency:
    """A fictional currency. Codes are four letters on purpose, so they can
    never be mistaken for a real three-letter ISO 4217 code."""

    code: str
    name: str
    jurisdiction: str
    minor_units: int = 2

    def __post_init__(self):
        if len(self.code) != 4 or not self.code.isalpha() or not self.code.isupper():
            raise ValueError("sandbox currency codes are four upper-case letters")

    def format(self, minor: int) -> str:
        sign = "-" if minor < 0 else ""
        minor = abs(minor)
        if self.minor_units == 0:
            return f"{sign}{minor:,} {self.code}"
        scale = 10 ** self.minor_units
        whole, frac = divmod(minor, scale)
        return f"{sign}{whole:,}.{frac:0{self.minor_units}d} {self.code}"

    def to_minor(self, major) -> int:
        """Convert a human amount such as 1250 or "1250.50" to minor units."""
        from decimal import Decimal

        value = Decimal(str(major)) * (10 ** self.minor_units)
        if value != value.to_integral_value():
            raise ValueError(f"{major} has more decimals than {self.code} allows")
        return int(value)


class Role(str, Enum):
    CENTRAL_BANK = "central_bank"
    COMMERCIAL_BANK = "commercial_bank"
    CUSTOMER = "customer"


@dataclass
class Participant:
    """Anyone with an address on the ledger.

    * a central bank issues reserve tokens for its own currency;
    * a commercial bank issues deposit tokens and may hold reserves where it
      has a reserve account;
    * a customer (a firm) holds deposit tokens at the banks it is a client of.
    """

    id: str
    name: str
    role: Role
    jurisdiction: str
    reserve_access: set = field(default_factory=set)  # currency codes
    banks: set = field(default_factory=set)  # bank ids a customer banks with


class AssetKind(str, Enum):
    RESERVE = "reserve"  # tokenised wholesale central bank money
    DEPOSIT = "deposit"  # tokenised commercial bank deposit


@dataclass(frozen=True)
class Asset:
    """A token type on the unified ledger: what it is and who owes it."""

    kind: AssetKind
    currency: str
    issuer: str

    @property
    def id(self) -> str:
        return f"{self.currency}.{self.kind.value}@{self.issuer}"

    def __str__(self) -> str:  # pragma: no cover - cosmetic
        return self.id
