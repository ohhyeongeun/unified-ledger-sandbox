import json
import sqlite3
import tempfile
import unittest
from pathlib import Path

from ledger_bridge import Bridge
from ledger_bridge.__main__ import rpc, snapshot

EVENT = {"id": "A1", "recipient": "exporter", "minor": 10000}


class TestBridge(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "bridge.db"
        self.b = Bridge(self.path)
        self.addCleanup(self.b.db.close)

    def test_mixed(self):
        self.b.submit(EVENT)
        with (Path(__file__).resolve().parents[1] / "ledger_bridge/demo.jsonl").open() as f:
            results = list(self.b.batch(f))
        self.assertTrue(results[0]["duplicate"])
        self.assertEqual(results[-2]["reason"], "id_conflict")
        self.assertEqual(snapshot(self.path), {
            "settled": 5, "rejected": 2, "invalid": 2, "LUMA_minor": 291000,
            "NIMB_minor": 431262, "high_outliers": 1, "reconciled": True})

    def test_validation(self):
        for amount in [True, "1", 4.5, 0, -4, None]:
            self.assertEqual(self.b.submit(dict(EVENT, minor=amount))["status"], "invalid")
        self.assertEqual(list(self.b.batch(["{", json.dumps(EVENT)]))[1]["status"], "settled")

    def test_denials(self):
        before = self.b.balances()
        for name in ["pending", "blocked"]:
            item = self.b.submit(dict(EVENT, id=name, recipient=name))
            self.assertEqual(item["status"], "ComplianceViolation")
        self.assertEqual(before, self.b.balances())

    def test_rollback(self):
        self.b.db.execute("""CREATE TRIGGER fail BEFORE INSERT ON events
                            BEGIN SELECT RAISE(ABORT, 'failed write'); END""")
        with self.assertRaises(sqlite3.IntegrityError):
            self.b.submit(EVENT)
        self.assertEqual(self.b.start, self.b.balances())
        self.assertTrue(self.b.report()["reconciled"])

    def test_replay(self):
        original = self.b.submit(EVENT)
        self.b.reload()
        self.assertEqual(self.b.submit(EVENT)["tx"], original["tx"])
        self.assertEqual(self.b.report()["settled"], 1)
        with self.b.db:
            self.b.db.execute("UPDATE events SET received=0")
        self.assertFalse(self.b.report()["reconciled"])
        with self.assertRaises(RuntimeError):
            snapshot(self.path)

    def test_read_only(self):
        self.b.submit(EVENT)
        req = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "submit"}}
        self.assertIn("error", rpc(req, self.path))
        req["params"]["name"] = "ledger_summary"
        report = json.loads(rpc(req, self.path)["result"]["content"][0]["text"])
        self.assertEqual(report, self.b.report())
