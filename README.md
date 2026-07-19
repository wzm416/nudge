# Nudge

Docker-first agent that watches selected WeChat chats for remember-intents, writes Google Calendar (and optional Apple via EventKit helper), and takes feedback in **文件传输助手 (File Transfer)**.

Stack: **Rust agent** + **Python ChatSource** sidecar + SQLite memory.

## Quick start (mock)

```bash
cp .env.example .env
# optional: set OPENAI_API_KEY or other providers

docker compose up --build -d
```

Requires Docker Desktop / Docker Engine. If Docker is not installed, use the local-dev section below.

### Dogfood (real WeChat + Google + LLM)

See **[`docs/dogfood.md`](docs/dogfood.md)** for the full checklist. Short version:

```bash
# In .env: OPENAI_API_KEY, GOOGLE_CLIENT_*, CHATSOURCE_MODE=real, CHATSOURCE_INSTALL_REAL=1
CHATSOURCE_MODE=real CHATSOURCE_INSTALL_REAL=1 docker compose up --build -d
```

Then open Setup, scan QR, pick chats, Connect Google.

### Web UI

| Surface | URL | Purpose |
|---|---|---|
| **Setup** | http://localhost:8080/ or `/setup` | Linear onboarding: WeChat QR → select chats → Google |
| **Admin** | http://localhost:8080/admin | Ops: agent pause, ChatSource health, providers, sinks, activity |

Day-to-day feedback stays in **文件传输助手 (File Transfer)** — not the web UI.

- Default ChatSource mode is **`mock`** (no real WeChat). After ChatSource starts, mock “login” completes in a few seconds and sample chats appear.
- Inject a demo message:

```bash
curl -s http://localhost:8090/simulate -H 'content-type: application/json' \
  -d '{"chat_id":"chat_alex","text":"remember Thursday afternoon demo"}'
```

Reply in File Transfer (mock):

```bash
curl -s http://localhost:8090/simulate -H 'content-type: application/json' \
  -d '{"chat_id":"filehelper","text":"1","is_file_transfer":true}'
```

Optional local LLM: `docker compose --profile llm up`

## Local dev (no Docker)

Docker is preferred but not required on this machine if the daemon is unavailable:

```bash
# terminal 1 — ChatSource
cd chatsource && python3 -m venv .venv && source .venv/bin/activate
pip install -r requirements.txt
CHATSOURCE_MODE=mock CHATSOURCE_AGENT_URL=http://127.0.0.1:8080 \
  uvicorn app.main:app --host 127.0.0.1 --port 8090

# terminal 2 — agent
cd agent
export NUDGE_DB_PATH=../data/nudge.db
export NUDGE_CHATSOURCE_URL=http://127.0.0.1:8090
export NUDGE_STATIC_DIR=./static
cargo run
```

## Layout

```
agent/           Rust HTTP API, ModelProvider, smart loop, sinks, web UI
chatsource/      Python ChatSource (mock | itchat-uos adapter)
helpers/eventkit Optional Mac helper protocol + stub
docs/            Design spec, backup/migrate, WeChat risk notes
```

## Docs

- Dogfood runbook: [`docs/dogfood.md`](docs/dogfood.md)
- Design: [`docs/superpowers/specs/2026-07-18-nudge-design.md`](docs/superpowers/specs/2026-07-18-nudge-design.md)
- Backup/migrate: [`docs/migrate-backup.md`](docs/migrate-backup.md)
- WeChat risk: [`docs/wechat-risk.md`](docs/wechat-risk.md)
- ChatSource bridge: [`chatsource/README.md`](chatsource/README.md)
