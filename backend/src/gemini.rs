//! Panggilan Gemini API (generateContent, mode output JSON).
use crate::App;
use serde_json::{json, Value};

const PROMPT_DOC: &str = include_str!("../../docs/ai-prompt.md");

/// Ambil isi blok ```text setelah penanda di docs/ai-prompt.md.
fn block(marker: &str) -> &'static str {
    // penanda harus berada di baris sendiri tepat sebelum ```text (penjelasan di atasnya diabaikan)
    PROMPT_DOC
        .split_once(&format!("{marker}\r\n```text"))
        .or_else(|| PROMPT_DOC.split_once(&format!("{marker}\n```text")))
        .and_then(|(_, rest)| rest.split_once("\n```"))
        .map(|(body, _)| body.trim())
        .expect("penanda prompt tidak ditemukan di docs/ai-prompt.md")
}

pub fn system_prompt() -> &'static str {
    block("<!-- SYSTEM -->")
}

pub fn user_prompt(components: &[Value], materials: &[Value], data: &str) -> String {
    block("<!-- USER -->")
        .replace("{{SCHEMA}}", crate::scene::SCHEMA)
        .replace(
            "{{COMPONENTS}}",
            &Value::from(components.to_vec()).to_string(),
        )
        .replace(
            "{{MATERIALS}}",
            &Value::from(materials.to_vec()).to_string(),
        )
        // USER_DATA diganti paling akhir supaya isinya tidak ikut diproses sebagai placeholder
        .replace("{{USER_DATA}}", data)
}

/// Kembalikan (teks jawaban, jumlah token prompt).
pub async fn generate(app: &App, prompt: &str) -> Result<(String, i64), String> {
    let url = format!(
        "{}/v1beta/models/{}:generateContent",
        app.ai_url, app.ai_model
    );
    let body = json!({
        "systemInstruction": { "parts": [{ "text": system_prompt() }] },
        "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
        "generationConfig": { "responseMimeType": "application/json", "temperature": 0.2 }
    });
    let res = app
        .http
        .post(url)
        .header("x-goog-api-key", &app.ai_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = res.status();
    let v: Value = res.json().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("Gemini {status}: {}", v["error"]["message"]));
    }
    let text: String = v["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter(|p| p["thought"] != true)
                .filter_map(|p| p["text"].as_str())
                .collect()
        })
        .unwrap_or_default();
    Ok((
        text,
        v["usageMetadata"]["promptTokenCount"].as_i64().unwrap_or(0),
    ))
}
