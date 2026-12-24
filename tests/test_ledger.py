import io
import unittest
from contextlib import redirect_stdout
from datetime import timedelta
from decimal import Decimal

from unified_ledger import (
    Burn,
    ComplianceViolation,
    ConditionalPayment,
    ContractError,
    Currency,
    EventBoard,
    InsufficientFunds,
    LedgerError,
    Mint,
    NotEligible,
    RouteNotFound,
    State,
    Transaction,
    Transfer,
    plan_cross_border_payment,
    plan_pvp,
)
from unified_ledger.crossborder import Quote, convert
from unified_ledger.demo import run as run_demo
from unified_ledger.legacy import run_sequentially
from unified_ledger.world import (
    CB_LUMARIA,
    CB_NIMBARA,
    DRIFTWOOD,
    FIREFLY,
    KESTREL,
    LANTERN,
    LUMA,
    MOONMOSS,
    NIMB,
    POLARIS,
    SHADOW,
    SHIPPER,
    VAULTLINE,
    build_world,
)


def snapshot(ledger):
    return dict(ledger.balances), dict(ledger.supply), len(ledger.log)


class Base(unittest.TestCase):
    def setUp(self):
        self.world = build_world()
        self.L = self.world.ledger
        self.q = self.world.quotes
        self.ff_luma = self.L.deposit_asset(LANTERN, "LUMA")
        self.mm_nimb = self.L.deposit_asset(KESTREL, "NIMB")

    def tearDown(self):
        self.L.check_invariants()
        self.assertTrue(self.L.verify_log())

    def pay(self, amount_major, payee=MOONMOSS, **kw):
        return plan_cross_border_payment(
            self.L, self.q, payer=FIREFLY, payer_bank=LANTERN, payee=payee,
            payee_bank=KESTREL, amount=LUMA.to_minor(amount_major),
            send_currency="LUMA", receive_currency="NIMB", **kw,
        )


class CurrencyTests(unittest.TestCase):
    def test_codes_are_four_letters_so_they_never_match_iso(self):
        with self.assertRaises(ValueError):
            Currency("USD", "Not allowed", "Nowhere")
        with self.assertRaises(ValueError):
            Currency("luma", "lower", "Nowhere")

    def test_minor_units(self):
        self.assertEqual(LUMA.to_minor("12.34"), 1234)
        self.assertEqual(NIMB.to_minor(500), 500)
        with self.assertRaises(ValueError):
            NIMB.to_minor("1.5")
        self.assertEqual(LUMA.format(123456), "1,234.56 LUMA")
        self.assertEqual(NIMB.format(-7), "-7 NIMB")


class AtomicityTests(Base):
    def test_cross_border_payment_moves_every_leg_together(self):
        plan = self.pay(120_000)
        self.L.execute(plan.transaction)
        self.assertEqual(self.L.balance(self.ff_luma, FIREFLY), LUMA.to_minor(680_000))
        self.assertEqual(self.L.balance(self.mm_nimb, MOONMOSS), NIMB.to_minor(20_000_000 + 17_784_000))
        self.assertEqual(plan.received, 17_784_000)
        # Lantern lost reserves and the matching deposit liability.
        sheet = self.L.balance_sheet(LANTERN)
        self.assertEqual(sheet["reserves"]["LUMA"], LUMA.to_minor(4_880_000))
        self.assertEqual(sheet["deposits_owed"]["LUMA"], LUMA.to_minor(680_000))

    def test_a_failing_leg_leaves_everything_unchanged(self):
        before = snapshot(self.L)
        tx = Transaction(
            legs=[
                Transfer(self.L.reserve_asset("LUMA"), LANTERN, POLARIS, 100),
                Transfer(self.L.reserve_asset("NIMB"), POLARIS, KESTREL, 10**15),  # too much
            ],
            authorized_by={LANTERN, POLARIS},
        )
        with self.assertRaises(InsufficientFunds):
            self.L.execute(tx)
        self.assertEqual(snapshot(self.L), before)

    def test_order_of_legs_inside_a_bundle_does_not_matter(self):
        # Polaris receives LUMA and pays it on in the same bundle, listed in
        # "wrong" order; only the net end state must be non-negative.
        new_bank_luma = self.L.reserve_asset("LUMA")
        total = self.L.balance(new_bank_luma, POLARIS)
        tx = Transaction(
            legs=[
                Transfer(new_bank_luma, POLARIS, LANTERN, total + 5),
                Transfer(new_bank_luma, LANTERN, POLARIS, 5),
            ],
            authorized_by={LANTERN, POLARIS},
        )
        self.L.execute(tx)
        self.assertEqual(self.L.balance(new_bank_luma, POLARIS), 0)

    def test_pvp_is_all_or_nothing(self):
        before = snapshot(self.L)
        bad = plan_pvp(
            self.L, bank_a=POLARIS, currency_a="ORRA", amount_a=100,
            bank_b=VAULTLINE, currency_b="NIMB", amount_b=10**15,
        )
        with self.assertRaises(InsufficientFunds):
            self.L.execute(bad)
        self.assertEqual(snapshot(self.L), before)
        good = plan_pvp(
            self.L, bank_a=POLARIS, currency_a="ORRA", amount_a=100,
            bank_b=VAULTLINE, currency_b="NIMB", amount_b=160,
        )
        self.L.execute(good)
        self.assertEqual(self.L.balance(self.L.reserve_asset("ORRA"), VAULTLINE), 10_000_000_00 + 100)


