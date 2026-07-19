async function j(url, opts) {
  const res = await fetch(url, {
    headers: { "Content-Type": "application/json" },
    ...opts,
  });
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

function pill(text, cls) {
  return `<span class="pill ${cls || ""}">${text}</span>`;
}

async function refreshStatus() {
  const s = await j("/api/status");
  const el = document.getElementById("status-pills");
  const csOk = s.chatsource && s.chatsource.ok;
  el.innerHTML =
    pill(s.paused ? "Paused" : "Agent running", s.paused ? "warn" : "ok") +
    pill(csOk ? "ChatSource up" : "ChatSource down", csOk ? "ok" : "warn") +
    pill(
      s.sinks?.google_connected ? "Google on" : "Google off",
      s.sinks?.google_connected ? "ok" : "warn"
    ) +
    pill(
      s.sinks?.eventkit_available ? "Apple helper on" : "Apple helper off",
      s.sinks?.eventkit_available ? "ok" : "warn"
    );
  document.getElementById("btn-pause").textContent = s.paused
    ? "Resume agent"
    : "Pause agent";
  document.getElementById("btn-pause").dataset.paused = s.paused ? "1" : "0";
  document.getElementById("providers").textContent = JSON.stringify(
    { providers: s.providers },
    null,
    2
  );
  document.getElementById("sinks").textContent = JSON.stringify(s.sinks, null, 2);
}

async function refreshWechat() {
  try {
    const w = await j("/api/wechat/status");
    const box = document.getElementById("qr-box");
    const label = document.getElementById("login-label");
    if (w.status === "logged_in") {
      box.textContent = "Connected";
      label.textContent = w.user_name || "WeChat session active";
    } else if (w.qr_data_url) {
      box.innerHTML = `<img alt="WeChat QR" src="${w.qr_data_url}" />`;
      label.textContent = "Scan with WeChat";
    } else {
      box.textContent = w.status || "waiting";
      label.textContent = w.error || "";
    }
  } catch (e) {
    document.getElementById("qr-box").textContent = "ChatSource unreachable";
    document.getElementById("login-label").textContent = String(e);
  }
}

async function refreshChats() {
  const chats = await j("/api/chats");
  const root = document.getElementById("chats");
  if (!chats.length) {
    root.innerHTML = `<p class="muted">No chats yet. In mock mode, sample chats appear after ChatSource starts.</p>`;
    return;
  }
  root.innerHTML = chats
    .map(
      (c) => `
      <div class="chat-row">
        <div>
          <strong>${escapeHtml(c.name)}</strong>
          <div class="muted">${c.is_group ? "Group" : "Direct"}</div>
        </div>
        <label>
          <input type="checkbox" data-id="${escapeHtml(c.id)}" ${c.watched ? "checked" : ""} />
          Watch
        </label>
      </div>`
    )
    .join("");
  root.querySelectorAll("input[type=checkbox]").forEach((input) => {
    input.addEventListener("change", async () => {
      await j(`/api/chats/${encodeURIComponent(input.dataset.id)}/watch`, {
        method: "POST",
        body: JSON.stringify({ watched: input.checked }),
      });
      await refreshActivity();
    });
  });
}

async function refreshActivity() {
  const items = await j("/api/activity");
  const root = document.getElementById("activity");
  root.innerHTML = items
    .map(
      (a) => `
      <div class="act-row">
        <div>
          <strong>${escapeHtml(a.kind)}</strong>
          <div>${escapeHtml(a.summary)}</div>
          ${a.detail ? `<div class="muted">${escapeHtml(a.detail)}</div>` : ""}
        </div>
        <div class="muted">${escapeHtml(a.created_at || "")}</div>
      </div>`
    )
    .join("");
}

function escapeHtml(s) {
  return String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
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

async function refreshAll() {
  await Promise.all([refreshStatus(), refreshWechat(), refreshChats(), refreshActivity()]);
}

refreshAll();
setInterval(refreshAll, 5000);
