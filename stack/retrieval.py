"""Small bilingual operations corpus and character n-gram retrieval."""
import hashlib
import math
import os
import re

import httpx

DOCS = [
    "대사 reconciliation: reconciled compares balances, receipts and the ledger log. Stop on mismatch.",
    "거절 rejected: check pending KYC and blocked recipients. Rejected requests do not move money.",
    "중복 duplicate: retry the same ID with identical fields. A changed amount produces HTTP 409.",
    "이상치 outlier: high_outliers counts payments above the median plus six adjusted MADs. Review manually.",
    "환율 exchange: divide LUMA_minor by 100. NIMB_minor is expressed in whole units.",
]


def vector(text):
    values = [0.0] * 512
    for word in re.findall(r"\w+", text.lower()):
        for size in (2, 3):
            for start in range(len(word)-size+1):
                gram = word[start:start+size].encode()
                digest = hashlib.sha256(gram).digest()
                index = digest[1] if gram.isascii() else 256 + digest[3]
                values[index] += 1
    norm = math.hypot(*values)
    return [x/(norm or 1) for x in values]


def retrieve(question):
    base = os.environ["QDRANT"] + "/collections/bridge_ops"
    with httpx.Client(timeout=8) as client:
        if client.get(base).status_code == 404:
            client.put(base, json={"vectors": {"size": 512, "distance": "Cosine"}}).raise_for_status()
        points = [{"id": i, "vector": vector(doc), "payload": {"text": doc}} for i, doc in enumerate(DOCS)]
        client.put(base+"/points?wait=true", json={"points": points}).raise_for_status()
        hits = client.post(base+"/points/query", json={
            "query": vector(question), "limit": 2, "with_payload": True
        }).raise_for_status().json()["result"]["points"]
    return [hit["payload"]["text"] for hit in hits]
