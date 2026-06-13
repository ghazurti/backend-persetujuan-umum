# Khanza Persetujuan Umum Rust API

Endpoint upload foto persetujuan umum dari Flutter.

## Jalankan

```bash
cp .env.example .env
cargo run
```

## Endpoint

```http
POST http://localhost:8080/persetujuan-umum/foto
Content-Type: multipart/form-data
```

Field:
- `no_surat` contoh `PSU20260312001`
- `image` file jpeg/png

Response sukses:

```json
{
  "success": true,
  "message": "foto tersimpan",
  "photo_path": "pages/upload/PSU20260312001.jpeg"
}
```

## Test curl

```bash
curl -X POST http://localhost:8080/persetujuan-umum/foto \
  -F "no_surat=PSU20260312001" \
  -F "image=@/path/foto.jpeg"
```

## Catatan Khanza

API insert/update tabel:

```sql
surat_persetujuan_umum_pembuat_pernyataan(no_surat, photo)
```

Path photo disimpan format lama Khanza:

```text
pages/upload/<no_surat>.jpeg
```
