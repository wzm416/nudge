# Nudge dogfood runbook (real WeChat + LLM + Google)

Use this after the mock demo works. Goal: scan WeChat once, watch chats, get a real calendar reminder, reply in File Transfer.

## Risks first

Real mode uses an **unofficial** WeChat bridge. Read [`wechat-risk.md`](./wechat-risk.md). Prefer a secondary account if possible.

## 1. Fill `.env`

```bash
cp -n .env.example .env
```

Set at least:

| Variable | Purpose |
|---|---|
| `OPENAI_API_KEY` and/or `FIREWORKS_API_KEY` | Real remember-intent classify |
| `FIREWORKS_MODEL` | Fireworks model id (e.g. `accounts/fireworks/models/llama-v3p3-70b-instruct`) |
| `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` | Calendar writes |
| `GOOGLE_REDIRECT_URI` | Must match Cloud Console exactly (default `http://localhost:8080/api/google/callback`) |
| `NUDGE_TIMEZONE` | e.g. `America/Los_Angeles` |
| `CHATSOURCE_MODE=real` | Enable WeChat bridge |
| `CHATSOURCE_INSTALL_REAL=1` | Install `itchat-uos` in the ChatSource image |

Optional: `docker compose --profile llm up` + Ollama instead of cloud keys.

## 2. Google Cloud Console checklist

1. Create (or pick) a project.
2. Enable **Google Calendar API**.
3. Configure OAuth consent screen (External + test users if in Testing).
4. Create **OAuth client ID** → Application type **Web application**.
5. Add Authorized redirect URI: `http://localhost:8080/api/google/callback` (or your `GOOGLE_REDIRECT_URI`).
6. Copy Client ID + Secret into `.env`.

## 3. Start real mode

```bash
# Rebuild so ChatSource image includes itchat-uos
CHATSOURCE_MODE=real CHATSOURCE_INSTALL_REAL=1 docker compose up --build -d
```

Open **Setup**: http://localhost:8080/

1. Scan QR (use **Refresh QR** if it expires).
2. Toggle chats to watch (File Transfer stays watched for feedback).
3. **Connect Google Calendar**.
4. Confirm Admin → providers show your LLM (not only heuristic): http://localhost:8080/admin

## 4. End-to-end check

1. In a **watched** chat, send something like: `记得周五下午交材料` / `don't forget Friday 3pm demo`.
2. Nudge messages **文件传输助手** with create/ask prompt.
3. Reply `1` to confirm (or `2` / `3` per prompt).
4. Check Google Calendar + Admin → proposals/activity.

## 5. Troubleshooting

| Symptom | Fix |
|---|---|
| `bridge_unavailable` | Rebuild with `CHATSOURCE_INSTALL_REAL=1` |
| QR stuck / expired | **Refresh QR** on Setup |
| Google button disabled | Set client id/secret, restart agent |
| OAuth redirect mismatch | Exact URI match in Cloud Console |
| Only heuristic / weak parse | Set `OPENAI_API_KEY` (or other) and restart |
| Watches empty after restart | Setup auto-calls sync; or reopen Setup after login |

## Mock vs real

| | Mock | Real |
|---|---|---|
| Start | `docker compose up --build -d` | `CHATSOURCE_MODE=real CHATSOURCE_INSTALL_REAL=1 docker compose up --build -d` |
| Demo inject | `POST /simulate` on :8090 | Use real WeChat messages |
| Ban risk | None | Yes — see wechat-risk.md |
