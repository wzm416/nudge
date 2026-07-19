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

    def start(self) -> None:
        try:
            import itchat  # type: ignore
        except ImportError:
            self._status = "bridge_unavailable"
            self._error = (
                "itchat-uos not installed. pip install itchat-uos "
                "or set CHATSOURCE_MODE=mock"
            )
            logger.warning(self._error)
            return

        self._itchat = itchat
        self._thread = threading.Thread(target=self._run_itchat, daemon=True)
        self._thread.start()

    def stop(self) -> None:
        if self._itchat is not None:
            try:
                self._itchat.logout()
            except Exception:  # noqa: BLE001
                pass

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
        to = "filehelper" if chat_id in FILEHELPER_IDS or chat_id == "filehelper" else chat_id
        self._itchat.send(text, toUserName=to)

    def _run_itchat(self) -> None:
        assert self._itchat is not None
        hot_reload = str(self.session_dir / "itchat.pkl")

        def qr_callback(uuid_str, status, qrcode_bytes):  # noqa: ANN001
            if qrcode_bytes:
                b64 = base64.b64encode(qrcode_bytes).decode("ascii")
                with self._lock:
                    self._status = "qr"
                    self._qr_data_url = f"data:image/png;base64,{b64}"

        def login_callback():
            with self._lock:
                self._status = "logged_in"
                self._qr_data_url = None
                try:
                    me = self._itchat.search_friends()
                    self._user_name = getattr(me, "NickName", None) or "wechat-user"
                except Exception:  # noqa: BLE001
                    self._user_name = "wechat-user"
            self._refresh_chats()

        @self._itchat.msg_register(self._itchat.content.TEXT, isFriendChat=True, isGroupChat=True)
        def on_text(msg):  # noqa: ANN001
            self._handle_msg(msg)

        try:
            self._itchat.auto_login(
                hotReload=True,
                statusStorageDir=hot_reload,
                enableCmdQR=False,
                qrCallback=qr_callback,
                loginCallback=login_callback,
            )
            with self._lock:
                self._status = "logged_in"
            self._refresh_chats()
            self._itchat.run(blockThread=True)
        except Exception as exc:  # noqa: BLE001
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
        is_group = bool(msg.get("IsAt") is not None and "@@" in chat_id) or chat_id.startswith("@@")
        is_ft = chat_id in FILEHELPER_IDS or chat_id == "filehelper"
        # Messages from self to filehelper may appear differently; also treat ToUserName.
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
