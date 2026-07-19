# Nudge ChatSource (Python sidecar)

Isolates unofficial WeChat access behind a stable HTTP API consumed by the Rust agent.

**Python:** 3.10–3.12 recommended locally (3.14 may fail to build `pydantic-core`). Docker image uses 3.12.

## Bridge choice (v1)

| Mode | Env | Behavior |
|---|---|---|
| `mock` (default) | `CHATSOURCE_MODE=mock` | In-process mock: QR placeholder, sample chats, simulated messages, File Transfer send log |
| `real` | `CHATSOURCE_MODE=real` | Thin adapter targeting **[itchat-uos](https://github.com/why2lyj/itchat-uos)** (web WeChat protocol fork). Optional dependency — install when enabling real mode |

**Why itchat-uos:** It remains one of the few actively forked web-WeChat options runnable in Linux Docker. The ecosystem is unstable; the adapter is deliberately thin so it can be swapped for Wechaty/wcferry/etc. without changing the agent.

**Risk:** Unofficial WeChat access violates WeChat ToS and can lead to account restrictions. See `docs/wechat-risk.md`.

### Enabling real mode

```bash
pip install itchat-uos
export CHATSOURCE_MODE=real
```

If `itchat` cannot be imported, the sidecar stays up and reports `status=bridge_unavailable` with instructions — agent health is unaffected.

## HTTP API

- `GET /health`
- `GET /login/status` → `{ status, qr_data_url?, user_name? }`
- `GET /chats` → `[{ id, name, is_group, watched }]`
- `POST /chats/{id}/watch` `{ watched: bool }`
- `POST /send` `{ chat_id, text }` — use `filehelper` for 文件传输助手
- `POST /simulate` (mock only) — inject a watched-chat message for demos
- Background: forwards new watched messages to `{CHATSOURCE_AGENT_URL}/api/ingest`
