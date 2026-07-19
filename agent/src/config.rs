use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: String,
    pub db_path: PathBuf,
    pub chatsource_url: String,
    pub static_dir: PathBuf,
    pub eventkit_url: Option<String>,
    pub provider_order: Vec<String>,
    pub openai_api_key: Option<String>,
    pub openai_model: String,
    pub openai_compat_base_url: Option<String>,
    pub openai_compat_api_key: Option<String>,
    pub openai_compat_model: Option<String>,
    pub fireworks_api_key: Option<String>,
    pub fireworks_model: String,
    pub fireworks_base_url: String,
    pub anthropic_api_key: Option<String>,
    pub anthropic_model: String,
    pub ollama_base_url: String,
    pub ollama_model: String,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    pub google_redirect_uri: String,
    pub timezone: String,
}

impl Config {
    pub fn from_env() -> Self {
        let provider_order = env::var("NUDGE_PROVIDER_ORDER")
            .unwrap_or_else(|_| {
                "openai,fireworks,openai_compat,anthropic,ollama".into()
            })
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Self {
            bind: env::var("NUDGE_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into()),
            db_path: PathBuf::from(
                env::var("NUDGE_DB_PATH").unwrap_or_else(|_| "./data/nudge.db".into()),
            ),
            chatsource_url: env::var("NUDGE_CHATSOURCE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8090".into()),
            static_dir: PathBuf::from(
                env::var("NUDGE_STATIC_DIR").unwrap_or_else(|_| "./static".into()),
            ),
            eventkit_url: env::var("NUDGE_EVENTKIT_URL").ok().filter(|s| !s.is_empty()),
            provider_order,
            openai_api_key: env::var("OPENAI_API_KEY").ok().filter(|s| !s.is_empty()),
            openai_model: env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into()),
            openai_compat_base_url: env::var("OPENAI_COMPAT_BASE_URL")
                .ok()
                .filter(|s| !s.is_empty()),
            openai_compat_api_key: env::var("OPENAI_COMPAT_API_KEY")
                .ok()
                .filter(|s| !s.is_empty()),
            openai_compat_model: env::var("OPENAI_COMPAT_MODEL")
                .ok()
                .filter(|s| !s.is_empty()),
            fireworks_api_key: env::var("FIREWORKS_API_KEY").ok().filter(|s| !s.is_empty()),
            fireworks_model: env::var("FIREWORKS_MODEL").unwrap_or_else(|_| {
                "accounts/fireworks/models/llama-v3p3-70b-instruct".into()
            }),
            fireworks_base_url: env::var("FIREWORKS_BASE_URL").unwrap_or_else(|_| {
                "https://api.fireworks.ai/inference/v1".into()
            }),
            anthropic_api_key: env::var("ANTHROPIC_API_KEY").ok().filter(|s| !s.is_empty()),
            anthropic_model: env::var("ANTHROPIC_MODEL")
                .unwrap_or_else(|_| "claude-3-5-haiku-latest".into()),
            ollama_base_url: env::var("OLLAMA_BASE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:11434".into()),
            ollama_model: env::var("OLLAMA_MODEL").unwrap_or_else(|_| "llama3.2".into()),
            google_client_id: env::var("GOOGLE_CLIENT_ID").ok().filter(|s| !s.is_empty()),
            google_client_secret: env::var("GOOGLE_CLIENT_SECRET")
                .ok()
                .filter(|s| !s.is_empty()),
            google_redirect_uri: env::var("GOOGLE_REDIRECT_URI")
                .unwrap_or_else(|_| "http://localhost:8080/api/google/callback".into()),
            timezone: env::var("NUDGE_TIMEZONE").unwrap_or_else(|_| "America/Los_Angeles".into()),
        }
    }
}
