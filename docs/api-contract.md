# Kontrak API KALPBOAT (MVP)

Untuk Revand dan Ahza. Format scene: `docs/scene-schema.json`, contoh: `docs/samples/`.

## Dua jalur
| Jalur | Dipakai untuk | Base URL |
|---|---|---|
| Supabase Client SDK (`supabase-js`) | Auth, katalog, chronicle, codex, baca branch/anchor | `SUPABASE_URL` + anon key |
| Backend Rust | upload-process, ai-assemble, create-anchor, fork-branch | `http://localhost:8080` |

Semua endpoint backend wajib header `Authorization: Bearer <access_token>` dari Supabase Auth.
`service_role` key hanya ada di server, tidak pernah di frontend.

Format error backend:
```json
{ "error": { "code": "QUOTA_EXCEEDED", "message": "Kuota AI harian habis (10/hari)." } }
```
| HTTP | code |
|---|---|
| 400 | `BAD_REQUEST`, `INVALID_SCENE` |
| 401 | `UNAUTHORIZED` |
| 403 | `FORBIDDEN` |
| 404 | `NOT_FOUND` |
| 409 | `CONFLICT` (nama branch sudah ada) |
| 413 | `FILE_TOO_LARGE` |
| 429 | `QUOTA_EXCEEDED` |
| 500 / 502 | `INTERNAL`, `UPSTREAM` |

## 1. Auth (SDK)
```js
await supabase.auth.signUp({ email, password, options: { data: { full_name: "Davin" } } });
await supabase.auth.signInWithPassword({ email, password });
await supabase.auth.signOut();
```
Request REST register: `POST /auth/v1/signup`
```json
{ "email": "davin@example.com", "password": "rahasia123", "data": { "full_name": "Davin" } }
```
Sukses login (dipotong):
```json
{ "access_token": "eyJ...", "token_type": "bearer", "expires_in": 3600, "user": { "id": "uuid", "email": "davin@example.com" } }
```
Error (bentuk pesan ditentukan Supabase):
```json
{ "code": 400, "error_code": "invalid_credentials", "msg": "Invalid login credentials" }
```
Logout: sukses `204` tanpa body; token salah menghasilkan `401`.

Catatan: kalau "Confirm email" aktif di Supabase, signup belum mengembalikan token.

## 2. Katalog (SDK)
```js
const { data: components } = await supabase.from("components").select("*");
const { data: materials } = await supabase.from("materials").select("*");
```
```json
[ { "slug": "sphere", "name": "Bola", "category": "umum", "geometry_type": "sphere", "default_params": { "radius": 0.5 } } ]
```
Error:
```json
{ "code": "PGRST205", "message": "Could not find the table in the schema cache" }
```

## 3. Chronicle (SDK)
Buat (branch `main` otomatis terbentuk):
```js
await supabase.from("chronicles")
  .insert({ owner_id: user.id, title: "Parabola", subject: "fisika", license: "CC-BY 4.0", is_public: true })
  .select().single();
```
Daftar dan detail:
```js
await supabase.from("chronicles").select("*").order("updated_at", { ascending: false });
await supabase.from("chronicles").select("*, codex_entries(*), branches(*)").eq("id", id).single();
```
Sukses:
```json
{ "id": "uuid", "title": "Parabola", "subject": "fisika", "is_public": true,
  "codex_entries": [ { "term": "apoapsis", "simple_explanation": "titik terjauh" } ],
  "branches": [ { "id": "uuid", "name": "main", "is_prime_line": true } ] }
```
Error (melanggar RLS):
```json
{ "code": "42501", "message": "new row violates row-level security policy for table \"chronicles\"" }
```
Anchor terakhir sebuah branch:
```js
await supabase.from("anchors").select("*").eq("branch_id", id).order("created_at", { ascending: false }).limit(1);
```

