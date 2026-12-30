//! Backend KALPBOAT: upload-process, ai-assemble, create-anchor, fork-branch.
mod error;
mod gemini;
mod handlers;
mod scene;
mod supabase;

use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderValue, Method},
    routing::{get, post},
    Router,
};
use std::sync::Arc;
use tower_http::cors::CorsLayer;

/// Konfigurasi dibaca dari environment, tidak pernah di-hardcode.
pub struct App {
    pub http: reqwest::Client,
    pub supabase_url: String,
    pub service_key: String,
    pub ai_key: String,
    pub ai_url: String,
    pub ai_model: String,
}

fn required(name: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| panic!("environment variable {name} belum diisi (lihat .env.example)"))
}
fn optional(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

#[tokio::main]
async fn main() {
    // .env bisa ada di root repo atau di folder backend/
    dotenvy::dotenv().ok();
    let app = Arc::new(App {
        http: reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .expect("http client"),
        supabase_url: required("SUPABASE_URL").trim_end_matches('/').to_string(),
        service_key: required("SUPABASE_SERVICE_ROLE_KEY"),
        ai_key: required("AI_API_KEY"),
        ai_url: optional(
            "GEMINI_BASE_URL",
            "https://generativelanguage.googleapis.com",
        ),
        ai_model: optional("GEMINI_MODEL", "gemini-3.8-flash"),
    });

    let origins: Vec<HeaderValue> = optional(
        "ALLOWED_ORIGINS",
        "http://localhost:5173,http://localhost:3000",
    )
    .split(',')
    .filter_map(|o| o.trim().parse().ok())
    .collect();
    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);

    let router = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/upload-process", post(handlers::upload_process))
        .route("/ai-assemble", post(handlers::ai_assemble))
        .route("/create-anchor", post(handlers::create_anchor))
        .route("/fork-branch", post(handlers::fork_branch))
        // sedikit di atas 5MB untuk overhead multipart; batas file dicek lagi di handler
        .layer(DefaultBodyLimit::max(6 * 1024 * 1024))
        .layer(cors)
        .with_state(app);

    let addr = optional("BIND_ADDR", "127.0.0.1:8080");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("gagal bind alamat");
    println!("KALPBOAT backend jalan di http://{addr}");
    axum::serve(listener, router)
        .await
        .expect("server berhenti");
}
