use crate::{
    error::{ApiError, ApiResult},
    gemini, scene, App,
};
use axum::{
    extract::{multipart::MultipartError, rejection::JsonRejection, Multipart, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashSet, sync::Arc};
use uuid::Uuid;

const MAX_FILE: usize = 5 * 1024 * 1024;
const MAX_TEXT: usize = 12_000;
const DAILY_LIMIT: i64 = 10;

type Body<T> = Result<Json<T>, JsonRejection>;
fn body<T>(b: Body<T>) -> ApiResult<T> {
    b.map(|Json(v)| v).map_err(|e| ApiError::bad(e.body_text()))
}
fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn multipart_err(e: MultipartError) -> ApiError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError::too_large()
    } else {
        ApiError::bad(e.body_text())
    }
}

// ===== 1. upload-process =====

/// CSV diringkas: kolom, jumlah baris, min/maks, dan 30 baris pertama.
fn summarize_csv(bytes: &[u8]) -> ApiResult<String> {
    let text = std::str::from_utf8(bytes).map_err(|_| ApiError::bad("CSV harus UTF-8."))?;
    if text.contains('\0') {
        return Err(ApiError::bad("File bukan CSV teks."));
    }
    let mut rdr = csv::Reader::from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let cols: Vec<String> = rdr
        .headers()
        .map_err(|e| ApiError::bad(format!("CSV rusak: {e}")))?
        .iter()
        .map(String::from)
        .collect();
    let mut range: Vec<Option<(f64, f64)>> = vec![None; cols.len()];
    let (mut rows, mut sample) = (0usize, Vec::new());
    for rec in rdr.records() {
        let rec = rec.map_err(|e| ApiError::bad(format!("CSV rusak: {e}")))?;
        rows += 1;
        for (i, cell) in rec.iter().enumerate().take(cols.len()) {
            if let Ok(x) = cell.trim().parse::<f64>() {
                let (lo, hi) = range[i].unwrap_or((x, x));
                range[i] = Some((lo.min(x), hi.max(x)));
            }
        }
        if sample.len() < 30 {
            sample.push(rec.iter().map(String::from).collect::<Vec<_>>());
        }
    }
    if rows == 0 {
        return Err(ApiError::bad("CSV tidak punya baris data."));
    }
    let stats: Vec<String> = cols
        .iter()
        .zip(&range)
        .filter_map(|(c, r)| r.map(|(a, b)| format!("{c}: min {a}, maks {b}")))
        .collect();
    Ok(truncate(
        &format!(
            "CSV: {rows} baris, kolom: {}\n{}\nContoh baris (JSON): {}",
            cols.join(", "),
            stats.join("\n"),
            json!(sample)
        ),
        MAX_TEXT,
    ))
}

async fn extract_pdf(bytes: Vec<u8>) -> ApiResult<String> {
    if !bytes.starts_with(b"%PDF-") {
        return Err(ApiError::bad("File bukan PDF."));
    }
    // pdf-extract bisa panic pada file rusak; spawn_blocking menangkapnya sebagai error
    let text = tokio::task::spawn_blocking(move || pdf_extract::extract_text_from_mem(&bytes))
        .await
        .map_err(|_| ApiError::bad("PDF tidak bisa dibaca."))?
        .map_err(|_| ApiError::bad("PDF tidak bisa dibaca."))?;
    if text.trim().is_empty() {
        return Err(ApiError::bad("PDF tidak berisi teks (mungkin hasil scan)."));
    }
    Ok(truncate(text.trim(), MAX_TEXT))
}

