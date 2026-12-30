# KALPBOAT - Catatan Lanjutan (handoff)

Tulis ulang status di sini tiap tahap. Kalau pindah akun: upload file ini + `panduan_prompt...md` + zip proyek.

## Keputusan
- Repo: https://github.com/lilymilo/Kalpboat.git , branch `feat/backend-database`. Jangan sentuh `main`.
- Backend: **Rust (Axum)** (jawaban Davin: "katanya rust nanti").
- AI: **Gemini API** (asumsi Claude, belum dikonfirmasi), model `gemini-3.8-flash`, bisa diganti via `GEMINI_MODEL`.
- Sesi ini tidak bisa push ke GitHub (akun belum tertaut). Commit lokal, Davin yang push.

## Status
- [x] Prompt #0: clone + branch (repo awal cuma README.md)
- [x] Prompt #1: schema.sql, seed.sql (diuji di Postgres 16 lokal dengan stub auth/storage)
- [x] Prompt #2: scene-schema.json, api-contract.md, samples (valid terhadap skema)
- [x] Prompt #3: ai-prompt.md, ai-test-cases.md (belum dites ke Gemini asli)
- [ ] Prompt #4: backend Rust
- [ ] Prompt #5: .gitignore, .env.example, CSV, qa-checklist.md