## 4. `POST /fork-branch`
Membuat branch baru dan menyalin anchor terakhir branch sumber. `chronicle_id` = chronicle tujuan: chronicle asal (kalau publik) atau milik sendiri. Lisensi `Restricted` hanya bisa di-fork pemiliknya.
```json
{ "source_branch_id": "uuid", "chronicle_id": "uuid", "new_branch_name": "eksperimen-sudut-60" }
```
`201`:
```json
{ "branch": { "id": "uuid", "name": "eksperimen-sudut-60", "parent_branch_id": "uuid" }, "anchor": { "id": "uuid", "sha256_hash": "..." } }
```
`anchor` bernilai `null` kalau branch sumber belum punya anchor. Error `409`:
```json
{ "error": { "code": "CONFLICT", "message": "Nama branch sudah dipakai." } }
```

## 5. `POST /create-anchor`
```json
{ "branch_id": "uuid", "message": "Versi awal", "status_label": "Illustrative (AI-Assisted Draft)", "scene_json": { "metadata": {}, "components": [] } }
```
`scene_json` harus lolos skema (contoh di atas sengaja dipendekkan). `metadata.status_label` di dalam scene disamakan server dengan `status_label`.
Yang boleh menulis: pemilik chronicle atau pembuat branch. `Data-Bound & Verified` hanya pemilik chronicle.

`201`:
```json
{ "anchor": { "id": "uuid", "branch_id": "uuid", "sha256_hash": "64 hex", "created_at": "2026-12-30T07:00:00.000000+00:00" } }
```
`400`:
```json
{ "error": { "code": "INVALID_SCENE", "message": "slug component tidak dikenal: dragon" } }
```
Hash = SHA-256 dari `branch_id + JSON(scene_json) + timestamp`. JSON ringkas dengan key urut abjad, timestamp `YYYY-MM-DDTHH:MM:SS.ffffffZ` (UTC, sama dengan `created_at`).

## 6. `POST /upload-process` (multipart/form-data)
Field: `file` (PDF/CSV, maks 5 MB), `chronicle_id` (opsional, milik sendiri).

`201`:
```json
{ "upload_id": "uuid", "file_name": "gerak-parabola.csv", "file_type": "csv", "preview": "CSV: 11 baris, kolom: waktu_detik, ..." }
```
`413`:
```json
{ "error": { "code": "FILE_TOO_LARGE", "message": "Ukuran file maksimal 5 MB." } }
```
PDF hasil scan (gambar) tidak punya teks dan ditolak `400`.

## 7. `POST /ai-assemble`
Isi salah satu: `upload_id` atau `text`.
```json
{ "text": "Bola dilempar 10 m/s dengan sudut 45 derajat." }
```
`200` (AI berhasil):
```json
{ "scene_json": { "metadata": {}, "components": [] }, "is_fallback": false }
```
`200` (AI gagal, contoh cadangan parabola):
```json
{ "scene_json": { "metadata": {}, "components": [] }, "is_fallback": true, "warning": "AI tidak tersedia, menampilkan contoh." }
```
`200` (materi tidak didukung):
```json
{ "error": { "code": "UNSUPPORTED_CONTENT", "message": "Maaf, ..." }, "is_fallback": false }
```
`429`:
```json
{ "error": { "code": "QUOTA_EXCEEDED", "message": "Kuota AI harian habis (10/hari)." } }
```
Frontend: cek dulu `error`, lalu `is_fallback` (tampilkan banner), baru render `scene_json`.
`ai-assemble` tidak menyimpan anchor. Simpan lewat `/create-anchor`.

## Catatan render
- Rotasi dalam derajat, posisi dalam meter, Y ke atas.
- `component` menentukan bentuk, `material.color_hex` menentukan warna.
- `params` berisi angka input; slider dengan `id` sama dengan nama param mengubah param itu, rumus dihitung di frontend.
- `visual_exaggeration` di demo jembatan: kalikan simpangan kurva dengan angka ini supaya lendutan 0,39 cm terlihat.
