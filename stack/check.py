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
