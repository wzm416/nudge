async function refreshStatus() {
  const s = await j("/api/status");
  const strip = document.getElementById("status-strip");
  const csOk = !!(s.chatsource && s.chatsource.ok);
  const mode = s.chatsource?.mode || s.wechat?.mode || "unknown";
  const wechat = s.wechat?.status || "unknown";
  const googleOn = !!s.sinks?.google_connected;
  const appleOn = !!s.sinks?.eventkit_available;

  strip.innerHTML =
    pill(s.paused ? "Agent paused" : "Agent running", s.paused ? "warn" : "ok") +
    pill(csOk ? `ChatSource ${mode}` : "ChatSource down", csOk ? "ok" : "warn") +
    pill(`WeChat ${wechat}`, wechat === "logged_in" ? "ok" : "warn") +
    pill(googleOn ? "Google linked" : "Google off", googleOn ? "ok" : "warn") +
    pill(appleOn ? "EventKit up" : "EventKit down", appleOn ? "ok" : "warn") +
    pill(
      s.providers?.primary
        ? `LLM ${s.providers.primary}`
        : "LLM heuristic only",
      s.providers?.primary ? "ok" : "warn"
    );

  const pauseBtn = document.getElementById("btn-pause");
  pauseBtn.textContent = s.paused ? "Resume agent" : "Pause agent";
  pauseBtn.dataset.paused = s.paused ? "1" : "0";

  document.getElementById("agent-kv").innerHTML = `
    <div><dt>State</dt><dd>${s.paused ? "Paused" : "Running"}</dd></div>
    <div><dt>Watched chats</dt><dd>${s.watched_count ?? 0} / ${s.chat_count ?? 0}</dd></div>
    <div><dt>Primary LLM</dt><dd>${escapeHtml(s.providers?.primary || "heuristic")}</dd></div>
    <div><dt>Fallbacks</dt><dd>${escapeHtml(
      (s.providers?.fallbacks || []).join(", ") || "none"
    )}</dd></div>
  `;

  document.getElementById("chatsource-kv").innerHTML = `
    <div><dt>Health</dt><dd>${csOk ? "ok" : "down"}</dd></div>
    <div><dt>Mode</dt><dd>${escapeHtml(mode)}</dd></div>
    <div><dt>Session</dt><dd>${escapeHtml(wechat)}</dd></div>
    <div><dt>User</dt><dd>${escapeHtml(s.wechat?.user_name || "—")}</dd></div>
    <div><dt>Bridge</dt><dd>${escapeHtml(s.wechat?.bridge || "—")}</dd></div>
  `;

  const providers = s.providers?.configured || [];
  document.getElementById("providers").innerHTML = providers
    .map((p) => {
      const tone = p.active ? "ok" : p.configured ? "warn" : "";
      const meta = [p.model, p.base_url, p.note].filter(Boolean).join(" · ");
      return `<div class="provider-row">
        <div>
          <strong>${escapeHtml(p.name)}</strong>
          <div class="muted">${escapeHtml(meta || (p.configured ? "configured" : "not configured"))}</div>
        </div>
        ${pill(p.active ? "active" : p.configured ? "standby" : "off", tone)}
      </div>`;
    })
    .join("");

  document.getElementById("sinks-kv").innerHTML = `
    <div><dt>Google</dt><dd>${googleOn ? "linked" : s.google_oauth_configured ? "disconnected" : "not configured"}</dd></div>
    <div><dt>EventKit helper</dt><dd>${appleOn ? "up" : "down"}</dd></div>
    <div><dt>EventKit URL</dt><dd>${escapeHtml(s.sinks?.eventkit_url || "—")}</dd></div>
  `;

  return s;
}

async function refreshWatched() {
  const chats = await j("/api/chats");
  const root = document.getElementById("watched-chats");
  const watched = chats.filter((c) => c.watched);
  if (!watched.length) {
    root.innerHTML = `<p class="muted">No watched chats. Configure them in <a href="/setup">Setup</a>.</p>`;
    return;
  }
  root.innerHTML = watched
    .map(
      (c) => `<div class="act-row">
        <div>
          <strong>${escapeHtml(c.name)}</strong>
          <div class="muted">${c.is_group ? "Group" : "Direct"} · ${escapeHtml(c.id)}</div>
        </div>
        <div class="muted">${escapeHtml(fmtTime(c.last_activity))}</div>
      </div>`
    )
    .join("");
}

async function refreshProposals() {
  const items = await j("/api/proposals");
  const root = document.getElementById("proposals");
  if (!items.length) {
    root.innerHTML = `<p class="muted">No proposals yet.</p>`;
    return;
  }
  root.innerHTML = items
    .map(
      (p) => `<div class="act-row">
        <div>
          <strong>${escapeHtml(p.status)}</strong>
          <div>${escapeHtml(p.title)}</div>
          <div class="muted">${escapeHtml(p.chat_id)} · conf ${Number(p.confidence).toFixed(2)}</div>
        </div>
        <div class="muted">${escapeHtml(fmtTime(p.created_at))}</div>
      </div>`
    )
    .join("");
}

async function refreshActivity() {
  const items = await j("/api/activity");
  const root = document.getElementById("activity");
  if (!items.length) {
    root.innerHTML = `<p class="muted">No activity yet.</p>`;
    return;
  }
  root.innerHTML = items
    .map(
      (a) => `<div class="act-row">
        <div>
          <strong>${escapeHtml(a.kind)}</strong>
          <div>${escapeHtml(a.summary)}</div>
          ${a.detail ? `<div class="muted">${escapeHtml(a.detail)}</div>` : ""}
        </div>
        <div class="muted">${escapeHtml(fmtTime(a.created_at))}</div>
      </div>`
    )
    .join("");
}

async function refreshAll() {
  await Promise.all([
    refreshStatus(),
    refreshWatched(),
    refreshProposals(),
    refreshActivity(),
  ]);
}

document.getElementById("btn-refresh").addEventListener("click", () => refreshAll());
document.getElementById("btn-pause").addEventListener("click", async (ev) => {
  const paused = ev.target.dataset.paused === "1";
  await j("/api/pause", {
    method: "POST",
    body: JSON.stringify({ paused: !paused }),
  });
  await refreshStatus();
});

refreshAll();
setInterval(refreshAll, 5000);
