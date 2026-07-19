# WeChat ToS & ban risk notes

Nudge’s ChatSource uses an **unofficial** personal WeChat bridge (default mock; optional `itchat-uos` for real). This is **not** an official Tencent API.

## Risks

- **Terms of Service:** Automating personal WeChat login/message access typically violates WeChat ToS.
- **Account action:** Accounts can be challenged, temporarily limited, or banned. Risk is higher with aggressive polling, multi-device weirdness, or sudden volume spikes.
- **Breakage:** Web/protocol bridges break without notice when Tencent changes the protocol. Expect maintenance.
- **Data exposure:** Message text is forwarded to your configured LLM provider unless you use local Ollama.

## Mitigations in Nudge v1

- Isolate all WeChat I/O behind the Python `ChatSource` adapter (swappable).
- Watch **selected chats only**; ignore everything else.
- Persist session on a volume to avoid frequent QR re-logins.
- Pause switch stops classification/sink writes without tearing down the session.
- Prefer mock mode for development; enable `CHATSOURCE_MODE=real` only on accounts you accept risk for.

## Recommendations

- Use a secondary WeChat account for experimentation when possible.
- Do not run high-frequency synthetic traffic against real WeChat.
- Keep backups of SQLite memory separately from the WeChat session.
- Plan a future path to an official channel (e.g. 企业微信 bot) as an alternate `FeedbackChannel` / ChatSource.

This software is provided as-is; you are responsible for compliance with local law and platform terms.
