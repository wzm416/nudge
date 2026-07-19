# Optional EventKit helper (Mac host)

Apple Reminders / Calendar cannot run inside Linux Docker. When you want Apple sinks, run a small helper on a Mac that exposes the HTTP protocol below. The Rust agent probes `NUDGE_EVENTKIT_URL/health` and **skips cleanly** when absent.

## Protocol

| Method | Path | Body / response |
|---|---|---|
| GET | `/health` | `{ "ok": true }` |
| POST | `/v1/create` | `{ "kind": "calendar"\|"reminder", "title": "...", "datetime_iso": "...\|null", "notes": "..." }` → `{ "id": "..." }` |

Default URL from compose: `http://host.docker.internal:8787`

## Stub server (no EventKit entitlements)

For protocol testing without Apple frameworks:

```bash
python3 stub_server.py
```

A production helper would be a tiny Swift CLI using EventKit with Calendar/Reminders entitlements. This repo ships the protocol + Python stub only in v1.
