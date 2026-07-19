"""ChatSource HTTP sidecar for Nudge."""

from __future__ import annotations

import logging
import os
from contextlib import asynccontextmanager
from typing import Optional

import httpx
from fastapi import FastAPI, HTTPException
from pydantic import BaseModel, Field

from .adapter import IncomingMessage
from .mock_adapter import MockChatSource
from .wechat_adapter import build_adapter

logging.basicConfig(level=logging.INFO)
logger = logging.getLogger("nudge.chatsource")

AGENT_URL = os.getenv("CHATSOURCE_AGENT_URL", "http://127.0.0.1:8080").rstrip("/")
MODE = os.getenv("CHATSOURCE_MODE", "mock")
SESSION_DIR = os.getenv("CHATSOURCE_SESSION_DIR", "./session")

adapter = build_adapter(MODE, SESSION_DIR)


def forward_to_agent(msg: IncomingMessage) -> None:
    payload = {
        "id": msg.id,
        "chat_id": msg.chat_id,
        "chat_name": msg.chat_name,
        "is_group": msg.is_group,
        "sender": msg.sender,
        "text": msg.text,
        "timestamp": msg.timestamp,
        "is_file_transfer": msg.is_file_transfer,
    }
    try:
        with httpx.Client(timeout=10.0) as client:
            r = client.post(f"{AGENT_URL}/api/ingest", json=payload)
            r.raise_for_status()
    except Exception as exc:  # noqa: BLE001
        logger.warning("forward ingest failed: %s", exc)


@asynccontextmanager
async def lifespan(_app: FastAPI):
    adapter.on_message(forward_to_agent)
    adapter.start()
    logger.info("ChatSource started mode=%s", MODE)
    yield
    adapter.stop()


app = FastAPI(title="Nudge ChatSource", lifespan=lifespan)


class WatchBody(BaseModel):
    watched: bool


class SendBody(BaseModel):
    chat_id: str
    text: str


class SimulateBody(BaseModel):
    chat_id: str = "chat_alex"
    text: str = "don't forget Thursday afternoon demo, bring laptop"
    sender: str = "Alex"
    is_file_transfer: Optional[bool] = None


@app.get("/health")
def health():
    return {"ok": True, "service": "nudge-chatsource", "mode": MODE}


@app.get("/login/status")
def login_status():
    return adapter.login_status()


@app.post("/login/refresh")
def login_refresh():
    """Request a new QR / login attempt (real + mock)."""
    if hasattr(adapter, "restart_login"):
        return adapter.restart_login()  # type: ignore[attr-defined]
    raise HTTPException(status_code=501, detail="refresh not supported")


class SeedWatchedBody(BaseModel):
    chat_ids: list[str] = Field(default_factory=list)


@app.post("/watched/seed")
def seed_watched(body: SeedWatchedBody):
    """Rehydrate sidecar watch set from agent DB after restart."""
    if hasattr(adapter, "seed_watched"):
        adapter.seed_watched(body.chat_ids)  # type: ignore[attr-defined]
        return {"ok": True, "count": len(body.chat_ids)}
    raise HTTPException(status_code=501, detail="seed not supported")


@app.get("/chats")
def list_chats():
    return [
        {
            "id": c.id,
            "name": c.name,
            "is_group": c.is_group,
            "watched": c.watched,
        }
        for c in adapter.list_chats()
    ]


@app.post("/chats/{chat_id}/watch")
def set_watch(chat_id: str, body: WatchBody):
    adapter.set_watched(chat_id, body.watched)
    return {"id": chat_id, "watched": body.watched}


@app.post("/send")
def send(body: SendBody):
    try:
        adapter.send(body.chat_id, body.text)
    except Exception as exc:  # noqa: BLE001
        raise HTTPException(status_code=502, detail=str(exc)) from exc
    return {"ok": True}


@app.post("/simulate")
def simulate(body: SimulateBody):
    """Mock-only helper to inject messages for end-to-end demos."""
    if not isinstance(adapter, MockChatSource):
        raise HTTPException(status_code=400, detail="simulate only available in mock mode")
    msg = adapter.simulate_message(
        body.chat_id,
        body.text,
        sender=body.sender,
        is_file_transfer=body.is_file_transfer,
    )
    return {
        "ok": True,
        "message": {
            "id": msg.id,
            "chat_id": msg.chat_id,
            "text": msg.text,
            "is_file_transfer": msg.is_file_transfer,
        },
    }


@app.get("/debug/sent")
def debug_sent():
    if isinstance(adapter, MockChatSource):
        return adapter.state.sent_log[-50:]
    return []
