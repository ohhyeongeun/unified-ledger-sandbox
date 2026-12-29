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


app = FastAPI(title="Ledger Bridge", version="0.6.0", lifespan=lifespan)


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
