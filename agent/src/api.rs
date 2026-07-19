use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::chatsource::ChatSourceClient;
use crate::config::Config;
use crate::db::Db;
use crate::loop_engine::AgentLoop;
use crate::provider::FallbackChain;
use crate::sinks::SinkRouter;
use crate::types::{ChatInfo, IngestMessage};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub cfg: Config,
    pub chatsource: ChatSourceClient,
    pub sinks: SinkRouter,
    pub agent: Arc<AgentLoop>,
    pub provider_names: Vec<String>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/status", get(status))
        .route("/api/pause", post(set_pause))
        .route("/api/wechat/status", get(wechat_status))
        .route("/api/wechat/refresh", post(wechat_refresh))
        .route("/api/chats", get(list_chats))
        .route("/api/chats/sync-watched", post(sync_watched))
        .route("/api/chats/:id/watch", post(set_watch))
        .route("/api/ingest", post(ingest))
        .route("/api/activity", get(activity))
        .route("/api/proposals", get(proposals))
        .route("/api/providers", get(providers))
        .route("/api/sinks", get(sinks_status))
        .route("/api/google/connect", get(google_connect))
        .route("/api/google/callback", get(google_callback))
        .route("/api/google/status", get(google_status))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "service": "nudge-agent" }))
}

fn provider_inventory(cfg: &Config, active: &[String]) -> Value {
    let configured = [
        json!({
            "name": "openai",
            "configured": cfg.openai_api_key.is_some(),
            "model": cfg.openai_model,
            "active": active.iter().any(|n| n == "openai"),
        }),
        json!({
            "name": "openai_compat",
            "configured": cfg.openai_compat_base_url.is_some()
                && cfg.openai_compat_model.is_some(),
            "base_url": cfg.openai_compat_base_url,
            "model": cfg.openai_compat_model,
            "active": active.iter().any(|n| n == "openai_compat"),
        }),
        json!({
            "name": "fireworks",
            "configured": cfg.fireworks_api_key.is_some(),
            "base_url": cfg.fireworks_base_url,
            "model": cfg.fireworks_model,
            "active": active.iter().any(|n| n == "fireworks"),
        }),
        json!({
            "name": "anthropic",
            "configured": cfg.anthropic_api_key.is_some(),
            "model": cfg.anthropic_model,
            "active": active.iter().any(|n| n == "anthropic"),
        }),
        json!({
            "name": "ollama",
            "configured": true,
            "base_url": cfg.ollama_base_url,
            "model": cfg.ollama_model,
            "active": active.iter().any(|n| n == "ollama"),
        }),
        json!({
            "name": "apple_intelligence",
            "configured": false,
            "note": "stub_only",
            "active": false,
        }),
    ];
    json!({
        "order": cfg.provider_order,
        "active": active,
        "configured": configured,
        "fallbacks": active.get(1..).unwrap_or(&[]),
        "primary": active.first(),
        "apple_intelligence": "stub_only",
    })
}

async fn status(State(st): State<AppState>) -> Json<Value> {
    let paused = st.db.is_paused().unwrap_or(false);
    let cs = st.chatsource.health().await.unwrap_or(json!({ "ok": false }));
    let wechat = match st.chatsource.login_status().await {
        Ok(s) => json!({
            "status": s.status,
            "user_name": s.user_name,
            "mode": s.mode,
            "bridge": s.bridge,
            "error": s.error,
            "has_qr": s.qr_data_url.is_some(),
        }),
        Err(e) => json!({
            "status": "unreachable",
            "error": e.to_string(),
        }),
    };
    let sinks = st.sinks.status().await;
    let chats = st.db.list_chats().unwrap_or_default();
    let watched_count = chats.iter().filter(|c| c.watched).count();
    let google_oauth_configured =
        st.cfg.google_client_id.is_some() && st.cfg.google_client_secret.is_some();

    Json(json!({
        "ok": true,
        "paused": paused,
        "agent": {
            "running": !paused,
            "paused": paused,
        },
        "wechat": wechat,
        "chatsource": cs,
        "providers": provider_inventory(&st.cfg, &st.provider_names),
        "sinks": sinks,
        "google_oauth_configured": google_oauth_configured,
        "chat_count": chats.len(),
        "watched_count": watched_count,
    }))
}

#[derive(Deserialize)]
struct PauseBody {
    paused: bool,
}

async fn set_pause(State(st): State<AppState>, Json(body): Json<PauseBody>) -> impl IntoResponse {
    match st.db.set_paused(body.paused) {
        Ok(()) => {
            let _ = st.db.audit(
                "pause",
                if body.paused { "paused" } else { "resumed" },
                None,
            );
            (StatusCode::OK, Json(json!({ "paused": body.paused }))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn wechat_status(State(st): State<AppState>) -> Response {
    match st.chatsource.login_status().await {
        Ok(s) => Json(s).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "status": "unreachable",
                "error": e.to_string(),
                "qr_data_url": null,
                "user_name": null,
            })),
        )
            .into_response(),
    }
}

