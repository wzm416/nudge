# Nudge ChatSource (Python sidecar)

Isolates unofficial WeChat access behind a stable HTTP API consumed by the Rust agent.

**Python:** 3.10–3.12 recommended locally (3.14 may fail to build `pydantic-core`). Docker image uses 3.12.

## Bridge choice (v1)

| Mode | Env | Behavior |
|---|---|---|
| `mock` (default) | `CHATSOURCE_MODE=mock` | In-process mock: QR placeholder, sample chats, simulated messages, File Transfer send log |
| `real` | `CHATSOURCE_MODE=real` | Thin adapter targeting **[itchat-uos](https://github.com/why2lyj/itchat-uos)** (web WeChat protocol fork) |

**Why itchat-uos:** One of the few web-WeChat options runnable in Linux Docker. Ecosystem is unstable; adapter is thin so it can be swapped later.

**Risk:** Unofficial WeChat access violates WeChat ToS. See `docs/wechat-risk.md` and `docs/dogfood.md`.

### Enabling real mode (Docker)

```bash
CHATSOURCE_MODE=real CHATSOURCE_INSTALL_REAL=1 docker compose up --build -d
```

`CHATSOURCE_INSTALL_REAL=1` builds the image with `requirements-real.txt` (includes `itchat-uos`).

### Enabling real mode (local)

```bash
pip install -r requirements-real.txt
export CHATSOURCE_MODE=real
uvicorn app.main:app --host 127.0.0.1 --port 8090
```

If `itchat` cannot be imported, the sidecar stays up and reports `status=bridge_unavailable`.

## HTTP API

- `GET /health`
- `GET /login/status` → `{ status, qr_data_url?, user_name?, mode, bridge?, error? }`
- `POST /login/refresh` → new QR / login attempt
- `POST /watched/seed` `{ chat_ids: [...] }` → rehydrate watches from agent
- `GET /chats` → `[{ id, name, is_group, watched }]`
- `POST /chats/{id}/watch` `{ watched: bool }`
- `POST /send` `{ chat_id, text }` — use `filehelper` for 文件传输助手
- `POST /simulate` (mock only) — inject a watched-chat message for demos
- Background: forwards new watched messages to `{CHATSOURCE_AGENT_URL}/api/ingest`
