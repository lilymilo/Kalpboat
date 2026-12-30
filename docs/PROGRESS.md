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
- [x] Prompt #4: backend Rust di backend/ (6 unit test lulus, smoke test pakai server tiruan)
- [x] Prompt #5: .gitignore, .env.example, CSV, qa-checklist.md

## Belum dites
- Supabase asli (SQL baru diuji di Postgres lokal dengan stub).
- Gemini asli (nama model, kualitas hasil, 3 test case di `ai-test-cases.md`).
- Perintah curl di `qa-checklist.md`.

## Langkah Davin berikutnya
1. Push commit (lihat instruksi chat: file `.bundle`).
2. Jalankan `schema.sql` lalu `seed.sql` di Supabase SQL Editor.
3. Isi `.env`, `cargo run` di `backend/`, kerjakan `docs/qa-checklist.md`.
4. Konfirmasi ke tim: Rust + Gemini sudah benar?
5. Kirim `docs/api-contract.md`, `scene-schema.json`, `samples/` ke Revand dan Ahza.
6. PR ke `main` dibuat manual setelah review Revand.

## Keputusan desain yang perlu diketahui tim
- anchors/uploads/kuota hanya ditulis backend; frontend tidak bisa insert langsung.
- Label `Data-Bound & Verified` hanya boleh diberikan pemilik chronicle (belum ada verifikasi otomatis).
- Chronicle `Restricted` tidak bisa di-fork orang lain.
- Kuota 10/hari dihitung zona Asia/Jakarta, termasuk request yang jatuh ke fallback.

## Cara push (di laptop, file bundle ada di Downloads)
```
cd C:\projeklomba\Kalpboat
git fetch origin
git checkout feat/backend-database
git pull --ff-only "%USERPROFILE%\Downloads\kalpboat-backend.bundle" feat/backend-database
git push origin feat/backend-database
```
Perintah di atas untuk Command Prompt. Di PowerShell ganti `%USERPROFILE%` dengan `$env:USERPROFILE`.
Folder belum ada? `git clone https://github.com/lilymilo/Kalpboat.git C:\projeklomba\Kalpboat` dulu.

## Untuk akun lain
Upload file ini + `kalpboat-proyek.zip`, lalu tulis: "Baca CATATAN-LANJUTAN.md, lanjutkan."
Semua Prompt #0-#5 sudah dikerjakan; sisa pekerjaan ada di "Belum dites" dan "Langkah Davin berikutnya".