class RuleTests(Base):
    def test_only_the_issuer_mints(self):
        tx = Transaction([Mint(self.L.reserve_asset("LUMA"), LANTERN, 1)], {LANTERN})
        with self.assertRaises(NotEligible):
            self.L.execute(tx)
        self.L.execute(Transaction([Mint(self.L.reserve_asset("LUMA"), LANTERN, 1)], {CB_LUMARIA}))

    def test_customers_cannot_hold_reserves(self):
        tx = Transaction([Transfer(self.L.reserve_asset("LUMA"), LANTERN, FIREFLY, 1)], {LANTERN})
        with self.assertRaises(NotEligible):
            self.L.execute(tx)

    def test_reserves_need_an_account_at_that_central_bank(self):
        tx = Transaction([Transfer(self.L.reserve_asset("NIMB"), POLARIS, LANTERN, 1)], {POLARIS})
        with self.assertRaises(NotEligible):
            self.L.execute(tx)

    def test_deposits_are_held_only_by_the_banks_customers(self):
        tx = Transaction([Transfer(self.ff_luma, FIREFLY, MOONMOSS, 1)], {FIREFLY})
        with self.assertRaises(NotEligible):
            self.L.execute(tx)

    def test_sender_must_authorise(self):
        tx = Transaction([Transfer(self.L.reserve_asset("LUMA"), LANTERN, POLARIS, 1)], {POLARIS})
        with self.assertRaises(NotEligible):
            self.L.execute(tx)
        tx = Transaction([Burn(self.ff_luma, FIREFLY, 1)], {LANTERN})
        with self.assertRaises(NotEligible):
            self.L.execute(tx)

    def test_amounts_must_be_positive_integers(self):
        for bad in (0, -1, 1.5, True):
            with self.assertRaises(LedgerError):
                self.L.execute(Transaction([Mint(self.L.reserve_asset("LUMA"), LANTERN, bad)], {CB_LUMARIA}))


class ComplianceTests(Base):
    def test_unverified_customer_is_rejected_before_settlement(self):
        before = snapshot(self.L)
        with self.assertRaises(ComplianceViolation) as ctx:
            self.L.execute(self.pay(1_000, payee=DRIFTWOOD).transaction)
        self.assertIn("KYC", str(ctx.exception))
        self.assertEqual(snapshot(self.L), before)
        self.world.kyc.verify(DRIFTWOOD)
        self.L.execute(self.pay(1_000, payee=DRIFTWOOD).transaction)

    def test_sanctioned_party_is_rejected(self):
        with self.assertRaises(ComplianceViolation) as ctx:
            self.L.execute(self.pay(1_000, payee=SHADOW).transaction)
        self.assertIn("sanctions", str(ctx.exception))

    def test_large_payment_needs_a_purpose(self):
        self.L.execute(
            Transaction([Mint(self.ff_luma, FIREFLY, LUMA.to_minor(2_000_000))], {LANTERN})
        )
        with self.assertRaises(ComplianceViolation):
            self.L.execute(self.pay(1_500_000).transaction)
        self.L.execute(self.pay(1_500_000, metadata={"purpose": "machinery import"}).transaction)

    def test_screening_runs_once_per_bundle(self):
        before = self.world.compliance.screened
        self.L.execute(self.pay(10).transaction)
        self.assertEqual(self.world.compliance.screened - before, 1)


class RoutingTests(Base):
    def test_direct_route_is_one_hop(self):
        route = self.q.route("LUMA", "NIMB")
        self.assertEqual([(r.sell, r.buy) for r in route], [("LUMA", "NIMB")])

    def test_vehicle_currency_route(self):
        self.q.quotes = [q for q in self.q.quotes if (q.sell, q.buy) != ("LUMA", "NIMB")]
        plan = self.pay(30_000)
        self.assertEqual([(r.sell, r.buy) for r in plan.route], [("LUMA", "ORRA"), ("ORRA", "NIMB")])
        self.assertEqual(plan.received, 4_430_430)
        self.L.execute(plan.transaction)

    def test_no_route(self):
        self.q.quotes = []
        with self.assertRaises(RouteNotFound):
            self.pay(10)
        with self.assertRaises(RouteNotFound):
            self.q.route("LUMA", "NIMB", max_hops=0)

    def test_conversion_rounds_down(self):
        q = Quote(POLARIS, "LUMA", "NIMB", Decimal("148.20"))
        self.assertEqual(convert(self.L, 1, q), 1)  # 0.01 LUMA -> 1.482 NIMB -> 1
        with self.assertRaises(LedgerError):
            convert(self.L, 1, Quote(POLARIS, "NIMB", "LUMA", Decimal("0.0001")))

    def test_better_rate_wins(self):
        self.q.add(POLARIS, "LUMA", "NIMB", "149.00")
        self.assertEqual(self.q.best("LUMA", "NIMB").rate, Decimal("149.00"))