pub async fn upload_process(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    mut form: Multipart,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let user = app.user_id(&headers).await?;
    let (mut file, mut chronicle) = (None, None);
    while let Some(field) = form.next_field().await.map_err(multipart_err)? {
        match field.name() {
            Some("file") => {
                let name = truncate(field.file_name().unwrap_or("file"), 200);
                file = Some((name, field.bytes().await.map_err(multipart_err)?.to_vec()));
            }
            Some("chronicle_id") => {
                let t = field.text().await.map_err(multipart_err)?;
                chronicle = Some(
                    t.parse::<Uuid>()
                        .map_err(|_| ApiError::bad("chronicle_id bukan UUID."))?,
                );
            }
            _ => {}
        }
    }
    let (name, bytes) = file.ok_or_else(|| ApiError::bad("Field 'file' wajib diisi."))?;
    if bytes.is_empty() {
        return Err(ApiError::bad("File kosong."));
    }
    if bytes.len() > MAX_FILE {
        return Err(ApiError::too_large());
    }
    if let Some(cid) = chronicle {
        if app
            .select(&format!(
                "chronicles?id=eq.{cid}&owner_id=eq.{user}&select=id"
            ))
            .await?
            .is_empty()
        {
            return Err(ApiError::forbidden("Chronicle bukan milik Anda."));
        }
    }

    let lower = name.to_lowercase();
    let (kind, mime, text) = if lower.ends_with(".pdf") {
        ("pdf", "application/pdf", extract_pdf(bytes.clone()).await?)
    } else if lower.ends_with(".csv") {
        ("csv", "text/csv", summarize_csv(&bytes)?)
    } else {
        return Err(ApiError::bad("Hanya file PDF atau CSV."));
    };

    // nama di storage memakai UUID, nama asli user tidak dipakai sebagai path
    let path = format!("{user}/{}.{kind}", Uuid::new_v4());
    let size = bytes.len();
    app.store_file(&path, mime, bytes).await?;
    let row = app
        .insert(
            "uploads",
            json!({
                "user_id": user, "chronicle_id": chronicle, "file_name": name, "file_type": kind,
                "file_size_bytes": size, "storage_path": path, "extracted_text": text
            }),
        )
        .await;
    let row = match row {
        Ok(r) => r,
        Err(e) => {
            let _ = app
                .delete(&format!("/storage/v1/object/research-uploads/{path}"))
                .await;
            return Err(e);
        }
    };
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "upload_id": row["id"], "file_name": name, "file_type": kind, "preview": truncate(&text, 300)
        })),
    ))
}

// ===== 2. ai-assemble =====

async fn catalog(app: &App) -> ApiResult<(Vec<Value>, Vec<Value>)> {
    Ok((
        app.select("components?select=slug,name,category,default_params,description")
            .await?,
        app.select("materials?select=slug,name,is_local_indonesia,properties")
            .await?,
    ))
}
fn slugs(rows: &[Value]) -> HashSet<String> {
    rows.iter()
        .filter_map(|r| r["slug"].as_str().map(String::from))
        .collect()
}

#[derive(Deserialize)]
pub struct Assemble {
    upload_id: Option<Uuid>,
    text: Option<String>,
    chronicle_id: Option<Uuid>,
}

async fn log_ai_audit(
    app: &App,
    chronicle_id: Option<&str>,
    anchor_id: Option<&str>,
    user_id: Uuid,
    action: &str,
    diff_summary: Option<Value>,
) {
    // Non-blocking: kegagalan mencatat audit tidak boleh menggagalkan response endpoint utama
    if let Err(e) = app
        .insert(
            "ai_audit_logs",
            json!({
                "chronicle_id": chronicle_id,
                "anchor_id": anchor_id,
                "user_id": user_id,
                "action": action,
                "diff_summary": diff_summary
            }),
        )
        .await
    {
        eprintln!("peringatan: gagal mencatat ai_audit_logs ({action}): {e:?}");
    }
}

