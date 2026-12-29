import unittest

from fastapi.testclient import TestClient
from stack.api import app

EVENT = dict(id="one", recipient="exporter", minor=10000)


class Integration(unittest.TestCase):
    def test_http(self):
        with TestClient(app) as c:
            self.assertIn("/payments", c.get("/openapi.json").json()["paths"])
            self.assertEqual(c.post("/payments", json=EVENT).json()["status"], "settled")
            self.assertTrue(c.post("/payments", json=EVENT).json()["duplicate"])
            self.assertEqual(c.post("/payments", json=dict(EVENT, minor=1)).status_code, 409)
            self.assertEqual(c.post("/payments", json=dict(EVENT, minor=True)).status_code, 422)
            self.assertTrue(c.get("/summary").json()["reconciled"])

    def test_parquet(self):
        import io
        import pyarrow.parquet as pq
        from stack.lake import parquet
        with TestClient(app) as c:
            c.post("/payments", json=EVENT)
        from ledger_bridge import Bridge
        b = Bridge()
        self.addCleanup(b.db.close)
        b.submit(EVENT)
        table, data = parquet(b)
        self.assertTrue(pq.read_table(io.BytesIO(data)).equals(table))
        self.assertEqual(table["received"][0].as_py(), 14820)

    def test_ranking(self):
        from stack.retrieval import DOCS, vector
        for i, word in enumerate(["대사", "거절", "중복", "이상치", "환율"]):
            scores = [sum(x*y for x, y in zip(vector(word), vector(doc))) for doc in DOCS]
            self.assertEqual(scores.index(max(scores)), i)

    def test_channels(self):
        import json
        with TestClient(app) as c:
            for channel, payload in [("mci", json.dumps(EVENT)), ("eai", "one,exporter,10000"),
                                     ("fep", "one".ljust(12)+"E000000010000")]:
                r = c.post("/channels/"+channel, json={"payload": payload})
                self.assertEqual(r.json()["duplicate"], channel != "mci")
            self.assertEqual(c.post("/channels/fep", json={"payload": "x"}).status_code, 422)
            self.assertEqual(c.get("/summary").json()["settled"], 1)

    def test_restore(self):
        import tempfile
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as root, patch.dict("os.environ", BRIDGE_DB=root+"/test.db"):
            with TestClient(app) as c:
                c.post("/payments", json=EVENT)
            with TestClient(app) as c:
                self.assertTrue(c.post("/payments", json=EVENT).json()["duplicate"])
                self.assertIn("bridge_reconciled 1", c.get("/metrics").text)
