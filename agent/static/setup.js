const WECHAT_POLL_MS = 2500;
const FULL_POLL_MS = 8000;

function normalizeWechatStatus(w) {
  const status = (w.status || "").toLowerCase();
  if (status === "logged_in" || status === "connected") return "connected";
  if (status === "expired" || status === "qr_expired") return "expired";
  if (status === "unreachable" || status === "bridge_unavailable" || status === "error") {
    return "error";
  }
  if (w.qr_data_url || status === "qr" || status === "waiting" || status === "starting") {
    return "waiting";
  }
  if (w.error) return "error";
  return status || "waiting";
}

async function refreshWechat() {
  const box = document.getElementById("qr-box");
  const label = document.getElementById("login-label");
  const badge = document.getElementById("wechat-badge");
  const stepChats = document.getElementById("step-chats");

  try {
    const w = await j("/api/wechat/status");
    const state = normalizeWechatStatus(w);
    const mode = w.mode ? ` · ${w.mode}` : "";

    if (state === "connected") {
      box.innerHTML = `<div class="qr-connected"><strong>Connected</strong><span>${escapeHtml(
        w.user_name || "WeChat session active"
      )}</span></div>`;
      label.textContent = `Session ready${mode}. You can select chats below.`;
      setBadge(badge, "Connected", "ok");
      stepChats.classList.remove("locked");
      setBadge(document.getElementById("chats-badge"), "Ready", "ok");
      try {
        await j("/api/chats/sync-watched", { method: "POST", body: "{}" });
      } catch (_) {
        /* best-effort rehydrate */
      }
      await refreshChats();
      return true;
    }

    if (state === "waiting" && w.qr_data_url) {
      box.innerHTML = `<img alt="WeChat QR code" src="${w.qr_data_url}" />`;
      label.textContent = `Scan with WeChat${mode}. Status updates automatically.`;
      setBadge(badge, "Waiting for scan", "warn");
      stepChats.classList.add("locked");
      setBadge(document.getElementById("chats-badge"), "Locked", "");
      return false;
    }

    if (state === "expired") {
      box.innerHTML = `<div class="qr-connected"><strong>QR expired</strong><span>Tap Refresh QR for a new code.</span></div>`;
      label.textContent = w.error || "QR code expired";
      setBadge(badge, "Expired", "warn");
      return false;
    }

    box.innerHTML = `<div class="qr-connected"><strong>${escapeHtml(
      w.status || "Error"
    )}</strong><span>${escapeHtml(w.error || "ChatSource reported an error")}</span></div>`;
    label.textContent = w.error || String(w.status || "error");
    setBadge(badge, "Error", "err");
    return false;
  } catch (e) {
    box.innerHTML = `<div class="qr-connected"><strong>Unreachable</strong><span>ChatSource is not responding</span></div>`;
    label.textContent = String(e.message || e);
    setBadge(badge, "Error", "err");
    return false;
  }
}