pub async fn ai_assemble(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    b: Body<Assemble>,
) -> ApiResult<Json<Value>> {
    let user = app.user_id(&headers).await?;
    let req = body(b)?;
    // ambil data dulu, supaya request salah tidak memotong kuota
    let (data, mut chronicle_id) = match (req.upload_id, req.text) {
        (Some(id), None) => {
            let rows = app
                .select(&format!(
                    "uploads?id=eq.{id}&user_id=eq.{user}&select=extracted_text,chronicle_id"
                ))
                .await?;
            let row = rows
                .first()
                .ok_or_else(|| ApiError::not_found("Upload tidak ditemukan."))?;
            let text = row["extracted_text"]
                .as_str()
                .map(String::from)
                .ok_or_else(|| ApiError::not_found("Upload tidak ditemukan."))?;
            let cid = row["chronicle_id"].as_str().map(String::from);
            (text, cid)
        }
        (None, Some(t)) if !t.trim().is_empty() => (truncate(&t, MAX_TEXT), None),
        _ => return Err(ApiError::bad("Isi salah satu: upload_id atau text.")),
    };
    if chronicle_id.is_none() {
        chronicle_id = req.chronicle_id.map(|id| id.to_string());
    }
    let (components, materials) = catalog(&app).await?;

    let log = app
        .rpc(
            "consume_ai_quota",
            json!({ "p_user": user, "p_limit": DAILY_LIMIT }),
        )
        .await?;
    let log_id: Uuid = match log.as_str().and_then(|s| s.parse().ok()) {
        Some(id) => id,
        None => {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "QUOTA_EXCEEDED",
                format!("Kuota AI harian habis ({DAILY_LIMIT}/hari)."),
            ))
        }
    };

    let prompt = gemini::user_prompt(&components, &materials, &data);
    let mut tokens = 0;
    let result = match gemini::generate(&app, &prompt).await {
        Ok((text, t)) => {
            tokens = t;
            scene::parse(&text).and_then(|mut v| {
                if let Some(meta) = v.get_mut("metadata").and_then(Value::as_object_mut) {
                    meta.insert("status_label".into(), scene::DRAFT.into());
                }
                scene::validate(&v, &slugs(&components), &slugs(&materials)).map(|_| v)
            })
        }
        Err(e) => Err(e),
    };

    let mut audit_summary = None;
    let (status, response) = match result {
        Ok(v) if scene::is_error(&v) => (
            "rejected",
            json!({ "error": v["error"], "is_fallback": false }),
        ),
        Ok(v) => {
            audit_summary = Some(json!({
                "prompt_tokens": tokens,
                "view_mode": v["metadata"]["view_mode"].as_str().unwrap_or("3d")
            }));
            ("success", json!({ "scene_json": v, "is_fallback": false }))
        }
        Err(e) => {
            eprintln!("AI gagal, pakai fallback: {e}");
            let sample = scene::parse(scene::FALLBACK).map_err(ApiError::upstream)?;
            (
                "fallback",
                json!({ "scene_json": sample, "is_fallback": true,
                "warning": "AI tidak tersedia, menampilkan contoh." }),
            )
        }
    };
    // gagal mencatat tidak boleh menggagalkan jawaban (jatah sudah terhitung)
    let _ = app
        .update(
            &format!("ai_usage_logs?id=eq.{log_id}"),
            json!({ "status": status, "prompt_tokens": tokens }),
        )
        .await;
    if status == "success" {
        log_ai_audit(
            &app,
            chronicle_id.as_deref(),
            None,
            user,
            "ai_generated",
            audit_summary,
        )
        .await;
    }
    Ok(Json(response))
}

// ===== 3 & 4. anchor dan fork =====

/// Branch beserta data chronicle induknya.
struct Branch {
    chronicle_id: String,
    author_id: String,
    owner_id: String,
    is_public: bool,
    license: String,
}

async fn load_branch(app: &App, id: Uuid) -> ApiResult<Branch> {
    let rows = app
        .select(
            &format!(
        "branches?id=eq.{id}&select=chronicle_id,author_id,chronicles(owner_id,is_public,license)"),
        )
        .await?;
    let r = rows
        .first()
        .ok_or_else(|| ApiError::not_found("Branch tidak ditemukan."))?;
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Ok(Branch {
        chronicle_id: s(&r["chronicle_id"]),
        author_id: s(&r["author_id"]),
        owner_id: s(&r["chronicles"]["owner_id"]),
        is_public: r["chronicles"]["is_public"] == true,
        license: s(&r["chronicles"]["license"]),
    })
}

async fn save_anchor(
    app: &App,
    branch: &str,
    author: Uuid,
    message: &str,
    scene_json: &Value,
    label: &str,
) -> ApiResult<Value> {
    // timestamp yang sama dipakai untuk hash dan created_at (presisi mikrodetik seperti PostgreSQL)
    let ts = chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.6fZ")
        .to_string();
    app.insert("anchors", json!({
        "branch_id": branch, "author_id": author, "message": message, "scene_json": scene_json,
        "status_label": label, "sha256_hash": scene::anchor_hash(branch, scene_json, &ts), "created_at": ts
    })).await
}

#[derive(Deserialize)]
pub struct NewAnchor {
    branch_id: Uuid,
    message: String,
    scene_json: Value,
    status_label: String,
    #[serde(default)]
    is_human_edit: bool,
}

