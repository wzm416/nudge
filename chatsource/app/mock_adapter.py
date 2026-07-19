"""Deterministic mock ChatSource for local/demo use without real WeChat."""

from __future__ import annotations

import base64
import io
import threading
import time
import uuid
from datetime import datetime, timezone

import qrcode

from .adapter import AdapterState, Chat, ChatSourceAdapter, IncomingMessage


SAMPLE_CHATS = [
    Chat(id="chat_family", name="Family group", is_group=True, watched=True),
    Chat(id="chat_alex", name="Alex Chen", is_group=False, watched=True),
    Chat(id="chat_book", name="Book club", is_group=True, watched=False),
    Chat(id="filehelper", name="File Transfer", is_group=False, watched=True),
]


class MockChatSource(ChatSourceAdapter):
    def __init__(self) -> None:
        self.state = AdapterState(watched={c.id for c in SAMPLE_CHATS if c.watched})
        self._logged_in = False
        self._user = "mock-user"
        self._qr = self._make_qr("nudge-mock-login://" + uuid.uuid4().hex)
        self._timer: threading.Timer | None = None
        self._lock = threading.Lock()

    def start(self) -> None:
        # Auto-complete "scan" after a few seconds for demo convenience.
        self._timer = threading.Timer(3.0, self._fake_login)
        self._timer.daemon = True
        self._timer.start()

    def stop(self) -> None:
        if self._timer:
            self._timer.cancel()

    def restart_login(self) -> dict:
        with self._lock:
            self._logged_in = False
            self._qr = self._make_qr("nudge-mock-login://" + uuid.uuid4().hex)
        if self._timer:
            self._timer.cancel()
        self._timer = threading.Timer(3.0, self._fake_login)
        self._timer.daemon = True
        self._timer.start()
        return self.login_status()

    def seed_watched(self, chat_ids: list[str]) -> None:
        with self._lock:
            self.state.watched = {c for c in chat_ids if c}
            self.state.watched.add("filehelper")

    def _fake_login(self) -> None:
        with self._lock:
            self._logged_in = True

    def login_status(self) -> dict:
        with self._lock:
            if self._logged_in:
                return {
                    "status": "logged_in",
                    "qr_data_url": None,
                    "user_name": self._user,
                    "mode": "mock",
                }
            return {
                "status": "qr",
                "qr_data_url": self._qr,
                "user_name": None,
                "mode": "mock",
            }

    def list_chats(self) -> list[Chat]:
        out = []
        for c in SAMPLE_CHATS:
            out.append(
                Chat(
                    id=c.id,
                    name=c.name,
                    is_group=c.is_group,
                    watched=c.id in self.state.watched,
                )
            )
        return out

    def set_watched(self, chat_id: str, watched: bool) -> None:
        if watched:
            self.state.watched.add(chat_id)
        else:
            self.state.watched.discard(chat_id)

    def send(self, chat_id: str, text: str) -> None:
        self.state.sent_log.append(
            {"chat_id": chat_id, "text": text, "ts": time.time()}
        )
        # Echo File Transfer replies back as inbound FT messages only when simulating user — not here.

    def simulate_message(
        self,
        chat_id: str,
        text: str,
        sender: str = "peer",
        is_file_transfer: bool | None = None,
    ) -> IncomingMessage:
        chat = next((c for c in SAMPLE_CHATS if c.id == chat_id), None)
        name = chat.name if chat else chat_id
        is_group = chat.is_group if chat else False
        ft = is_file_transfer if is_file_transfer is not None else chat_id == "filehelper"
        msg = IncomingMessage(
            id=f"mock-{uuid.uuid4().hex}",
            chat_id=chat_id,
            chat_name=name,
            is_group=is_group,
            sender=sender,
            text=text,
            timestamp=datetime.now(timezone.utc).isoformat(),
            is_file_transfer=ft,
        )
        if chat_id in self.state.watched or ft:
            self.emit(msg)
        return msg

    @staticmethod
    def _make_qr(payload: str) -> str:
        img = qrcode.make(payload)
        buf = io.BytesIO()
        img.save(buf, format="PNG")
        b64 = base64.b64encode(buf.getvalue()).decode("ascii")
        return f"data:image/png;base64,{b64}"
