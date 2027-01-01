//! Validasi scene_json dan hash anchor.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, sync::LazyLock};

pub const SCHEMA: &str = include_str!("../../docs/scene-schema.json");
pub const FALLBACK: &str = include_str!("../../docs/samples/parabola-demo.json");
pub const DRAFT: &str = "AI-Assisted Draft";
pub const HUMAN_REVIEWED: &str = "Human-Reviewed";
pub const VERIFIED: &str = "Data-Bound & Verified";
const LEGACY_DRAFT: &str = "Illustrative (AI-Assisted Draft)";

/// Normalisasi status_label ke 3 tingkat blueprint v1 (termasuk nilai legacy).
pub fn normalize_status_label(label: &str) -> Option<(&'static str, bool)> {
    match label {
        DRAFT => Some((DRAFT, false)),
        HUMAN_REVIEWED => Some((HUMAN_REVIEWED, false)),
        VERIFIED => Some((VERIFIED, false)),
        LEGACY_DRAFT => Some((DRAFT, true)),
        _ => None,
    }
}

static VALIDATOR: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    jsonschema::validator_for(&serde_json::from_str(SCHEMA).expect("skema bukan JSON"))
        .expect("skema tidak valid")
});

/// Model kadang tetap membungkus JSON dengan ``` walau sudah dilarang.
pub fn parse(text: &str) -> Result<Value, String> {
    let t = text.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .unwrap_or(t);
    let t = t.strip_suffix("```").unwrap_or(t);
    serde_json::from_str(t.trim()).map_err(|e| format!("bukan JSON: {e}"))
}

pub fn is_error(v: &Value) -> bool {
    v.get("error").is_some()
}

/// Cek skema, slug resmi, id unik, dan rentang slider.
pub fn validate(
    v: &Value,
    components: &HashSet<String>,
    materials: &HashSet<String>,
) -> Result<(), String> {
    if let Some(e) = VALIDATOR.iter_errors(v).next() {
        return Err(format!("tidak sesuai skema di '{}'", e.instance_path()));
    }
    if is_error(v) {
        return Ok(());
    }
    let mut ids = HashSet::new();
    for c in v["components"].as_array().into_iter().flatten() {
        let slug = c["component"].as_str().unwrap_or_default();
        if !components.contains(slug) {
            return Err(format!("slug component tidak dikenal: {slug}"));
        }
        if let Some(m) = c["material"].as_str() {
            if !materials.contains(m) {
                return Err(format!("slug material tidak dikenal: {m}"));
            }
        }
        if !ids.insert(c["id"].as_str().unwrap_or_default()) {
            return Err("id komponen ganda".into());
        }
    }
    for s in v["sliders"].as_array().into_iter().flatten() {
        let n = |k: &str| s[k].as_f64().unwrap_or(f64::NAN);
        if !(n("min") <= n("default") && n("default") <= n("max")) {
            return Err("slider: harus min <= default <= max".into());
        }
    }
    Ok(())
}

/// SHA-256(branch_id + JSON(scene) + timestamp). serde_json mengurutkan key,
/// jadi hasilnya sama walau JSONB mengubah urutan key.
pub fn anchor_hash(branch_id: &str, scene: &Value, timestamp: &str) -> String {
    let mut h = Sha256::new();
    h.update(branch_id);
    h.update(scene.to_string());
    h.update(timestamp);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(a: &[&str]) -> HashSet<String> {
        a.iter().map(|s| s.to_string()).collect()
    }
    fn comps() -> HashSet<String> {
        set(&["sphere", "grid-floor", "trajectory-line", "vector-arrow"])
    }

    #[test]
    fn fallback_valid() {
        validate(&parse(FALLBACK).unwrap(), &comps(), &set(&["rubber"])).unwrap();
    }
    #[test]
    fn slug_karangan_ditolak() {
        let mut v = parse(FALLBACK).unwrap();
        v["components"][0]["component"] = json!("dragon");
        assert!(validate(&v, &comps(), &set(&["rubber"]))
            .unwrap_err()
            .contains("dragon"));
    }
    #[test]
    fn field_tambahan_ditolak() {
        let mut v = parse(FALLBACK).unwrap();
        v["extra"] = json!(1);
        assert!(validate(&v, &comps(), &set(&["rubber"])).is_err());
    }
    #[test]
    fn objek_error_dan_pagar_markdown() {
        let v = parse(
            "```json\n{\"error\":{\"code\":\"UNSUPPORTED_CONTENT\",\"message\":\"maaf\"}}\n```",
        )
        .unwrap();
        validate(&v, &comps(), &set(&[])).unwrap();
    }
    #[test]
    fn hash_stabil_terhadap_urutan_key() {
        let a: Value = serde_json::from_str(r#"{"a":1,"b":2}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"b":2,"a":1}"#).unwrap();
        assert_eq!(anchor_hash("x", &a, "t"), anchor_hash("x", &b, "t"));
        assert_eq!(anchor_hash("x", &a, "t").len(), 64);
    }
    #[test]
    fn prompt_terbaca() {
        assert!(crate::gemini::system_prompt().starts_with("You are"));
        assert!(crate::gemini::user_prompt(&[], &[], "DATAKU").contains("DATAKU"));
    }

    #[test]
    fn blueprint_v1_samples_dan_label() {
        assert_eq!(normalize_status_label(DRAFT), Some((DRAFT, false)));
        assert_eq!(normalize_status_label(HUMAN_REVIEWED), Some((HUMAN_REVIEWED, false)));
        assert_eq!(normalize_status_label(VERIFIED), Some((VERIFIED, false)));
        assert_eq!(normalize_status_label(LEGACY_DRAFT), Some((DRAFT, true)));
        assert_eq!(normalize_status_label("Sembarang"), None);

        let bridge = include_str!("../../docs/samples/bridge-load-demo.json");
        validate(
            &parse(bridge).unwrap(),
            &set(&["grid-floor", "box", "trajectory-line", "vector-arrow"]),
            &set(&["concrete", "engineered-bamboo"]),
        )
        .unwrap();

        let kakao = include_str!("../../docs/samples/kakao-demo.json");
        validate(
            &parse(kakao).unwrap(),
            &set(&["box", "vector-arrow"]),
            &set(&[]),
        )
        .unwrap();
    }

    #[test]
    fn view_mode_dan_source_opsional_valid() {
        let mut v = parse(FALLBACK).unwrap();
        v["metadata"]["view_mode"] = json!("2d_chart");
        v["components"][0]["source_id"] = json!("src-1");
        v["components"][0]["is_verified"] = json!(true);
        v["components"][0]["param_sources"] = json!({
            "size": { "source_id": "src-1", "is_verified": true }
        });
        validate(&v, &comps(), &set(&["rubber"])).unwrap();
    }
}