async function refreshChats() {
  const root = document.getElementById("chats");
  const hint = document.getElementById("chats-hint");
  const badge = document.getElementById("chats-badge");
  const step = document.getElementById("step-chats");
  if (step.classList.contains("locked")) {
    root.innerHTML = `<p class="muted">Connect WeChat first to load chats.</p>`;
    return;
  }

  try {
    const chats = await j("/api/chats");
    if (!chats.length) {
      root.innerHTML = `<p class="muted">No chats yet. In mock mode, sample chats appear shortly after ChatSource starts.</p>`;
      hint.textContent = "";
      setBadge(badge, "Empty", "warn");
      return;
    }

    const watched = chats.filter((c) => c.watched).length;
    root.innerHTML = chats
      .map(
        (c) => `
      <label class="chat-toggle">
        <div>
          <strong>${escapeHtml(c.name)}</strong>
          <div class="muted">${c.is_group ? "Group" : "Direct"}${
            c.id === "filehelper" ? " · File Transfer" : ""
          }</div>
        </div>
        <span class="toggle">
          <input type="checkbox" data-id="${escapeHtml(c.id)}" ${c.watched ? "checked" : ""} />
          Watch
        </span>
      </label>`
      )
      .join("");

    root.querySelectorAll("input[type=checkbox]").forEach((input) => {
      input.addEventListener("change", async () => {
        input.disabled = true;
        try {
          await j(`/api/chats/${encodeURIComponent(input.dataset.id)}/watch`, {
            method: "POST",
            body: JSON.stringify({ watched: input.checked }),
          });
          await refreshChats();
        } catch (e) {
          input.checked = !input.checked;
          hint.textContent = `Failed to update watch: ${e.message || e}`;
        } finally {
          input.disabled = false;
        }
      });
    });

    hint.textContent = `${watched} of ${chats.length} chats watched`;
    setBadge(badge, `${watched} watching`, "ok");
  } catch (e) {
    root.innerHTML = `<p class="muted">Could not load chats.</p>`;
    hint.textContent = String(e.message || e);
    setBadge(badge, "Error", "err");
  }
}

async function refreshGoogle() {
  const badge = document.getElementById("google-badge");
  const label = document.getElementById("google-label");
  const btn = document.getElementById("btn-google");
  const params = new URLSearchParams(window.location.search);
  const flash = params.get("google");

  try {
    const g = await j("/api/google/status");
    if (flash === "connected") {
      label.textContent = "Google Calendar connected.";
      setBadge(badge, "Connected", "ok");
      btn.textContent = "Reconnect Google Calendar";
      history.replaceState({}, "", "/setup");
      return;
    }
    if (flash === "error") {
      label.textContent = `Google connect failed: ${params.get("message") || "unknown error"}`;
      setBadge(badge, "Error", "err");
      history.replaceState({}, "", "/setup");
    }

    if (g.connected) {
      label.textContent = "Google Calendar is linked.";
      setBadge(badge, "Connected", "ok");
      btn.textContent = "Reconnect Google Calendar";
      btn.classList.add("secondary");
      return;
    }

    if (!g.configured) {
      label.textContent =
        "Google OAuth is not configured yet. Set GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET in .env, then reconnect.";
      setBadge(badge, "Not configured", "warn");
      btn.textContent = "Connect Google Calendar";
      btn.setAttribute("aria-disabled", "true");
      btn.addEventListener(
        "click",
        (ev) => {
          ev.preventDefault();
          label.textContent =
            "Add GOOGLE_CLIENT_ID / GOOGLE_CLIENT_SECRET to .env and restart the agent, then try again.";
        },
        { once: true }
      );
      return;
    }

    label.textContent = "Google OAuth is configured. Connect to enable calendar writes.";
    setBadge(badge, "Disconnected", "warn");
    btn.textContent = "Connect Google Calendar";
    btn.classList.remove("secondary");
  } catch (e) {
    label.textContent = String(e.message || e);
    setBadge(badge, "Error", "err");
  }
}

async function refreshQr() {
  const label = document.getElementById("login-label");
  const btn = document.getElementById("btn-qr-refresh");
  btn.disabled = true;
  try {
    await j("/api/wechat/refresh", { method: "POST", body: "{}" });
    label.textContent = "Requested a new QR…";
    await refreshWechat();
  } catch (e) {
    label.textContent = `Refresh failed: ${e.message || e}`;
  } finally {
    btn.disabled = false;
  }
}

async function tickWechat() {
  await refreshWechat();
}

async function tickAll() {
  const connected = await refreshWechat();
  if (connected) await refreshChats();
  await refreshGoogle();
}

document.getElementById("btn-qr-refresh").addEventListener("click", () => refreshQr());

tickAll();
setInterval(tickWechat, WECHAT_POLL_MS);
setInterval(tickAll, FULL_POLL_MS);
