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


app = FastAPI(title="Ledger Bridge", version="0.2.0", lifespan=lifespan)


@app.post("/payments")
async def pay(event: Payment):
    result = app.state.bridge.submit(event.model_dump())
    if result["status"] == "invalid":
        raise HTTPException(409 if result["reason"] == "id_conflict" else 422, result["reason"])
    return result


@app.get("/summary")
async def summary():
    return app.state.bridge.report()
