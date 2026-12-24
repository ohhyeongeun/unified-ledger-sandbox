"""Smallest useful example: one cross-border payment on the fictional world.

    python examples/quickstart.py
"""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))

from unified_ledger import plan_cross_border_payment  # noqa: E402
from unified_ledger.world import FIREFLY, KESTREL, LANTERN, LUMA, MOONMOSS, build_world  # noqa: E402

world = build_world()
ledger = world.ledger

plan = plan_cross_border_payment(
    ledger,
    world.quotes,
    payer=FIREFLY,
    payer_bank=LANTERN,
    payee=MOONMOSS,
    payee_bank=KESTREL,
    amount=LUMA.to_minor(2_500),
    send_currency="LUMA",
    receive_currency="NIMB",
    memo="sample invoice",
)
print("\n".join(plan.describe(ledger)))
entry = ledger.execute(plan.transaction)
print(f"settled as {entry.tx_id}, hash {entry.hash[:16]}…")
print("Moonmoss now holds:", ledger.holdings(MOONMOSS))
ledger.check_invariants()
