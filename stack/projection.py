"""Rebuildable PostgreSQL projection and Redis summary cache."""
import json
import os


def sync(bridge):
    import psycopg
    import redis
    report = bridge.report()
    if not report["reconciled"]:
        raise RuntimeError("reconciliation failed")
    with psycopg.connect(os.environ["PG_DSN"], connect_timeout=4) as conn:
        conn.execute("""CREATE TABLE IF NOT EXISTS payments(
          seq bigint PRIMARY KEY, id text UNIQUE, recipient text, minor bigint,
          status text, received bigint, tx text, digest text, published boolean DEFAULT false)""")
        n = conn.execute("SELECT count(*) FROM payments").fetchone()[0]
        if n > bridge.count:
            raise RuntimeError("projection ahead of ledger")
        rows = bridge.db.execute("SELECT * FROM events WHERE seq>? ORDER BY seq", (n,)).fetchall()
        with conn.cursor() as cur:
            cur.executemany("INSERT INTO payments VALUES (%s,%s,%s,%s,%s,%s,%s,%s,false)", rows)
        projection = conn.execute("SELECT seq,id,recipient,minor,status,received,tx,digest FROM payments ORDER BY seq")
        if projection.fetchall() != bridge.db.execute("SELECT * FROM events ORDER BY seq").fetchall():
            raise RuntimeError("projection mismatch")
    cache = redis.Redis.from_url(os.environ["CACHE_URL"], socket_timeout=3, socket_connect_timeout=3)
    cache.set("bridge:summary", json.dumps(report), ex=60)
    return report