class LegacyComparisonTests(Base):
    def test_step_by_step_settlement_can_strand_money(self):
        plan = self.pay(10_000, payee=DRIFTWOOD)
        result = run_sequentially(self.L, plan.transaction)
        self.assertFalse(result.ok)
        self.assertEqual(result.completed_steps, 3)
        self.assertEqual(len(result.stuck), 3)
        # The payer has paid, but the payee has not been credited.
        self.assertEqual(self.L.balance(self.ff_luma, FIREFLY), LUMA.to_minor(790_000))
        self.assertEqual(self.L.balance(self.mm_nimb, DRIFTWOOD), 0)
        self.assertGreater(result.elapsed_hours, 0)


class HoldAndContractTests(Base):
    def open_contract(self, event="ship-1", days=5, confirmer=SHIPPER, amount=50_000):
        return ConditionalPayment.open(
            self.L, self.q, self.events, payer=FIREFLY, payer_bank=LANTERN,
            payee=MOONMOSS, payee_bank=KESTREL, amount=LUMA.to_minor(amount),
            send_currency="LUMA", receive_currency="NIMB", event=event,
            confirmer=confirmer, deadline=self.L.clock.now() + timedelta(days=days),
        )

    def setUp(self):
        super().setUp()
        self.events = EventBoard()

    def test_hold_blocks_double_spending(self):
        self.open_contract(amount=790_000)
        with self.assertRaises(InsufficientFunds):
            self.L.execute(self.pay(20_000).transaction)
        self.L.execute(self.pay(10_000).transaction)

    def test_settles_when_the_agreed_confirmer_confirms(self):
        c = self.open_contract()
        self.assertEqual(c.poke(), State.LOCKED)
        self.events.confirm("ship-1", by="someone-else", at=self.L.clock.now())
        self.assertEqual(c.poke(), State.LOCKED)
        self.events.confirm("ship-1", by=SHIPPER, at=self.L.clock.now())
        self.assertEqual(c.poke(), State.SETTLED)
        self.assertFalse(self.L.holds)
        self.assertEqual(self.L.balance(self.ff_luma, FIREFLY), LUMA.to_minor(750_000))
        self.assertEqual(c.poke(), State.SETTLED)  # settling twice is impossible

    def test_refunds_after_the_deadline(self):
        c = self.open_contract(days=2)
        self.L.clock.advance(days=3)
        self.assertEqual(c.poke(), State.REFUNDED)
        self.assertEqual(self.L.available(self.ff_luma, FIREFLY), LUMA.to_minor(800_000))
        self.events.confirm("ship-1", by=SHIPPER, at=self.L.clock.now())
        self.assertEqual(c.poke(), State.REFUNDED)

    def test_only_payee_can_cancel(self):
        c = self.open_contract()
        with self.assertRaises(ContractError):
            c.cancel(by=FIREFLY)
        self.assertEqual(c.cancel(by=MOONMOSS), State.REFUNDED)
        with self.assertRaises(ContractError):
            c.cancel(by=MOONMOSS)

    def test_contract_is_checked_when_opened(self):
        with self.assertRaises(ComplianceViolation):
            ConditionalPayment.open(
                self.L, self.q, self.events, payer=FIREFLY, payer_bank=LANTERN,
                payee=SHADOW, payee_bank=KESTREL, amount=100, send_currency="LUMA",
                receive_currency="NIMB", event="x", confirmer=SHIPPER,
                deadline=self.L.clock.now() + timedelta(days=1),
            )
        self.assertFalse(self.L.holds)


class AuditTests(Base):
    def test_log_is_tamper_evident(self):
        self.L.execute(self.pay(100).transaction)
        entry = self.L.log[2]
        self.L.log[2] = entry.__class__(**{**entry.__dict__, "memo": "changed"})
        self.assertFalse(self.L.verify_log())
        self.L.log[2] = entry

    def test_views_redact_other_parties(self):
        self.L.execute(self.pay(100).transaction)
        payment = self.L.view_for(MOONMOSS)[-1]
        kinds = [leg["type"] for leg in payment["legs"]]
        self.assertEqual(kinds, ["redacted", "redacted", "redacted", "mint"])
        cb_view = self.L.view_for(CB_NIMBARA)[-1]
        self.assertEqual([leg["type"] for leg in cb_view["legs"]], ["redacted", "redacted", "transfer", "mint"])
        # Lantern never sees the Nimbara side of the payment.
        lantern = self.L.view_for(LANTERN)[-1]
        self.assertEqual([leg["type"] for leg in lantern["legs"]], ["burn", "transfer", "redacted", "redacted"])


class DemoTests(unittest.TestCase):
    def test_demo_runs_in_both_languages(self):
        for lang in ("ko", "en"):
            buf = io.StringIO()
            with redirect_stdout(buf):
                run_demo(lang)
            self.assertIn("Agorá", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