async fn wechat_refresh(State(st): State<AppState>) -> Response {
    match st.chatsource.login_refresh().await {
        Ok(s) => {
            let _ = st.db.audit("wechat", "login_refresh", None);
            Json(s).into_response()
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn sync_watched(State(st): State<AppState>) -> Response {
    match st.db.list_chats() {
        Ok(list) => {
            let ids: Vec<String> = list
                .into_iter()
                .filter(|c| c.watched)
                .map(|c| c.id)
                .collect();
            match st.chatsource.seed_watched(&ids).await {
                Ok(()) => Json(json!({ "ok": true, "count": ids.len() })).into_response(),
                Err(e) => (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response(),
            }
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn list_chats(State(st): State<AppState>) -> Response {
    // Prefer ChatSource list; merge watched flags from DB.
    let remote = st.chatsource.list_chats().await.unwrap_or_default();
    for c in &remote {
        // Prefer DB once a row exists; otherwise inherit ChatSource defaults (mock watches).
        let watched = st.db.watched_or(&c.id, c.watched).unwrap_or(c.watched);
        let _ = st.db.upsert_chat(&ChatInfo {
            id: c.id.clone(),
            name: c.name.clone(),
            is_group: c.is_group,
            watched,
            last_activity: None,
        });
        if watched != c.watched {
            let _ = st.chatsource.set_watched(&c.id, watched).await;
        }
    }
    match st.db.list_chats() {
        Ok(list) if !list.is_empty() => Json(list).into_response(),
        Ok(_) => Json(remote).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct WatchBody {
    watched: bool,
}

async fn set_watch(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<WatchBody>,
) -> Response {
    if let Err(e) = st.db.set_watched(&id, body.watched) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response();
    }
    let _ = st.chatsource.set_watched(&id, body.watched).await;
    let _ = st.db.audit(
        "watch",
        &format!("{id} -> {}", body.watched),
        None,
    );
    Json(json!({ "id": id, "watched": body.watched })).into_response()
}

async fn ingest(State(st): State<AppState>, Json(msg): Json<IngestMessage>) -> Response {
    match st.agent.handle_ingest(msg).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn activity(State(st): State<AppState>) -> Response {
    match st.db.list_activity(100) {
        Ok(items) => Json(items).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn proposals(State(st): State<AppState>) -> Response {
    match st.db.list_recent_proposals(50) {
        Ok(items) => Json(items).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn providers(State(st): State<AppState>) -> Json<Value> {
    Json(provider_inventory(&st.cfg, &st.provider_names))
}

async fn sinks_status(State(st): State<AppState>) -> Json<Value> {
    Json(st.sinks.status().await)
}

async fn google_status(State(st): State<AppState>) -> Json<Value> {
    let sinks = st.sinks.status().await;
    let configured =
        st.cfg.google_client_id.is_some() && st.cfg.google_client_secret.is_some();
    Json(json!({
        "configured": configured,
        "connected": sinks.get("google_connected").and_then(|v| v.as_bool()).unwrap_or(false),
        "redirect_uri": st.cfg.google_redirect_uri,
    }))
}

async fn google_connect(State(st): State<AppState>) -> Response {
    let google = crate::sinks::GoogleCalendarSink::new(&st.cfg, st.db.clone());
    match google.auth_url() {
        Some(url) => Redirect::temporary(&url).into_response(),
        None => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "GOOGLE_CLIENT_ID/SECRET not configured",
                "configured": false,
            })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct OAuthQuery {
    code: Option<String>,
    error: Option<String>,
}

async fn google_callback(State(st): State<AppState>, Query(q): Query<OAuthQuery>) -> Response {
    if let Some(err) = q.error {
        return Redirect::temporary(&format!(
            "/setup?google=error&message={}",
            urlencoding::encode(&err)
        ))
        .into_response();
    }
    let Some(code) = q.code else {
        return Redirect::temporary("/setup?google=error&message=missing%20code").into_response();
    };
    let google = crate::sinks::GoogleCalendarSink::new(&st.cfg, st.db.clone());
    match google.exchange_code(&code).await {
        Ok(()) => {
            let _ = st.db.audit("google_oauth", "connected", None);
            Redirect::temporary("/setup?google=connected").into_response()
        }
        Err(e) => Redirect::temporary(&format!(
            "/setup?google=error&message={}",
            urlencoding::encode(&e.to_string())
        ))
        .into_response(),
    }
}

pub fn build_state(cfg: Config, db: Db) -> AppState {
    let chatsource = ChatSourceClient::new(cfg.chatsource_url.clone());
    let sinks = SinkRouter::new(&cfg, db.clone());
    let chain = FallbackChain::from_config(&cfg);
    let provider_names = chain.names();
    let provider: Arc<dyn crate::provider::ModelProvider> = Arc::new(chain);
    let agent = Arc::new(AgentLoop {
        db: db.clone(),
        provider,
        chatsource: chatsource.clone(),
        sinks: sinks.clone(),
    });
    AppState {
        db,
        cfg,
        chatsource,
        sinks,
        agent,
        provider_names,
    }
}
