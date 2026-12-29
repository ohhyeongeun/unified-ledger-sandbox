import io
import os

import pyarrow as pa
import pyarrow.parquet as pq

BUCKET = "bridge-lake"


def parquet(bridge):
    if not bridge.report()["reconciled"]:
        raise RuntimeError("unreconciled ledger")
    cursor = bridge.db.execute("SELECT seq,id,minor,status,received,tx,digest FROM events ORDER BY seq")
    names = [col[0] for col in cursor.description]
    table = pa.Table.from_pylist([dict(zip(names, row)) for row in cursor])
    if not table.num_rows:
        raise ValueError("empty ledger")
    buf = io.BytesIO()
    pq.write_table(table, buf, compression="zstd")
    return table, buf.getvalue()


def export(bridge):
    from minio import Minio
    client = Minio(os.environ["MINIO_HOST"], access_key=os.environ["MINIO_ROOT_USER"],
                   secret_key=os.environ["MINIO_ROOT_PASSWORD"], secure=False)
    table, data = parquet(bridge)
    key = f"payments/through-{table.num_rows}.parquet"
    if not client.bucket_exists(BUCKET):
        client.make_bucket(BUCKET)
    client.put_object(BUCKET, key, io.BytesIO(data), len(data))
    obj = client.get_object(BUCKET, key)
    try:
        if not pq.read_table(io.BytesIO(obj.read())).equals(table):
            raise RuntimeError("Parquet mismatch")
    finally:
        obj.close()
        obj.release_conn()
    return {"key": key, "rows": table.num_rows, "bytes": len(data)}
