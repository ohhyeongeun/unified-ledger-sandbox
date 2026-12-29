"""Run against an empty sandbox only."""
import statistics
import time

import httpx


def bench(client, n=300):
    latencies = []
    start = time.perf_counter()
    for i in range(n):
        event = {"id": f"perf-{i}", "recipient": "exporter", "minor": 10000}
        before = time.perf_counter()
        r = client.post("/payments", json=event).raise_for_status().json()
        latencies.append(1000*(time.perf_counter()-before))
        assert r["status"] == "settled" and not r["duplicate"], r
    duration = time.perf_counter()-start
    print(f"n={n} requests/s={n/duration:.2f} median_ms={statistics.median(latencies):.2f} "
          f"p95_ms={sorted(latencies)[int(n*.95)-1]:.2f}", flush=True)
    assert client.post("/payments", json=event).json()["duplicate"]
    report = client.get("/summary").json()
    print(report, flush=True)
    assert report["settled"] == n and report["reconciled"] and report["NIMB_minor"] == n*14820


if __name__ == "__main__":
    with httpx.Client(trust_env=False, base_url="http://127.0.0.1:18080", timeout=30) as client:
        bench(client)
