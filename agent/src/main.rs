mod api;
mod chatsource;
mod config;
mod db;
mod feedback;
mod loop_engine;
mod provider;
mod sinks;
mod types;

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use axum::Router;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::api::build_state;
use crate::config::Config;
use crate::db::Db;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let cfg = Config::from_env();
    if let Some(parent) = cfg.db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let db = Db::open(&cfg.db_path)?;
    db.set_paused(false)?;
    db.audit("boot", "nudge-agent starting", None)?;

    let state = build_state(cfg.clone(), db);
    let static_dir = cfg.static_dir.clone();
    let index = static_dir.join("index.html");
    let admin = static_dir.join("admin.html");

    let app = Router::new()
        .merge(api::router(state))
        .route_service("/", ServeFile::new(index.clone()))
        .route_service("/setup", ServeFile::new(index.clone()))
        .route_service("/admin", ServeFile::new(admin))
        .fallback_service(
            ServeDir::new(&static_dir).not_found_service(ServeFile::new(index)),
        )
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let addr: SocketAddr = cfg.bind.parse().context("parse NUDGE_BIND")?;
    tracing::info!(%addr, db = %cfg.db_path.display(), "Nudge agent listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[allow(dead_code)]
fn default_data_dir() -> PathBuf {
    PathBuf::from("./data")
}
