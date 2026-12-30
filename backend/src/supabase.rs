//! Akses Supabase lewat REST. Memakai service_role (melewati RLS), jadi
//! setiap handler WAJIB cek hak akses sendiri.
use crate::{
    error::{ApiError, ApiResult},
    App,
};
use axum::http::{header, HeaderMap, StatusCode};
use reqwest::{Method, RequestBuilder};
use serde_json::Value;
use uuid::Uuid;

impl App {
    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.supabase_url))
            .header("apikey", &self.service_key)
            .bearer_auth(&self.service_key)
    }

    async fn send(&self, rb: RequestBuilder) -> ApiResult<Value> {
        let res = rb.send().await.map_err(ApiError::upstream)?;
        let status = res.status();
        let text = res.text().await.map_err(ApiError::upstream)?;
        if !status.is_success() {
            // 23505 = unique violation di PostgreSQL
            if text.contains("23505") {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "CONFLICT",
                    "Data dengan nama itu sudah ada.".into(),
                ));
            }
            return Err(ApiError::upstream(format!("{status}: {text}")));
        }
        if text.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(ApiError::upstream)
    }

    /// Verifikasi token user ke Supabase Auth, kembalikan id user.
    pub async fn user_id(&self, headers: &HeaderMap) -> ApiResult<Uuid> {
        let token = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or_else(ApiError::unauthorized)?;
        let res = self
            .http
            .get(format!("{}/auth/v1/user", self.supabase_url))
            .header("apikey", &self.service_key)
            .bearer_auth(token)
            .send()
            .await
            .map_err(ApiError::upstream)?;
        if !res.status().is_success() {
            return Err(ApiError::unauthorized());
        }
        let user: Value = res.json().await.map_err(ApiError::upstream)?;
        user["id"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .ok_or_else(ApiError::unauthorized)
    }

    /// SELECT. `query` hanya boleh berisi nilai tepercaya (UUID yang sudah di-parse).
    pub async fn select(&self, query: &str) -> ApiResult<Vec<Value>> {
        let v = self
            .send(self.req(Method::GET, &format!("/rest/v1/{query}")))
            .await?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub async fn insert(&self, table: &str, row: Value) -> ApiResult<Value> {
        let rb = self
            .req(Method::POST, &format!("/rest/v1/{table}"))
            .header("Prefer", "return=representation")
            .json(&row);
        self.send(rb)
            .await?
            .get(0)
            .cloned()
            .ok_or_else(|| ApiError::upstream("insert tanpa hasil"))
    }

    pub async fn update(&self, query: &str, row: Value) -> ApiResult<()> {
        self.send(
            self.req(Method::PATCH, &format!("/rest/v1/{query}"))
                .json(&row),
        )
        .await
        .map(|_| ())
    }

    pub async fn delete(&self, path: &str) -> ApiResult<()> {
        self.send(self.req(Method::DELETE, path)).await.map(|_| ())
    }

    pub async fn rpc(&self, name: &str, args: Value) -> ApiResult<Value> {
        self.send(
            self.req(Method::POST, &format!("/rest/v1/rpc/{name}"))
                .json(&args),
        )
        .await
    }

    pub async fn store_file(&self, path: &str, mime: &str, bytes: Vec<u8>) -> ApiResult<()> {
        let rb = self
            .req(
                Method::POST,
                &format!("/storage/v1/object/research-uploads/{path}"),
            )
            .header("Content-Type", mime)
            .body(bytes);
        self.send(rb).await.map(|_| ())
    }
}
