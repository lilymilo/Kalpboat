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

## 1. Auth & Profil (SDK)
```js
await supabase.auth.signUp({ email, password, options: { data: { full_name: "Davin" } } });
await supabase.auth.signInWithPassword({ email, password });
await supabase.auth.signOut();
// Update profil tambahan (kolom institution dan orcid)
await supabase.from("profiles").update({ institution: "ITB", orcid: "0000-0000-0000-0000" }).eq("id", user.id);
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

## 3. Chronicle & Codex (SDK)
Buat (branch `main` otomatis terbentuk). Nilai `license`: `'CC-BY 4.0'`, `'CC-BY-NC'`, `'CC-BY-NC-SA'`, `'MIT'`, `'Apache-2.0'`, atau `'Restricted'`:
```js
await supabase.from("chronicles")
  .insert({
    owner_id: user.id, title: "Parabola", subject: "fisika", license: "CC-BY 4.0",
    is_public: true, is_illustrative_reconstruction: false, disclaimer_text: null
  })
  .select().single();
```
> **Peringatan Lisensi (`CC-BY-NC-SA`):** Konten berlisensi `CC-BY-NC-SA` tidak boleh diadaptasi ke layanan komersial tanpa izin pemilik hak cipta; hanya boleh dirujuk fakta/angkanya dengan atribusi yang jelas.

Daftar, detail, dan filter `codex_entries` berdasarkan `reading_level` (`'dasar'`, `'menengah'`, `'pakar'`):
```js
await supabase.from("chronicles").select("*").order("updated_at", { ascending: false });
await supabase.from("chronicles").select("*, codex_entries(*), branches(*)").eq("id", id).single();
await supabase.from("codex_entries").select("*").eq("chronicle_id", id).eq("reading_level", "dasar");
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

## 3A. Tabel Blueprint v1 (SDK)
Semua operasi di bawah mengikuti RLS (berbasis kepemilikan atau undangan di `chronicle_invites`):

- **Sources (`sources`)** — referensi DOI/URL/halaman per angka/komponen:
```js
await supabase.from("sources").select("*").eq("chronicle_id", cid);
await supabase.from("sources").insert({
  chronicle_id: cid, anchor_id: aid, target_field: "components[0].params.v0_m_s",
  doi_or_url: "https://doi.org/...", page_or_table: "Tabel 1", note: "Data eksperimen", is_verified: true
});
```
- **Undangan Chronicle Privat (`chronicle_invites`)** — hanya dikelola pemilik (`role`: `'viewer'` | `'editor'`):
```js
await supabase.from("chronicle_invites").insert({ chronicle_id: cid, invited_email: "rekan@kampus.ac.id", role: "editor" });
await supabase.from("chronicle_invites").select("*").eq("chronicle_id", cid);
```
- **Laporan Koreksi / Takedown (`reconstruction_reports`)** — publik (`anon`/`authenticated`) bisa kirim laporan (`status` awal `'pending'`); `SELECT`/`UPDATE` hanya pemilik chronicle (`reporter_email` tersembunyi dari publik):
```js
await supabase.from("reconstruction_reports").insert({
  chronicle_id: cid, reporter_name: "Dr. Budi", reporter_email: "budi@lipi.go.id",
  reporter_affiliation: "BRIN", request_type: "correction", reason: "Angka tabel 2 perlu diperbaiki."
});
```
- **Kontributor CRediT (`contributions`)**:
```js
await supabase.from("contributions").select("*, profiles(full_name, institution, orcid)").eq("chronicle_id", cid);
await supabase.from("contributions").insert({ chronicle_id: cid, anchor_id: aid, user_id: user.id, credit_role: "Methodology" });
```
- **Pertanyaan Riset Terbuka (`anomalies`)** — `status`: `'open'`, `'in_progress'`, `'resolved'`:
```js
await supabase.from("anomalies").select("*").eq("chronicle_id", cid).order("created_at", { ascending: false });
await supabase.from("anomalies").insert({ chronicle_id: cid, author_id: user.id, title: "Selisih kurva pada t=2s", description: "..." });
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
{
  "branch_id": "uuid",
  "message": "Versi awal",
  "status_label": "AI-Assisted Draft",
  "is_human_edit": false,
  "scene_json": { "metadata": {}, "components": [] }
}
```
Nilai `status_label` yang valid: `"AI-Assisted Draft"`, `"Human-Reviewed"`, `"Data-Bound & Verified"`.
(Kompatibilitas sementara: jika frontend masih mengirim `"Illustrative (AI-Assisted Draft)"`, server menormalisasikannya menjadi `"AI-Assisted Draft"` dengan log warning.)
`scene_json` harus lolos skema (contoh di atas sengaja dipendekkan). `metadata.status_label` di dalam scene disamakan server dengan `status_label`.
Yang boleh menulis: pemilik chronicle atau pembuat branch. `Data-Bound & Verified` hanya pemilik chronicle. Jika `status_label` bernilai `"Human-Reviewed"` atau `is_human_edit: true`, backend mencatat audit `'human_edited'` ke `ai_audit_logs`.

> **Catatan Hukum (Bukan Bukti Paten):** Anchor adalah sidik jari digital (`SHA-256`) dan cap waktu versi, **BUKAN** bukti prioritas pendaftaran paten resmi (masa tenggang publikasi ilmiah 12 bulan mengikuti **UU No. 65 Tahun 2024**).

`201`:
```json
{
  "anchor": { "id": "uuid", "branch_id": "uuid", "status_label": "AI-Assisted Draft", "sha256_hash": "64 hex", "created_at": "2026-12-30T07:00:00.000000+00:00" },
  "disclaimer": "Anchor adalah sidik jari digital dan cap waktu versi, bukan bukti prioritas paten."
}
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
- `metadata.view_mode` menentukan tampilan (`"3d"` default, `"2d_chart"`, atau `"flowchart"`).
- `source_id`, `is_verified`, dan `param_sources` bersifat opsional pada tiap komponen untuk menampilkan status verifikasi sumber per angka.
- Rotasi dalam derajat, posisi dalam meter, Y ke atas.
- `component` menentukan bentuk, `material.color_hex` menentukan warna.
- `params` berisi angka input; slider dengan `id` sama dengan nama param mengubah param itu, rumus dihitung di frontend.
- `visual_exaggeration` di demo jembatan: kalikan simpangan kurva dengan angka ini supaya lendutan 0,39 cm terlihat.
