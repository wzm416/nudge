# Backup & migrate (Nudge v1)

## What to back up

| Path / volume | Contents |
|---|---|
| Docker volume `nudge-data` (`NUDGE_DB_PATH`, default `/data/nudge.db`) | SQLite memory: chats, messages, proposals, feedback, examples, prefs, Google tokens, audit log |
| Docker volume `chatsource-session` | Unofficial WeChat session (re-scan QR if lost) |
| `.env` (not in git) | API keys and OAuth client secrets |

## Backup (compose)

```bash
# Stop writes briefly for a consistent copy
docker compose stop agent

# Copy SQLite out of the volume (example)
docker run --rm -v nudge_nudge-data:/data -v "$PWD/backup:/backup" alpine \
  cp /data/nudge.db /backup/nudge-$(date +%Y%m%d).db

docker compose start agent
```

Also copy `chatsource-session` the same way if you want to avoid re-login.

## Migrate Mac → NAS/VPS

1. Install Docker Compose on the target host.
2. Copy this repo + `.env`.
3. Restore `nudge.db` into the new `nudge-data` volume (or bind-mount `./data`).
4. Optionally restore ChatSource session volume; otherwise scan QR again.
5. `docker compose up -d --build`
6. Re-connect Google OAuth if redirect URI host changed.
7. EventKit helper stays on a Mac if Apple sinks are still desired (`NUDGE_EVENTKIT_URL`).

## Local (non-Docker) data dir

Default: `./data/nudge.db` relative to the agent process. Copy that file for backups.
