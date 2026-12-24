"""The unified ledger: one shared record for every token in every currency.

A transaction is a list of *legs* (mint, burn, transfer). The ledger checks
all legs first, and only if every check passes does it apply them, together,
in one step. If anything fails, nothing moves. That all-or-nothing rule is
what "atomic settlement" means in this sandbox.
"""

from __future__ import annotations

import hashlib
import itertools
import json
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from typing import Iterable

from .errors import InsufficientFunds, LedgerError, NotEligible, UnknownEntity
from .model import Asset, AssetKind, Currency, Participant, Role


# --------------------------------------------------------------------------- legs


@dataclass(frozen=True)
class Mint:
    """The issuer creates new tokens and credits them to ``to``."""

    asset: str
    to: str
    amount: int


@dataclass(frozen=True)
class Burn:
    """Tokens held by ``holder`` are redeemed and removed from supply."""

    asset: str
    holder: str
    amount: int


@dataclass(frozen=True)
class Transfer:
    """Tokens move from ``frm`` to ``to``."""

    asset: str
    frm: str
    to: str
    amount: int


Leg = Mint | Burn | Transfer


def leg_parties(leg: Leg) -> set:
    if isinstance(leg, Transfer):
        return {leg.frm, leg.to}
    if isinstance(leg, Mint):
        return {leg.to}
    return {leg.holder}


def leg_to_dict(leg: Leg) -> dict:
    data = {"type": type(leg).__name__.lower(), **leg.__dict__}
    return data


@dataclass
class Transaction:
    """A bundle of legs that settles as one unit.

    ``authorized_by`` lists the participants that approved it. Every party
    whose balance goes down (and every issuer that mints) must be in it.
    """

    legs: list
    authorized_by: set
    kind: str = "custom"
    memo: str = ""
    metadata: dict = field(default_factory=dict)
    consume_holds: list = field(default_factory=list)
    id: str = ""


@dataclass
class Hold:
    """An amount set aside (locked) for a later step, such as a payment that
    waits for a condition. A held amount cannot be spent elsewhere."""

    id: str
    asset: str
    holder: str
    amount: int
    purpose: str


@dataclass(frozen=True)
class LogEntry:
    seq: int
    timestamp: str
    tx_id: str
    kind: str
    memo: str
    legs: tuple
    parties: tuple
    prev_hash: str
    hash: str


# ------------------------------------------------------------------------- clock


class SimClock:
    """A fake clock. The ledger never closes, so any time is a settlement time."""

    def __init__(self, start: datetime | None = None):
        self._now = start or datetime(2030, 1, 6, 23, 30, tzinfo=timezone.utc)  # a Sunday night

    def now(self) -> datetime:
        return self._now

    def advance(self, **kwargs) -> datetime:
        self._now += timedelta(**kwargs)
        return self._now


# ------------------------------------------------------------------------ ledger


GENESIS_HASH = "0" * 64


