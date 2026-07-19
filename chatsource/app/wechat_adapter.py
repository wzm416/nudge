"""
Real WeChat adapter behind ChatSource.

Bridge: itchat-uos (web WeChat protocol fork). Kept optional so mock/default
installs stay lightweight. Swap this module if the ecosystem moves again.
"""

from __future__ import annotations

import base64
import logging
import threading
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Optional

from .adapter import Chat, ChatSourceAdapter, IncomingMessage

logger = logging.getLogger("nudge.chatsource.wechat")

FILEHELPER_IDS = {"filehelper", "filehelper@", "文件传输助手"}


class WeChatBridgeAdapter(ChatSourceAdapter):
    """Thin wrapper around itchat-uos with graceful degradation."""

    def __init__(self, session_dir: str) -> None:
        self.session_dir = Path(session_dir)
        self.session_dir.mkdir(parents=True, exist_ok=True)
        self._itchat: Any = None
        self._thread: Optional[threading.Thread] = None
        self._status = "starting"
        self._qr_data_url: Optional[str] = None
        self._user_name: Optional[str] = None
        self._watched: set[str] = set()
        self._chats: dict[str, Chat] = {}
        self._error: Optional[str] = None
        self._lock = threading.Lock()
        self._stop = threading.Event()
        self._generation = 0

    def start(self) -> None:
        try:
            import itchat  # type: ignore
        except ImportError:
            self._status = "bridge_unavailable"
            self._error = (
                "itchat-uos not installed. Rebuild with compose profile `real` "
                "(INSTALL_REAL=1) or: pip install -r requirements-real.txt"
            )
            logger.warning(self._error)
            return

        self._itchat = itchat
        self._start_login_thread()

    def stop(self) -> None:
        self._stop.set()
        if self._itchat is not None:
            try:
                self._itchat.logout()
            except Exception:  # noqa: BLE001
                pass

    def restart_login(self) -> dict:
        """Force a new QR / login attempt (also used when QR expires)."""
        if self._itchat is None:
            try:
                import itchat  # type: ignore

                self._itchat = itchat
            except ImportError:
                self._status = "bridge_unavailable"
                self._error = (
                    "itchat-uos not installed. Rebuild with compose profile `real`."
                )
                return self.login_status()

        try:
            self._itchat.logout()
        except Exception:  # noqa: BLE001
            pass

        with self._lock:
            self._status = "starting"
            self._qr_data_url = None
            self._error = None
            self._user_name = None

        self._start_login_thread()
        return self.login_status()

    def seed_watched(self, chat_ids: list[str]) -> None:
        with self._lock:
            self._watched = {c for c in chat_ids if c}
            self._watched.add("filehelper")
            for cid, chat in self._chats.items():
                chat.watched = cid in self._watched

    def login_status(self) -> dict:
        with self._lock:
            return {
                "status": self._status,
                "qr_data_url": self._qr_data_url,
                "user_name": self._user_name,
                "mode": "real",
                "bridge": "itchat-uos",
                "error": self._error,
            }

    def list_chats(self) -> list[Chat]:
        with self._lock:
            return list(self._chats.values())

    def set_watched(self, chat_id: str, watched: bool) -> None:
        with self._lock:
            if watched:
                self._watched.add(chat_id)
            else:
                self._watched.discard(chat_id)
            if chat_id in self._chats:
                self._chats[chat_id].watched = watched

    def send(self, chat_id: str, text: str) -> None:
        if self._itchat is None or self._status != "logged_in":
            raise RuntimeError("WeChat bridge not logged in")
        to = (
            "filehelper"
            if chat_id in FILEHELPER_IDS or chat_id == "filehelper"
            else chat_id
        )
        self._itchat.send(text, toUserName=to)

    def _start_login_thread(self) -> None:
        self._stop.clear()
        self._generation += 1
        gen = self._generation
        self._thread = threading.Thread(
            target=self._run_itchat, args=(gen,), daemon=True, name=f"itchat-{gen}"
        )
        self._thread.start()

    def _run_itchat(self, generation: int) -> None:
        assert self._itchat is not None
        hot_reload = str(self.session_dir / "itchat.pkl")

        def qr_callback(uuid_str, status, qrcode_bytes):  # noqa: ANN001
            if generation != self._generation:
                return
            # itchat status: 0 waiting, 201 scanned, 200 confirmed, 408 timeout
            status_s = str(status)
            with self._lock:
                if status_s in {"408", "expired"}:
                    self._status = "expired"
                    self._error = "QR code expired — tap Refresh QR"
                    return
                if qrcode_bytes:
                    b64 = base64.b64encode(qrcode_bytes).decode("ascii")
                    self._status = "qr"
                    self._qr_data_url = f"data:image/png;base64,{b64}"
                    self._error = None

        def login_callback():
            if generation != self._generation:
                return
            with self._lock:
                self._status = "logged_in"
                self._qr_data_url = None
                self._error = None
                try:
                    me = self._itchat.search_friends()
                    self._user_name = getattr(me, "NickName", None) or "wechat-user"
                except Exception:  # noqa: BLE001
                    self._user_name = "wechat-user"
            self._refresh_chats()

        @self._itchat.msg_register(
            self._itchat.content.TEXT, isFriendChat=True, isGroupChat=True
        )
        def on_text(msg):  # noqa: ANN001
            if generation != self._generation:
                return
            self._handle_msg(msg)

        try:
            self._itchat.auto_login(
                hotReload=True,
                statusStorageDir=hot_reload,
                enableCmdQR=False,
                qrCallback=qr_callback,
                loginCallback=login_callback,
            )
            if generation != self._generation or self._stop.is_set():
                return
            with self._lock:
                self._status = "logged_in"
                self._error = None
            self._refresh_chats()
            self._itchat.run(blockThread=True)
        except Exception as exc:  # noqa: BLE001
            if generation != self._generation:
                return
            logger.exception("itchat failed")
            with self._lock:
                self._status = "error"
                self._error = str(exc)

    def _refresh_chats(self) -> None:
        if self._itchat is None:
            return
        chats: dict[str, Chat] = {}
        try:
            for f in self._itchat.get_friends(update=True) or []:
                uid = f.get("UserName") or ""
                if not uid:
                    continue
                chats[uid] = Chat(
                    id=uid,
                    name=f.get("RemarkName") or f.get("NickName") or uid,
                    is_group=False,
                    watched=uid in self._watched,
                )
            for g in self._itchat.get_chatrooms(update=True) or []:
                uid = g.get("UserName") or ""
                if not uid:
                    continue
                chats[uid] = Chat(
                    id=uid,
                    name=g.get("NickName") or uid,
                    is_group=True,
                    watched=uid in self._watched,
                )
            chats["filehelper"] = Chat(
                id="filehelper",
                name="File Transfer",
                is_group=False,
                watched=True,
            )
            self._watched.add("filehelper")
        except Exception as exc:  # noqa: BLE001
            logger.warning("refresh chats failed: %s", exc)
        with self._lock:
            self._chats = chats

    def _handle_msg(self, msg: dict) -> None:
        text = msg.get("Text") or ""
        if not text:
            return
        chat_id = msg.get("FromUserName") or ""
        is_group = bool(msg.get("IsAt") is not None and "@@" in chat_id) or chat_id.startswith(
            "@@"
        )
        is_ft = chat_id in FILEHELPER_IDS or chat_id == "filehelper"
        if msg.get("ToUserName") in FILEHELPER_IDS:
            is_ft = True
            chat_id = "filehelper"
        with self._lock:
            watched = chat_id in self._watched or is_ft
            name = self._chats.get(chat_id).name if chat_id in self._chats else chat_id
        if not watched:
            return
        incoming = IncomingMessage(
            id=msg.get("MsgId") or f"wx-{uuid.uuid4().hex}",
            chat_id="filehelper" if is_ft else chat_id,
            chat_name="File Transfer" if is_ft else name,
            is_group=is_group and not is_ft,
            sender=msg.get("ActualNickName") or msg.get("FromUserName") or "unknown",
            text=text,
            timestamp=datetime.now(timezone.utc).isoformat(),
            is_file_transfer=is_ft,
        )
        self.emit(incoming)


def build_adapter(mode: str, session_dir: str) -> ChatSourceAdapter:
    mode = (mode or "mock").lower()
    if mode == "real":
        return WeChatBridgeAdapter(session_dir)
    from .mock_adapter import MockChatSource

    return MockChatSource()
