"""Cross-border payments, FX and payment-versus-payment on the unified ledger.

A cross-border payment keeps the two-tier system and the correspondent
banks of today, but puts every step into one transaction:

    payer's deposit at the payer's bank           (burned)
    -> reserves of currency A: payer's bank -> correspondent
    -> reserves of currency B: correspondent -> payee's bank   (FX happens here)
    -> payee's deposit at the payee's bank         (minted)

Either all of these settle together, or none does.
"""

from __future__ import annotations

from collections import deque
from dataclasses import dataclass, field
from decimal import ROUND_DOWN, Decimal

from .errors import LedgerError, RouteNotFound
from .ledger import Burn, Mint, Transaction, Transfer, UnifiedLedger


@dataclass(frozen=True)
class Quote:
    """A correspondent bank's offer: 1 unit of ``sell`` buys ``rate`` units
    of ``buy``. The bank's margin is already inside the rate."""

    correspondent: str
    sell: str
    buy: str
    rate: Decimal


@dataclass
class QuoteBook:
    quotes: list = field(default_factory=list)

    def add(self, correspondent: str, sell: str, buy: str, rate) -> Quote:
        quote = Quote(correspondent, sell, buy, Decimal(str(rate)))
        if quote.rate <= 0:
            raise ValueError("rates must be positive")
        self.quotes = [q for q in self.quotes if (q.correspondent, q.sell, q.buy) != (correspondent, sell, buy)]
        self.quotes.append(quote)
        return quote

    def best(self, sell: str, buy: str) -> Quote | None:
        offers = [q for q in self.quotes if q.sell == sell and q.buy == buy]
        return max(offers, key=lambda q: q.rate, default=None)

    def route(self, sell: str, buy: str, max_hops: int = 2) -> list:
        """Find the shortest chain of quotes from ``sell`` to ``buy``.

        One hop is a direct currency pair. Two hops go through a vehicle
        currency, for example LUMA -> ORRA -> NIMB.
        """
        if sell == buy:
            return []
        queue = deque([(sell, [])])
        seen = {sell}
        while queue:
            currency, path = queue.popleft()
            if len(path) >= max_hops:
                continue
            for quote in sorted(self.quotes, key=lambda q: -q.rate):
                if quote.sell != currency or quote.buy in seen:
                    continue
                best = self.best(quote.sell, quote.buy)
                step = path + [best]
                if quote.buy == buy:
                    return step
                seen.add(quote.buy)
                queue.append((quote.buy, step))
        raise RouteNotFound(f"no route from {sell} to {buy} within {max_hops} hops")


def convert(ledger: UnifiedLedger, amount: int, quote: Quote) -> int:
    """Convert minor units of ``quote.sell`` into minor units of ``quote.buy``,
    rounding down so the correspondent never pays out more than it quoted."""
    src = ledger.currencies[quote.sell]
    dst = ledger.currencies[quote.buy]
    major = Decimal(amount) / (10 ** src.minor_units)
    out = (major * quote.rate * (10 ** dst.minor_units)).quantize(Decimal(1), rounding=ROUND_DOWN)
    if out <= 0:
        raise LedgerError("amount too small to convert")
    return int(out)


@dataclass
class PaymentPlan:
    transaction: Transaction
    route: list
    sent: int
    received: int
    send_currency: str
    receive_currency: str

    def describe(self, ledger: UnifiedLedger) -> list[str]:
        lines = []
        for leg in self.transaction.legs:
            amount = ledger.fmt(leg.asset, leg.amount)
            if isinstance(leg, Burn):
                lines.append(f"burn     {amount:>22}  {leg.asset} held by {leg.holder}")
            elif isinstance(leg, Mint):
                lines.append(f"mint     {amount:>22}  {leg.asset} to {leg.to}")
            else:
                lines.append(f"transfer {amount:>22}  {leg.asset} {leg.frm} -> {leg.to}")
        return lines


def plan_cross_border_payment(
    ledger: UnifiedLedger,
    quotes: QuoteBook,
    *,
    payer: str,
    payer_bank: str,
    payee: str,
    payee_bank: str,
    amount: int,
    send_currency: str,
    receive_currency: str,
    memo: str = "",
    metadata: dict | None = None,
    consume_holds: list | None = None,
    max_hops: int = 2,
) -> PaymentPlan:
    """Build (but do not settle) an end-to-end payment from one firm's deposit
    in one currency to another firm's deposit in another currency."""
    route = quotes.route(send_currency, receive_currency, max_hops=max_hops)
    legs = [Burn(ledger.deposit_asset(payer_bank, send_currency), payer, amount)]
    signers = {payer, payer_bank}

    holder, currency, value = payer_bank, send_currency, amount
    for quote in route:
        if holder != quote.correspondent:
            legs.append(Transfer(ledger.reserve_asset(currency), holder, quote.correspondent, value))
        holder = quote.correspondent
        signers.add(holder)
        value = convert(ledger, value, quote)
        currency = quote.buy
    if holder != payee_bank:
        legs.append(Transfer(ledger.reserve_asset(currency), holder, payee_bank, value))
    legs.append(Mint(ledger.deposit_asset(payee_bank, receive_currency), payee, value))
    signers.add(payee_bank)

    tx = Transaction(
        legs=legs,
        authorized_by=signers,
        kind="cross_border_payment" if route else "domestic_payment",
        memo=memo,
        metadata=dict(metadata or {}),
        consume_holds=list(consume_holds or []),
    )
    return PaymentPlan(tx, route, amount, value, send_currency, receive_currency)


def plan_pvp(
    ledger: UnifiedLedger,
    *,
    bank_a: str,
    currency_a: str,
    amount_a: int,
    bank_b: str,
    currency_b: str,
    amount_b: int,
    memo: str = "",
) -> Transaction:
    """Payment versus payment: bank A pays reserves in one currency and bank B
    pays reserves in another, at the same instant. Neither can be left having
    paid without being paid (the risk known as Herstatt risk)."""
    return Transaction(
        legs=[
            Transfer(ledger.reserve_asset(currency_a), bank_a, bank_b, amount_a),
            Transfer(ledger.reserve_asset(currency_b), bank_b, bank_a, amount_b),
        ],
        authorized_by={bank_a, bank_b},
        kind="pvp_fx",
        memo=memo,
    )
