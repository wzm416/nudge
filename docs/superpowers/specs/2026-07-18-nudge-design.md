# Nudge — Design Spec (v1)

**Date:** 2026-07-18  
**Status:** Approved for implementation  
**Product name:** Nudge  
**Repo path:** `~/code/nudge`

## 1. Problem

People make commitments and �remember to�� requests inside WeChat groups and DMs. Those asks are easy to miss. Nudge watches selected chats, uses an LLM to detect remember-intents, and creates calendar/reminder items�with a feedback loop so the agent improves for that user.

## 2. Goals (v1)

- One-time WeChat sign-in; daily chat stays in the **official WeChat app**.
- Listen to **user-selected** groups and DMs only.
- **Single skill:** remember / remind / don't-forget → reminder or calendar event.
- **Smart mode:** auto-create when high confidence; ask when ambiguous; skip when low.
- **In-WeChat feedback** via **文件传输助手 (File Transfer)**.
- **Local memory** on the host so useful/not-useful and �why miss� shape future behavior.
- **Docker-first** agent for easy migration (Mac → NAS/VPS).
- **Pluggable LLM providers** (OpenAI default, OpenAI-compatible OSS hosts, Anthropic, Ollama).
- Calendars: **Google** always (when connected); **Apple Reminders/Calendar** when optional EventKit helper is running.

## 3. Non-goals (v1)

- iPhone app or Mac GUI app.
- Embedding WeChat UI inside Nudge.
- Official WeChat ???? bot (deferred; File Transfer first).
- Sign in with Apple as a reminder transport (not possible for iCloud Reminders).
- iCloud CalDAV.
- Extra skills beyond remember→reminder (extensible later).
- Running Apple Intelligence inside Linux Docker.

## 4. Constraints & risks

- Personal WeChat has **no official listen API**. v1 uses an **unofficial ChatSource** bridge (ToS / ban / breakage risk). Isolate behind a `ChatSource` interface.
- Unofficial bridges are typically **Python/Node**, not Rust → Python sidecar.
- Apple EventKit cannot run in Linux Docker → optional **host-side** helper only.
- Chat content is sent to the configured cloud LLM unless using Ollama/local.

## 5. Architecture

```text
Official WeChat (phone/desktop)
        ?
        ?
Python ChatSource sidecar (Docker) � QR login, watch filter, send to File Transfer
        ? messages / send API
        ?
Rust agent server (Docker) � policy, ModelProvider, SQLite memory, sinks, web UI
        ?
        ??? Google Calendar API
        ??? optional Mac EventKit helper (host, not Docker)
        ??? Web UI (setup: QR, watched chats, providers, Google OAuth, pause)
```

### 5.1 Components

| Component | Tech | Responsibility |
|---|---|---|
| ChatSource sidecar | Python | Unofficial WeChat session; list chats; stream messages; send File Transfer prompts/replies |
| Agent server | Rust | Ingest, classify, smart-mode, memory, sinks, HTTP API, static web UI |
| ModelProvider | Rust | OpenAI / OpenAI-compatible / Anthropic / Ollama; ordered fallbacks |
| Local memory | SQLite volume | Preferences, examples, event audit |
| ReminderSink | Rust | Google Calendar; Apple via helper RPC when present |
| EventKit helper | Swift/CLI on Mac host | Optional Apple Reminders/Calendar writes |
| Web UI | Served by Rust | Setup & ops; Activity as backup mirror |

### 5.2 Deployment

- Default: `docker compose` on Mac (agent + chatsource + volumes; optional `ollama` service).
- Same compose migrates to NAS/VPS.
- EventKit helper stays on a Mac and points at the agent URL when Apple sinks are desired.

## 6. Core flows

### 6.1 Setup (once)

1. Start compose; open web UI.
2. Scan WeChat QR (ChatSource); session persisted on volume.
3. Select watched chats.
4. Configure ModelProvider (keys / base URLs / fallback order).
5. Connect Google Calendar (optional but recommended).
6. Optionally start EventKit helper on Mac.

