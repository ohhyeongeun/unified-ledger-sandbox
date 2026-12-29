"""One ordered outbox dispatcher and an idempotent Kafka audit consumer."""
import json
import os
import time

import psycopg
from confluent_kafka import Consumer, Producer

TOPIC = "bridge.v1"
CONFIG = {"bootstrap.servers": os.environ["KAFKA"]}


def run():
    producer = Producer({**CONFIG, "enable.idempotence": True, "message.timeout.ms": 15000})
    consumer = Consumer({**CONFIG, "group.id": "bridge-audit", "auto.offset.reset": "earliest",
                         "enable.auto.commit": False})
    consumer.subscribe([TOPIC])
    try:
        with psycopg.connect(os.environ["PG_DSN"], autocommit=True) as db:
            db.execute("CREATE TABLE IF NOT EXISTS audit(id text PRIMARY KEY, payload jsonb)")
            while True:
                if not db.execute("SELECT to_regclass('public.payments')").fetchone()[0]:
                    time.sleep(1)
                    continue
                rows = db.execute("SELECT id,status,received FROM payments WHERE NOT published ORDER BY seq LIMIT 100")
                sent = []
                for key, status, received in rows:
                    body = json.dumps({"id": key, "status": status, "received": received})
                    producer.produce(TOPIC, key=key, value=body,
                                     on_delivery=lambda err, msg: sent.append(msg.key().decode()) if not err else None)
                producer.flush(16)
                if sent:
                    db.execute("UPDATE payments SET published=true WHERE id=ANY(%s)", (sent,))
                for msg in consumer.consume(100, timeout=0.5):
                    if msg.error():
                        continue
                    payload = json.loads(msg.value())
                    db.execute("INSERT INTO audit VALUES(%s,%s::jsonb) ON CONFLICT DO NOTHING",
                               (payload["id"], msg.value().decode()))
                    consumer.commit(message=msg, asynchronous=False)
    finally:
        consumer.close()


if __name__ == "__main__":
    run()
