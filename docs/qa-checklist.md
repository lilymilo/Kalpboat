# QA Checklist (Rici)

Pakai Git Bash. Isi variabel dulu (anon key, BUKAN service_role):
```bash
SUPA=https://xxxx.supabase.co
ANON=<anon key>
API=http://localhost:8080
curl -s "$SUPA/auth/v1/signup" -H "apikey: $ANON" -H "Content-Type: application/json" -d '{"email":"qa@example.com","password":"rahasia123"}'
TOKEN=$(curl -s "$SUPA/auth/v1/token?grant_type=password" -H "apikey: $ANON" -H "Content-Type: application/json" -d '{"email":"qa@example.com","password":"rahasia123"}' | sed 's/.*"access_token":"\([^"]*\)".*/\1/')
A="Authorization: Bearer $TOKEN"; J="Content-Type: application/json"
```
Siapkan chronicle dan branch:
```bash
USER_ID=$(curl -s "$SUPA/auth/v1/user" -H "apikey: $ANON" -H "$A" | sed 's/^{"id":"\([^"]*\)".*/\1/')
curl -s "$SUPA/rest/v1/chronicles" -H "apikey: $ANON" -H "$A" -H "$J" -H "Prefer: return=representation" -d "{\"owner_id\":\"$USER_ID\",\"title\":\"QA\",\"subject\":\"fisika\",\"is_public\":true}"
CID=<id chronicle dari hasil di atas>
curl -s "$SUPA/rest/v1/branches?chronicle_id=eq.$CID" -H "apikey: $ANON" -H "$A"
BID=<id branch main>
```

## Skenario positif
| No | Skenario | Perintah | Harapan |
|---|---|---|---|
| P1 | Server hidup | `curl $API/health` | `ok` |
| P2 | Katalog | `curl "$SUPA/rest/v1/components?select=slug" -H "apikey: $ANON"` | 15 slug |
| P3 | Upload CSV | `curl $API/upload-process -H "$A" -F file=@docs/test-data/gerak-parabola.csv` | 201, ada `upload_id` |
| P4 | AI dari upload | `curl $API/ai-assemble -H "$A" -H "$J" -d '{"upload_id":"<id P3>"}'` | 200, `is_fallback:false` |
| P5 | AI dari teks | `curl $API/ai-assemble -H "$A" -H "$J" -d '{"text":"Bola dilempar 20 m/s sudut 30 derajat"}'` | 200, ada `scene_json` |
| P6 | Simpan anchor | lihat blok di bawah | 201, `sha256_hash` 64 karakter |
| P7 | Fork | `curl $API/fork-branch -H "$A" -H "$J" -d "{\"source_branch_id\":\"$BID\",\"chronicle_id\":\"$CID\",\"new_branch_name\":\"coba\"}"` | 201, anchor tersalin |

```bash
curl $API/create-anchor -H "$A" -H "$J" -d "{\"branch_id\":\"$BID\",\"message\":\"v1\",\"status_label\":\"Illustrative (AI-Assisted Draft)\",\"scene_json\":$(cat docs/samples/parabola-demo.json)}"
```

## Skenario negatif
| No | Skenario | Perintah | Harapan |
|---|---|---|---|
| N1 | Tanpa token | `curl -i $API/ai-assemble -H "$J" -d '{"text":"a"}'` | 401 |
| N2 | Body kosong | `curl -i $API/ai-assemble -H "$A" -H "$J" -d '{}'` | 400 |
| N3 | Bukan sains | `... -d '{"text":"Resep nasi goreng: nasi, bawang, telur"}'` ke `/ai-assemble` | `error.code = UNSUPPORTED_CONTENT` |
| N4 | File > 5MB | `head -c 6000000 /dev/zero > big.csv; curl -i $API/upload-process -H "$A" -F file=@big.csv` | 413 |
| N5 | Tipe salah | `curl -i $API/upload-process -H "$A" -F file=@README.md` | 400 |
| N6 | PDF palsu | `echo abc > x.pdf; curl -i $API/upload-process -H "$A" -F file=@x.pdf` | 400 |
| N7 | Slug karangan | P6 dengan `"component":"dragon"` | 400 `INVALID_SCENE` |
| N8 | Nama branch ganda | P7 dua kali | 409 |
| N9 | Kuota | panggil P5 sampai 11 kali sehari | ke-11: 429 |
| N10 | Anchor di branch orang lain | P6 pakai token akun kedua | 403 |
| N11 | Ubah role sendiri | `curl -i -X PATCH "$SUPA/rest/v1/profiles?id=eq.$USER_ID" -H "apikey: $ANON" -H "$A" -H "$J" -d '{"role":"admin"}'` | ditolak |
| N12 | Insert anchor langsung | `POST $SUPA/rest/v1/anchors` pakai token user | ditolak |
| N13 | Fallback | isi `AI_API_KEY` salah, restart, P5 | 200, `is_fallback:true` |
