# Backend KALPBOAT (Rust + Axum)

## Persiapan
1. Install Rust: https://rustup.rs (di Windows ikuti juga permintaan Visual Studio Build Tools).
2. Supabase: SQL Editor > New query > jalankan `backend/supabase/schema.sql`, lalu `seed.sql`.
3. Di root repo: `copy .env.example .env`, isi `SUPABASE_URL` dan `SUPABASE_SERVICE_ROLE_KEY` (Project Settings > API), `AI_API_KEY` (Google AI Studio).

## Jalankan
```
cd backend
cargo run
cargo test
```
Cek: `http://localhost:8080/health` menjawab `ok`.

## Tes di Postman
Ambil token lewat login Supabase (lihat `docs/qa-checklist.md`), pakai sebagai `Bearer Token`. Kontrak: `docs/api-contract.md`.

## Catatan
- `docs/ai-prompt.md`, `scene-schema.json`, dan `parabola-demo.json` ikut dikompilasi: ubah file itu lalu build ulang.
- Request AI yang gagal (fallback) tetap memotong kuota harian.