class UnifiedLedger:
    def __init__(self, clock: SimClock | None = None, compliance=None):
        self.clock = clock or SimClock()
        self.compliance = compliance
        self.currencies: dict[str, Currency] = {}
        self.central_banks: dict[str, str] = {}  # currency code -> participant id
        self.participants: dict[str, Participant] = {}
        self.assets: dict[str, Asset] = {}
        self.balances: dict[tuple, int] = {}  # (asset id, holder) -> minor units
        self.supply: dict[str, int] = {}
        self.holds: dict[str, Hold] = {}
        self.log: list[LogEntry] = []
        self._tx_counter = itertools.count(1)
        self._hold_counter = itertools.count(1)

    # ------------------------------------------------------------ registration

    def add_currency(self, currency: Currency, central_bank: Participant) -> Asset:
        if central_bank.role is not Role.CENTRAL_BANK:
            raise NotEligible(f"{central_bank.id} is not a central bank")
        if currency.code in self.currencies:
            raise LedgerError(f"currency {currency.code} already exists")
        self.currencies[currency.code] = currency
        self.add_participant(central_bank)
        self.central_banks[currency.code] = central_bank.id
        asset = Asset(AssetKind.RESERVE, currency.code, central_bank.id)
        self.assets[asset.id] = asset
        self.supply[asset.id] = 0
        return asset

    def add_participant(self, participant: Participant) -> Participant:
        if participant.id in self.participants:
            if self.participants[participant.id] is participant:
                return participant
            raise LedgerError(f"participant {participant.id} already exists")
        for code in participant.reserve_access:
            if code not in self.currencies:
                raise UnknownEntity(f"unknown currency {code}")
        for bank in participant.banks:
            self.participant(bank)
        self.participants[participant.id] = participant
        return participant

    def open_deposit_token(self, bank_id: str, code: str) -> Asset:
        """Let a commercial bank issue tokenised deposits in ``code``. The bank
        needs a reserve account in that currency, so its deposits can always
        be settled in central bank money."""
        bank = self.participant(bank_id)
        if bank.role is not Role.COMMERCIAL_BANK:
            raise NotEligible(f"{bank_id} is not a commercial bank")
        if code not in bank.reserve_access:
            raise NotEligible(f"{bank_id} has no {code} reserve account")
        asset = Asset(AssetKind.DEPOSIT, code, bank_id)
        if asset.id not in self.assets:
            self.assets[asset.id] = asset
            self.supply[asset.id] = 0
        return asset

    # ---------------------------------------------------------------- lookups

    def participant(self, pid: str) -> Participant:
        try:
            return self.participants[pid]
        except KeyError:
            raise UnknownEntity(f"unknown participant {pid}") from None

    def asset(self, asset_id: str) -> Asset:
        try:
            return self.assets[asset_id]
        except KeyError:
            raise UnknownEntity(f"unknown asset {asset_id}") from None

    def reserve_asset(self, code: str) -> str:
        if code not in self.central_banks:
            raise UnknownEntity(f"unknown currency {code}")
        return Asset(AssetKind.RESERVE, code, self.central_banks[code]).id

    def deposit_asset(self, bank_id: str, code: str) -> str:
        asset_id = Asset(AssetKind.DEPOSIT, code, bank_id).id
        self.asset(asset_id)
        return asset_id

    def balance(self, asset_id: str, holder: str) -> int:
        return self.balances.get((asset_id, holder), 0)

    def held(self, asset_id: str, holder: str, skip: Iterable[str] = ()) -> int:
        skip = set(skip)
        return sum(
            h.amount
            for h in self.holds.values()
            if h.asset == asset_id and h.holder == holder and h.id not in skip
        )

    def available(self, asset_id: str, holder: str) -> int:
        return self.balance(asset_id, holder) - self.held(asset_id, holder)

    def fmt(self, asset_id: str, amount: int) -> str:
        return self.currencies[self.asset(asset_id).currency].format(amount)

    # ------------------------------------------------------------ eligibility

    def can_hold(self, asset_id: str, holder_id: str) -> bool:
        asset = self.asset(asset_id)
        holder = self.participant(holder_id)
        if asset.kind is AssetKind.RESERVE:
            # Only banks with an account at this central bank hold its money.
            return (
                holder.role is Role.COMMERCIAL_BANK
                and asset.currency in holder.reserve_access
            )
        # A deposit token is a claim on one bank: only its customers hold it.
        return holder.role is Role.CUSTOMER and asset.issuer in holder.banks

    # ------------------------------------------------------------------ holds

    def place_hold(self, asset_id: str, holder: str, amount: int, purpose: str) -> Hold:
        self._check_amount(amount)
        if self.available(asset_id, holder) < amount:
            raise InsufficientFunds(
                f"{holder} has {self.fmt(asset_id, self.available(asset_id, holder))}"
                f" available, needs {self.fmt(asset_id, amount)}"
            )
        hold = Hold(f"H{next(self._hold_counter):05d}", asset_id, holder, amount, purpose)
        self.holds[hold.id] = hold
        return hold

    def release_hold(self, hold_id: str) -> Hold:
        try:
            return self.holds.pop(hold_id)
        except KeyError:
            raise UnknownEntity(f"unknown hold {hold_id}") from None

    # -------------------------------------------------------------- execution

    def validate(self, tx: Transaction) -> None:
        """Run every check without changing anything. Raises on failure."""
        if not tx.legs:
            raise LedgerError("a transaction needs at least one leg")
        for hid in tx.consume_holds:
            if hid not in self.holds:
                raise UnknownEntity(f"unknown hold {hid}")

        for leg in tx.legs:
            asset = self.asset(leg.asset)
            self._check_amount(leg.amount)
            for pid in leg_parties(leg):
                self.participant(pid)
            if isinstance(leg, Mint):
                if asset.issuer not in tx.authorized_by:
                    raise NotEligible(f"only {asset.issuer} may mint {asset.id}")
            elif isinstance(leg, Burn):
                if leg.holder not in tx.authorized_by:
                    raise NotEligible(f"{leg.holder} did not authorise burning {asset.id}")
            else:
                if leg.frm not in tx.authorized_by:
                    raise NotEligible(f"{leg.frm} did not authorise sending {asset.id}")
                if leg.frm == leg.to:
                    raise LedgerError("a transfer needs two different parties")
            receiver = leg.to if isinstance(leg, (Mint, Transfer)) else None
            if receiver is not None and not self.can_hold(asset.id, receiver):
                raise NotEligible(f"{receiver} may not hold {asset.id}")

        if self.compliance is not None:
            self.compliance.check(tx, self)

        # Dry run on a scratch copy so that the order of legs inside the
        # bundle does not matter, but the end state must never be negative.
        self._apply(tx, dry_run=True)

    def execute(self, tx: Transaction) -> LogEntry:
        if not tx.id:
            tx.id = f"TX{next(self._tx_counter):05d}"
        self.validate(tx)
        self._apply(tx, dry_run=False)
        return self._append_log(tx)

    def _apply(self, tx: Transaction, dry_run: bool) -> None:
        delta: dict[tuple, int] = {}
        supply_delta: dict[str, int] = {}
        for leg in tx.legs:
            if isinstance(leg, Mint):
                delta[(leg.asset, leg.to)] = delta.get((leg.asset, leg.to), 0) + leg.amount
                supply_delta[leg.asset] = supply_delta.get(leg.asset, 0) + leg.amount
            elif isinstance(leg, Burn):
                key = (leg.asset, leg.holder)
                delta[key] = delta.get(key, 0) - leg.amount
                supply_delta[leg.asset] = supply_delta.get(leg.asset, 0) - leg.amount
            else:
                delta[(leg.asset, leg.frm)] = delta.get((leg.asset, leg.frm), 0) - leg.amount
                delta[(leg.asset, leg.to)] = delta.get((leg.asset, leg.to), 0) + leg.amount

        for (asset_id, holder), change in delta.items():
            if change >= 0:
                continue
            after = self.balance(asset_id, holder) + change
            locked = self.held(asset_id, holder, skip=tx.consume_holds)
            if after < locked:
                raise InsufficientFunds(
                    f"{holder} would need {self.fmt(asset_id, -change)} of {asset_id} "
                    f"but has {self.fmt(asset_id, self.balance(asset_id, holder) - locked)} available"
                )
        if dry_run:
            return
        for key, change in delta.items():
            new = self.balances.get(key, 0) + change
            if new:
                self.balances[key] = new
            else:
                self.balances.pop(key, None)
        for asset_id, change in supply_delta.items():
            self.supply[asset_id] += change
        for hid in tx.consume_holds:
            self.holds.pop(hid, None)

    @staticmethod
    def _check_amount(amount) -> None:
        if not isinstance(amount, int) or isinstance(amount, bool) or amount <= 0:
            raise LedgerError(f"amounts are positive integers in minor units, got {amount!r}")

    # -------------------------------------------------------------------- log

    def _append_log(self, tx: Transaction) -> LogEntry:
        prev = self.log[-1].hash if self.log else GENESIS_HASH
        legs = tuple(leg_to_dict(leg) for leg in tx.legs)
        parties = tuple(sorted(set().union(*(leg_parties(leg) for leg in tx.legs))))
        body = {
            "seq": len(self.log),
            "timestamp": self.clock.now().isoformat(),
            "tx_id": tx.id,
            "kind": tx.kind,
            "memo": tx.memo,
            "legs": legs,
            "parties": parties,
            "prev_hash": prev,
        }
        digest = hashlib.sha256(json.dumps(body, sort_keys=True).encode()).hexdigest()
        entry = LogEntry(hash=digest, **body)
        self.log.append(entry)
        return entry

    def verify_log(self) -> bool:
        """Recompute the hash chain. Any edit to a past entry breaks it."""
        prev = GENESIS_HASH
        for entry in self.log:
            body = {k: v for k, v in entry.__dict__.items() if k != "hash"}
            if body["prev_hash"] != prev:
                return False
            digest = hashlib.sha256(json.dumps(body, sort_keys=True).encode()).hexdigest()
            if digest != entry.hash:
                return False
            prev = entry.hash
        return True

    # ------------------------------------------------------------------ views

    def view_for(self, pid: str) -> list[dict]:
        """What one participant may see of the shared ledger.

        Parties see the legs they are in, an issuer sees every leg in its own
        token, and a central bank also sees every leg in its own currency (a
        supervisory view). Everything else is redacted, so
        sharing one ledger does not mean sharing everyone's data.
        """
        me = self.participant(pid)
        own_currency = next(
            (c for c, cb in self.central_banks.items() if cb == pid), None
        )
        visible = []
        for entry in self.log:
            legs = []
            for leg in entry.legs:
                parties = {leg.get("frm"), leg.get("to"), leg.get("holder")} - {None}
                asset = self.asset(leg["asset"])
                if (
                    pid in parties
                    or asset.issuer == pid
                    or (me.role is Role.CENTRAL_BANK and asset.currency == own_currency)
                ):
                    legs.append(leg)
                else:
                    legs.append({"type": "redacted"})
            if any(leg["type"] != "redacted" for leg in legs):
                visible.append({"seq": entry.seq, "tx_id": entry.tx_id, "kind": entry.kind, "legs": legs})
        return visible

    # ------------------------------------------------------------- reporting

    def holdings(self, pid: str) -> dict[str, int]:
        return {a: v for (a, h), v in sorted(self.balances.items()) if h == pid}

    def balance_sheet(self, bank_id: str) -> dict:
        """Reserves a bank holds (assets) against deposits it owes (liabilities)."""
        assets = {
            self.asset(a).currency: v
            for (a, h), v in self.balances.items()
            if h == bank_id and self.asset(a).kind is AssetKind.RESERVE
        }
        liabilities = {
            asset.currency: self.supply[asset.id]
            for asset in self.assets.values()
            if asset.kind is AssetKind.DEPOSIT and asset.issuer == bank_id
        }
        return {"reserves": assets, "deposits_owed": liabilities}

    def check_invariants(self) -> None:
        """Money is conserved: each token's supply equals the sum of its
        balances, and nobody's balance is negative."""
        totals: dict[str, int] = {a: 0 for a in self.assets}
        for (asset_id, holder), value in self.balances.items():
            if value < 0:
                raise AssertionError(f"negative balance {holder} {asset_id}")
            totals[asset_id] += value
        for asset_id, total in totals.items():
            if total != self.supply[asset_id]:
                raise AssertionError(f"{asset_id}: supply {self.supply[asset_id]} != balances {total}")
        for hold in self.holds.values():
            if self.balance(hold.asset, hold.holder) < self.held(hold.asset, hold.holder):
                raise AssertionError(f"holds exceed balance for {hold.holder}")
