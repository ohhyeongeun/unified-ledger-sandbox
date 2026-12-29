"""Single-writer event adapter for the fictional Unified Ledger Sandbox."""
import json
import re
import sqlite3
from statistics import median

from unified_ledger import plan_cross_border_payment
from unified_ledger.errors import LedgerError
from unified_ledger.world import (
    DRIFTWOOD, FIREFLY, KESTREL, LANTERN, MOONMOSS, SHADOW, build_world,
)

RECIPIENTS = {"exporter": MOONMOSS, "pending": DRIFTWOOD, "blocked": SHADOW}


def normalize(event):
    if not isinstance(event, dict) or set(event) != {"id", "recipient", "minor"}:
        raise ValueError("schema")
    key, recipient, amount = (event[k] for k in ("id", "recipient", "minor"))
    if not isinstance(key, str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,48}", key):
        raise ValueError("id")
    if not isinstance(recipient, str) or recipient not in RECIPIENTS:
        raise ValueError("recipient")
    if type(amount) is not int or not 0 < amount <= 10**12:
        raise ValueError("minor")
    return key, recipient, amount


def settle(world, key, recipient, amount):
    try:
        plan = plan_cross_border_payment(
            world.ledger, world.quotes, payer=FIREFLY, payer_bank=LANTERN,
            payee=RECIPIENTS[recipient], payee_bank=KESTREL, amount=amount,
            send_currency="LUMA", receive_currency="NIMB", memo=key,
        )
        entry = world.ledger.execute(plan.transaction)
        return "settled", plan.received, entry.tx_id, entry.hash
    except LedgerError as exc:
        return type(exc).__name__, 0, None, None


class Bridge:
    """SQLite is authoritative. Rebuild the in-memory model after rollback."""

    def __init__(self, path=":memory:"):
        self.db = sqlite3.connect(path)
        self.db.execute("""CREATE TABLE IF NOT EXISTS events(
            seq INTEGER PRIMARY KEY, id TEXT UNIQUE, recipient TEXT, minor INTEGER,
            status TEXT, received INTEGER, tx TEXT, digest TEXT)""")
        self.db.execute("CREATE TABLE IF NOT EXISTS errors(reason TEXT)")
        self.reload()

    def reload(self):
        self.world = build_world()
        self.start = self.balances()
        self.offset = len(self.world.ledger.log)
        self.count = 0
        for row in self.db.execute("SELECT * FROM events ORDER BY seq"):
            if settle(self.world, *row[1:4]) != row[4:]:
                raise RuntimeError("ledger replay mismatch")
            self.count += 1

    def balances(self):
        ledger = self.world.ledger
        return (ledger.balance(ledger.deposit_asset(LANTERN, "LUMA"), FIREFLY),
                ledger.balance(ledger.deposit_asset(KESTREL, "NIMB"), MOONMOSS))

    def reject(self, reason):
        self.db.execute("INSERT INTO errors VALUES (?)", (reason,))
        return {"status": "invalid", "reason": reason}

    def submit(self, event):
        try:
            with self.db:
                self.db.execute("BEGIN IMMEDIATE")
                if self.count != self.db.execute("SELECT count(*) FROM events").fetchone()[0]:
                    self.reload()
                try:
                    key, recipient, amount = normalize(event)
                except ValueError as exc:
                    return self.reject(str(exc))
                old = self.db.execute("SELECT * FROM events WHERE id=?", (key,)).fetchone()
                if old:
                    if old[2:4] != (recipient, amount):
                        return self.reject("id_conflict")
                    return {"status": old[4], "tx": old[6], "duplicate": True}
                result = settle(self.world, key, recipient, amount)
                self.db.execute("INSERT INTO events VALUES(NULL,?,?,?,?,?,?,?)",
                                (key, recipient, amount, *result))
                self.count += 1
                return {"status": result[0], "tx": result[2], "duplicate": False}
        except Exception:
            self.reload()
            raise

    def batch(self, lines):
        for line in lines:
            try:
                event = json.loads(line)
            except (ValueError, RecursionError):
                with self.db:
                    error = self.reject("json")
                yield error
                continue
            yield self.submit(event)

    def report(self):
        ledger = self.world.ledger
        ledger.check_invariants()
        rows = self.db.execute(
            "SELECT minor,received,tx,digest FROM events WHERE status='settled' ORDER BY seq"
        ).fetchall()
        sent = sum(r[0] for r in rows)
        received = sum(r[1] for r in rows)
        a, b = self.balances()
        receipts = [(e.tx_id, e.hash) for e in ledger.log[self.offset:]]
        valid = (ledger.verify_log() and receipts == [r[2:] for r in rows]
                 and (self.start[0]-a, b-self.start[1]) == (sent, received))
        amounts = [r[0] for r in rows]
        alerts = 0
        if len(amounts) >= 5:
            center = median(amounts)
            mad = median(abs(x-center) for x in amounts)
            alerts = sum(x-center > 6*max(1, mad) for x in amounts)
        return {"settled": len(rows), "rejected": self.count-len(rows),
                "invalid": self.db.execute("SELECT count(*) FROM errors").fetchone()[0],
                "LUMA_minor": sent, "NIMB_minor": received,
                "high_outliers": alerts, "reconciled": valid}