pub async fn create_anchor(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    b: Body<NewAnchor>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let user = app.user_id(&headers).await?;
    let mut req = body(b)?;
    if req.message.trim().is_empty() || req.message.chars().count() > 500 {
        return Err(ApiError::bad("message wajib diisi, maksimal 500 karakter."));
    }
    let (normalized_label, is_legacy) = scene::normalize_status_label(&req.status_label)
        .ok_or_else(|| ApiError::bad("status_label tidak dikenal."))?;
    if is_legacy {
        eprintln!("peringatan: normalisasi status_label lama ke '{normalized_label}'");
    }
    let branch = load_branch(&app, req.branch_id).await?;
    let me = user.to_string();
    if me != branch.owner_id && me != branch.author_id {
        return Err(ApiError::forbidden(
            "Anda tidak boleh menyimpan anchor di branch ini.",
        ));
    }
    if normalized_label == scene::VERIFIED && me != branch.owner_id {
        return Err(ApiError::forbidden(
            "Hanya pemilik chronicle yang boleh memberi label Verified.",
        ));
    }
    if let Some(meta) = req
        .scene_json
        .get_mut("metadata")
        .and_then(Value::as_object_mut)
    {
        meta.insert("status_label".into(), normalized_label.into());
    }
    let (components, materials) = catalog(&app).await?;
    let invalid = |m: String| ApiError(StatusCode::BAD_REQUEST, "INVALID_SCENE", m);
    if scene::is_error(&req.scene_json) {
        return Err(invalid("scene_json berisi error, bukan scene.".into()));
    }
    scene::validate(&req.scene_json, &slugs(&components), &slugs(&materials)).map_err(invalid)?;
    let anchor = save_anchor(
        &app,
        &req.branch_id.to_string(),
        user,
        req.message.trim(),
        &req.scene_json,
        normalized_label,
    )
    .await?;
    if normalized_label == scene::HUMAN_REVIEWED || req.is_human_edit {
        log_ai_audit(
            &app,
            Some(&branch.chronicle_id),
            anchor["id"].as_str(),
            user,
            "human_edited",
            Some(json!({
                "status_label": normalized_label,
                "message": req.message.trim()
            })),
        )
        .await;
    }
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "anchor": anchor,
            "disclaimer": "Anchor adalah sidik jari digital dan cap waktu versi, bukan bukti prioritas paten."
        })),
    ))
}

#[derive(Deserialize)]
pub struct Fork {
    source_branch_id: Uuid,
    chronicle_id: Uuid,
    new_branch_name: String,
}

pub async fn fork_branch(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    b: Body<Fork>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let user = app.user_id(&headers).await?;
    let req = body(b)?;
    let name = req.new_branch_name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad("new_branch_name wajib 1-100 karakter."));
    }
    let source = load_branch(&app, req.source_branch_id).await?;
    let me = user.to_string();
    let is_owner = me == source.owner_id;
    if !is_owner && !source.is_public {
        return Err(ApiError::not_found("Branch tidak ditemukan."));
    }
    if !is_owner && source.license == "Restricted" {
        return Err(ApiError::forbidden(
            "Lisensi Restricted: tidak boleh di-fork.",
        ));
    }
    if req.chronicle_id.to_string() != source.chronicle_id
        && app
            .select(&format!(
                "chronicles?id=eq.{}&owner_id=eq.{user}&select=id",
                req.chronicle_id
            ))
            .await?
            .is_empty()
    {
        return Err(ApiError::forbidden("Chronicle tujuan bukan milik Anda."));
    }

    let branch = app
        .insert(
            "branches",
            json!({
                "chronicle_id": req.chronicle_id, "parent_branch_id": req.source_branch_id,
                "author_id": user, "name": name, "is_prime_line": false
            }),
        )
        .await?;
    let new_id = branch["id"].as_str().unwrap_or_default().to_string();

    let copied = async {
        let last = app.select(&format!(
            "anchors?branch_id=eq.{}&select=message,scene_json,status_label&order=created_at.desc&limit=1",
            req.source_branch_id)).await?;
        let Some(a) = last.first() else { return Ok(Value::Null) };
        // status Verified tidak ikut pindah ke salinan milik orang lain
        let raw_label = a["status_label"].as_str().unwrap_or(scene::DRAFT);
        let label = if is_owner {
            scene::normalize_status_label(raw_label)
                .map(|(l, _)| l)
                .unwrap_or(scene::DRAFT)
        } else {
            scene::DRAFT
        };
        let mut sj = a["scene_json"].clone();
        if let Some(meta) = sj.get_mut("metadata").and_then(Value::as_object_mut) {
            meta.insert("status_label".into(), label.into());
        }
        let message = format!("Fork: {}", a["message"].as_str().unwrap_or_default());
        save_anchor(&app, &new_id, user, &message, &sj, label).await
    }.await;

    match copied {
        Ok(anchor) => Ok((
            StatusCode::CREATED,
            Json(json!({ "branch": branch, "anchor": anchor })),
        )),
        Err(e) => {
            // jangan tinggalkan branch kosong kalau salin anchor gagal
            let _ = app
                .delete(&format!("/rest/v1/branches?id=eq.{new_id}"))
                .await;
            Err(e)
        }
    }
}
