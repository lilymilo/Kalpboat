use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};

/// Error API: status HTTP + kode + pesan untuk user.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub &'static str, pub String);
pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn bad(m: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, "BAD_REQUEST", m.into())
    }
    pub fn unauthorized() -> Self {
        Self(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Token tidak ada atau tidak valid.".into(),
        )
    }
    pub fn forbidden(m: &str) -> Self {
        Self(StatusCode::FORBIDDEN, "FORBIDDEN", m.into())
    }
    pub fn not_found(m: &str) -> Self {
        Self(StatusCode::NOT_FOUND, "NOT_FOUND", m.into())
    }
    pub fn too_large() -> Self {
        Self(
            StatusCode::PAYLOAD_TOO_LARGE,
            "FILE_TOO_LARGE",
            "Ukuran file maksimal 5 MB.".into(),
        )
    }
    /// Detail teknis hanya masuk log server, user dapat pesan umum.
    pub fn upstream(detail: impl std::fmt::Display) -> Self {
        eprintln!("upstream error: {detail}");
        Self(
            StatusCode::BAD_GATEWAY,
            "UPSTREAM",
            "Layanan pendukung bermasalah, coba lagi.".into(),
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.0,
            Json(serde_json::json!({ "error": { "code": self.1, "message": self.2 } })),
        )
            .into_response()
    }
}
