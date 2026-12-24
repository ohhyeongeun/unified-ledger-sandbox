"""A ready-made fictional world for the demo and the tests.

Every country, currency, bank and firm here is invented. The four-letter
currency codes cannot collide with real ISO 4217 codes, which have three.
"""

from __future__ import annotations

from dataclasses import dataclass

from .compliance import Compliance, KycRule, LargeValueRule, SanctionsRule
from .crossborder import QuoteBook
from .ledger import Mint, SimClock, Transaction, UnifiedLedger
from .model import Currency, Participant, Role

# Currencies -----------------------------------------------------------------
LUMA = Currency("LUMA", "Lumen", "Lumaria", minor_units=2)
NIMB = Currency("NIMB", "Nimbo", "Nimbara", minor_units=0)
ORRA = Currency("ORRA", "Orren", "Orrenia", minor_units=2)

# Participant ids --------------------------------------------------------------
CB_LUMARIA = "cb-lumaria"
CB_NIMBARA = "cb-nimbara"
CB_ORRENIA = "cb-orrenia"
LANTERN = "lantern-bank"  # domestic bank in Lumaria
KESTREL = "kestrel-bank"  # domestic bank in Nimbara
POLARIS = "polaris-bridge"  # global correspondent: LUMA, NIMB, ORRA
VAULTLINE = "vaultline-bank"  # Orrenian correspondent: ORRA, NIMB
FIREFLY = "firefly-optics"  # importer in Lumaria
MOONMOSS = "moonmoss-textiles"  # exporter in Nimbara
DRIFTWOOD = "driftwood-traders"  # new Nimbara firm, KYC not finished
SHADOW = "shadow-shell"  # on the fictional sanctions list
SHIPPER = "tidewater-logistics"  # confirms deliveries; holds no money


@dataclass
class World:
    ledger: UnifiedLedger
    quotes: QuoteBook
    compliance: Compliance

    @property
    def kyc(self) -> KycRule:
        return self.compliance.find("kyc")

    @property
    def sanctions(self) -> SanctionsRule:
        return self.compliance.find("sanctions")


def build_world(clock: SimClock | None = None) -> World:
    compliance = Compliance(
        [
            KycRule(),
            SanctionsRule({SHADOW}),
            LargeValueRule({"LUMA": LUMA.to_minor(1_000_000), "NIMB": NIMB.to_minor(150_000_000)}),
        ]
    )
    ledger = UnifiedLedger(clock=clock, compliance=compliance)

    for currency, cb_id, cb_name in [
        (LUMA, CB_LUMARIA, "Central Bank of Lumaria"),
        (NIMB, CB_NIMBARA, "Central Bank of Nimbara"),
        (ORRA, CB_ORRENIA, "Central Bank of Orrenia"),
    ]:
        ledger.add_currency(
            currency, Participant(cb_id, cb_name, Role.CENTRAL_BANK, currency.jurisdiction)
        )

    banks = [
        Participant(LANTERN, "Lantern Bank", Role.COMMERCIAL_BANK, "Lumaria", {"LUMA"}),
        Participant(KESTREL, "Kestrel Bank", Role.COMMERCIAL_BANK, "Nimbara", {"NIMB"}),
        Participant(POLARIS, "Polaris Bridge Bank", Role.COMMERCIAL_BANK, "Lumaria", {"LUMA", "NIMB", "ORRA"}),
        Participant(VAULTLINE, "Vaultline Bank", Role.COMMERCIAL_BANK, "Orrenia", {"ORRA", "NIMB"}),
    ]
    for bank in banks:
        ledger.add_participant(bank)
        for code in bank.reserve_access:
            ledger.open_deposit_token(bank.id, code)

    customers = [
        Participant(FIREFLY, "Firefly Optics", Role.CUSTOMER, "Lumaria", banks={LANTERN}),
        Participant(MOONMOSS, "Moonmoss Textiles", Role.CUSTOMER, "Nimbara", banks={KESTREL}),
        Participant(DRIFTWOOD, "Driftwood Traders", Role.CUSTOMER, "Nimbara", banks={KESTREL}),
        Participant(SHADOW, "Shadow Shell Co.", Role.CUSTOMER, "Nimbara", banks={KESTREL}),
    ]
    for customer in customers:
        ledger.add_participant(customer)
    kyc = compliance.find("kyc")
    for cid in (FIREFLY, MOONMOSS, SHADOW):  # Driftwood is still waiting
        kyc.verify(cid)

    # Central banks supply reserves (in real life: against collateral).
    seed_reserves = [
        (CB_LUMARIA, "LUMA", LANTERN, LUMA.to_minor(5_000_000)),
        (CB_LUMARIA, "LUMA", POLARIS, LUMA.to_minor(20_000_000)),
        (CB_NIMBARA, "NIMB", KESTREL, NIMB.to_minor(900_000_000)),
        (CB_NIMBARA, "NIMB", POLARIS, NIMB.to_minor(3_000_000_000)),
        (CB_NIMBARA, "NIMB", VAULTLINE, NIMB.to_minor(2_000_000_000)),
        (CB_ORRENIA, "ORRA", POLARIS, ORRA.to_minor(10_000_000)),
        (CB_ORRENIA, "ORRA", VAULTLINE, ORRA.to_minor(10_000_000)),
    ]
    for cb, code, bank, amount in seed_reserves:
        ledger.execute(
            Transaction([Mint(ledger.reserve_asset(code), bank, amount)], {cb}, kind="reserve_supply")
        )

    # Banks lend to their customers, which creates deposits.
    ledger.execute(
        Transaction(
            [Mint(ledger.deposit_asset(LANTERN, "LUMA"), FIREFLY, LUMA.to_minor(800_000))],
            {LANTERN},
            kind="loan",
        )
    )
    ledger.execute(
        Transaction(
            [Mint(ledger.deposit_asset(KESTREL, "NIMB"), MOONMOSS, NIMB.to_minor(20_000_000))],
            {KESTREL},
            kind="loan",
        )
    )

    quotes = QuoteBook()
    quotes.add(POLARIS, "LUMA", "NIMB", "148.20")  # 1 Lumen buys 148.20 Nimbo
    quotes.add(POLARIS, "NIMB", "LUMA", "0.006710")
    quotes.add(POLARIS, "LUMA", "ORRA", "0.9150")
    quotes.add(VAULTLINE, "ORRA", "NIMB", "161.40")
    return World(ledger, quotes, compliance)