### 6.2 Listen ? decide ? act

1. Message arrives in a watched chat.
2. Agent loads memory (prefer/suppress/must-catch) + recent context.
3. ModelProvider returns structured proposal: intent, title, datetime?, sink choice, confidence, rationale, source ids.
4. Route:
   - **High + not suppressed** ? write sinks ? File Transfer �created� prompt.
   - **Medium / ambiguous** ? File Transfer �create?� prompt; wait for reply.
   - **Low / suppressed** ? skip; log miss candidate (no spam unless user asks).

### 6.3 Feedback via File Transfer (primary UX)

Agent **sends** to ??????; user **replies** in that chat.

| Situation | Outbound prompt | User reply |
|---|---|---|
| Auto-created | Created reminder summary + source snippet | `1` useful � `2` not useful � `3` edit |
| Needs approval | Proposed reminder + suggested time | `1` confirm � `2` change time � `3` skip |
| After `2` (edit) | Ask for new time/title | Natural language time/title |
| Miss recovery | (user-initiated) | `why miss: <paste or describe>` or `?????�` |

Effects on memory:

- Useful ? strengthen pattern (chat, phrasing, type).
- Not useful ? suppress similar.
- Confirm / edited confirm ? positive example.
- Skip/dismiss ? soft suppress.
- Why miss ? **must-catch** example; bias toward create next time.

Web Activity mirrors the same events for debugging; not required for daily use.

### 6.4 Sink selection

- Clear datetime ? Calendar event (Google if connected; Apple Calendar if helper up).
- Open-ended task ? Apple Reminders if helper up; else Google timed reminder/event or in-app history entry + File Transfer note that Apple was unavailable.
- If Google connected, **also** write Google when creating calendar-class items (dual-write).

## 7. ModelProvider

Config-driven primary + fallback list:

1. OpenAI (default primary)
2. OpenAI-compatible (DeepSeek, Groq, Together, vLLM, etc. via base URL + key + model)
3. Anthropic (optional)
4. Ollama (local/OSS; compose service or host.docker.internal)
5. Apple Intelligence � **stub only** in v1 (future Apple-side helper; not in Linux Docker)

All providers must return the same structured JSON schema for remember-intent proposals.

## 8. Data (SQLite)

- `chats` � watched flags, display names
- `messages` � ingested ids (dedupe), minimal metadata; retention policy TBD (default: keep enough for audit/context window)
- `proposals` � status: proposed | created | skipped | dismissed
- `feedback` � useful / not_useful / confirm / edit / why_miss
- `examples` � few-shot memory rows derived from feedback
- `preferences` � global + per-chat rules
- `sink_accounts` � Google tokens; Apple helper presence
- `provider_config` � encrypted-at-rest secrets via env/volume in v1

## 9. Web UI (setup/ops only)

- WeChat login status + QR
- Watched chat toggles
- Pause agent
- Provider config + fallback order
- Google connect
- Apple helper status
- Activity mirror (optional)

## 10. Extensibility

- New skills = new intent handlers behind the same agent loop.
- New hosts = same Docker images.
- Future feedback bots (????) = alternate `FeedbackChannel` implementation; File Transfer remains v1.

## 11. Milestones

1. Compose skeleton: Rust health API, web shell, SQLite volume.
2. ChatSource sidecar: QR login, watch list, message ingest, send to File Transfer.
3. ModelProvider: OpenAI + OpenAI-compatible + Ollama; remember-intent ? proposal.
4. Sinks: Google Calendar + in-app history; EventKit helper stub/optional.
5. Smart mode + File Transfer feedback protocol + local memory.
6. Hardening: pause, dedupe, audit log, backup/migrate docs, risk notes for unofficial WeChat.

## 12. Open follow-ups (non-blocking)

- Exact unofficial bridge library selection at implementation time (fast-moving ecosystem).
- Message retention / PII redaction defaults.

## 13. Experience mock

Interactive mock: Cursor canvas `nudge-experience-mock.canvas.tsx` (File Transfer feedback on screen 3).
