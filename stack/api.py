"""Single worker API. The original bridge remains the settlement engine."""
import os
from contextlib import asynccontextmanager

from fastapi import FastAPI, HTTPException
from pydantic import BaseModel, ConfigDict, Field

from ledger_bridge import Bridge


class Payment(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)
    id: str = Field(pattern="^[A-Za-z0-9_-]{1,48}$")
    recipient: str
    minor: int = Field(gt=0, le=10**12)


@asynccontextmanager
async def lifespan(app):
    app.state.bridge = Bridge(os.getenv("BRIDGE_DB", ":memory:"))
    try:
        yield
    finally:
        app.state.bridge.db.close()


app = FastAPI(title="Ledger Bridge", version="1.0.0", lifespan=lifespan)


@app.post("/payments")
async def pay(event: Payment):
    result = app.state.bridge.submit(event.model_dump())
    if result["status"] == "invalid":
        raise HTTPException(409 if result["reason"] == "id_conflict" else 422, result["reason"])
    return result


@app.get("/summary")
async def summary():
    return app.state.bridge.report()


@app.post("/sync")
async def project():
    if not os.getenv("PG_DSN"):
        raise HTTPException(503, "projection disabled")
    from stack.projection import sync
    return sync(app.state.bridge)


@app.get("/cache")
async def cached():
    if not os.getenv("CACHE_URL"):
        raise HTTPException(503, "cache disabled")
    import json
    import redis
    raw = redis.Redis.from_url(os.environ["CACHE_URL"], socket_timeout=3).get("bridge:summary")
    if raw is None:
        raise HTTPException(404, "refresh via /sync")
    return json.loads(raw)


@app.post("/export")
async def lake():
    if not os.getenv("MINIO_HOST") or not app.state.bridge.count:
        raise HTTPException(409, "configure MinIO and submit events")
    from stack.lake import export
    return export(app.state.bridge)


class Question(BaseModel):
    question: str = Field(min_length=2, max_length=240)


@app.post("/context")
async def context(request: Question):
    from stack.retrieval import retrieve
    if not os.getenv("QDRANT"):
        raise HTTPException(503, "retrieval disabled")
    return {"summary": await summary(), "sources": retrieve(request.question)}


@app.post("/analyze")
async def analyze(request: Question):
    import httpx
    import json
    if not os.getenv("OLLAMA"):
        raise HTTPException(503, "model disabled")
    evidence = await context(request)
    if not evidence["summary"]["reconciled"]:
        raise HTTPException(409, "reconcile first")
    prompt = ("Explain the fictional ledger in two sentences using only this evidence. "
              "Do not suggest transactions. Quote the settled count.\n" +
              json.dumps(evidence, ensure_ascii=False) + "\nQuestion: " + request.question)
    model = os.getenv("MODEL", "qwen2.5:0.5b")
    async with httpx.AsyncClient(timeout=180) as client:
        response = await client.post(os.environ["OLLAMA"] + "/api/generate", json={
            "model": model, "prompt": prompt, "stream": False,
            "options": {"temperature": 0, "num_predict": 96, "num_ctx": 2048}
        })
    if response.is_error or not response.json().get("response", "").strip():
        raise HTTPException(502, "model did not return text")
    answer = response.json()
    return {**evidence, "model": model, "analysis": answer["response"],
            "generated_tokens": answer.get("eval_count")}


class Envelope(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)
    payload: str = Field(max_length=512)


@app.post("/channels/{channel}")
async def adapt(channel: str, envelope: Envelope):
    """Fictional EAI CSV, MCI JSON and FEP fixed-width messages."""
    import re
    from pydantic import ValidationError
    raw = envelope.payload
    try:
        if channel == "mci":
            return await pay(Payment.model_validate_json(raw))
        if channel == "eai":
            key, recipient, amount = raw.split(",")
        elif channel == "fep" and len(raw) == 25:
            key = raw[:12].rstrip(" ")
            recipient = {"E": "exporter", "P": "pending", "B": "blocked"}[raw[12]]
            amount = raw[13:]
        else:
            raise ValueError()
        if not re.fullmatch("[0-9]{1,13}", amount):
            raise ValueError()
        payment = Payment(id=key, recipient=recipient, minor=int(amount))
    except (ValueError, KeyError, ValidationError):
        raise HTTPException(422, "invalid channel message")
    return await pay(payment)


@app.get("/metrics")
async def metrics():
    from fastapi.responses import PlainTextResponse
    report = await summary()
    lines = [f"bridge_{name.lower()} {int(value)}" for name, value in report.items()]
    return PlainTextResponse("\n".join(lines)+"\n")
