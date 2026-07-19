"""ChatSource adapter protocol — keep WeChat bridge replaceable."""

from __future__ import annotations

from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from typing import Callable, Optional


@dataclass
class Chat:
    id: str
    name: str
    is_group: bool
    watched: bool = False


@dataclass
class IncomingMessage:
    id: str
    chat_id: str
    chat_name: str
    is_group: bool
    sender: str
    text: str
    timestamp: str
    is_file_transfer: bool = False


MessageHandler = Callable[[IncomingMessage], None]


class ChatSourceAdapter(ABC):
    @abstractmethod
    def start(self) -> None: ...

    @abstractmethod
    def stop(self) -> None: ...

    @abstractmethod
    def login_status(self) -> dict: ...

    @abstractmethod
    def list_chats(self) -> list[Chat]: ...

    @abstractmethod
    def set_watched(self, chat_id: str, watched: bool) -> None: ...

    @abstractmethod
    def send(self, chat_id: str, text: str) -> None: ...

    def on_message(self, handler: MessageHandler) -> None:
        self._handler = handler

    def emit(self, msg: IncomingMessage) -> None:
        handler = getattr(self, "_handler", None)
        if handler:
            handler(msg)


@dataclass
class AdapterState:
    watched: set[str] = field(default_factory=set)
    sent_log: list[dict] = field(default_factory=list)
