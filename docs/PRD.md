# PRD — Stitch Mobile v1.0

_Salah satu dokumen panduan implementasi. Lihat `README.md` untuk ringkasan
arsitektur, dan `.github/workflows/ci.yml` untuk loop CI._

## Ringkasan
Aplikasi Android offline: menggabungkan gambar komik menjadi strip vertikal
panjang gaya webtoon, lalu membagi (split) pada posisi aman — tidak memotong
panel, teks, balon kata, atau wajah.

- Input: ZIP/CBZ, folder (SAF), atau pilih banyak gambar sekaligus
- Output: strip panjang utuh dan/atau potongan siap upload (preset
  Webtoon/Tapas/custom), diekspor sebagai folder atau ZIP
- Stack: Kotlin + Jetpack Compose (UI), Rust (engine, JNI/NDK via cargo-ndk)
- Repo: `stitch-mobile` (GitHub), build & test 100% via GitHub Actions

## Keputusan implementasi (28 Nov 2026)
- **Palet UI**: teal, skema M3 lengkap dark (default) + light; aksen sekunder amber, status merah/amber. Tidak ada ungu.
- **Rilis**: hanya manual oleh pemilik repo lewat `workflow_dispatch` dengan input `version`. Agent dilarang membuat tag atau publish release.
- **Logo final**: file gunting di `assets/logo-src.png` (transparan); ikon adaptive/legacy dan splash di-generate di CI dari file tersebut dengan latar teal `#0F766E`, bukan placeholder. Tidak ada artifacts Play Store (aplikasi pribadi).

## Goals v1
- Import ZIP/CBZ, folder, bulk images; urutan natural-sort + reorder manual
- Stitch vertikal dengan normalisasi lebar, gap, dan warna latar
- Smart split: deteksi otomatis area aman dipotong + koreksi manual di preview
- Ekspor JPEG/WebP (quality adjustable) / PNG, ke folder atau ZIP, dengan
  progress + cancel
- UI profesional Material 3, tema ungu, dark mode default, responsif
  phone/tablet, ID/EN

## Non-Goals v1
- Deteksi balon/teks berbasis ML/OCR; dedupe otomatis slice yang overlap
- Inpainting/typesetting/watermark
- Stitch horizontal, PDF, cloud/sync, animasi (GIF/WebP animasi →
  ambil frame pertama saja)

## Kebutuhan Fungsional
| ID | Kebutuhan | Prioritas | Kriteria terima |
|---|---|---|---|
| FR-01 | Bulk import via SAF `OpenMultipleDocuments` (JPEG/PNG/WebP statis; BMP opsional) | P0 | 100 file campur format masuk semua; file korup dilewati + laporan, tanpa crash |
| FR-02 | Import folder via `ACTION_OPEN_DOCUMENT_TREE` (opsi rekursif) | P0 | Semua gambar terbaca; permission persistable disimpan |
| FR-03 | Import ZIP/CBZ: ekstraksi streaming ke cache, abaikan non-gambar & `__MACOSX` | P0 | Path `../` (zip-slip) ditolak; guard bomb: entri ≤2000, total ekstraksi ≤2 GB |
| FR-04 | Natural sort (`img2` < `img10`), reorder drag-and-drop, hapus item, tombol balik urutan | P0 | Urutan hasil = urutan tampil; reorder stabil di list panjang |
| FR-05 | Tanpa normalisasi lebar: lebar strip = lebar input terbesar, gambar lebih sempit di-center di atas latar; EXIF orientation dihormati | P0 | Tidak ada resize/scale; gambar EXIF-rotated tampil benar |
| FR-06 | Gap antar-gambar 0–200 px + warna latar (putih/hitam/custom) | P1 | Gap muncul sesuai setting; default 0 |
| FR-07 | Engine stitch Rust streaming (tidak menahan strip penuh di RAM), konversi ke sRGB | P0 | Strip 100 MP selesai dengan peak RAM native ≤300 MB |
| FR-08 | Smart split: max tinggi per potongan + deteksi area potong aman (§7), flag potongan berisiko | P0 | Tidak ada potongan > maxH; cut jatuh di gutter bila ada; tanpa gutter → flag risiko |
| FR-09 | Koreksi manual: preview strip + garis cut bisa digeser, dikunci; cut berikutnya mengalir ulang | P0 | Drag cut tervalidasi (≤maxH dari cut sebelumnya); hasil render = preview |
| FR-10 | Mode output: strip utuh / potongan / keduanya; format JPEG/WebP (quality 1–100, default 90) / PNG; nama `prefix_001.ext` (zero-pad) | P0 | Cap format dipatuhi (§8); quality benar-benar memengaruhi ukuran file |
| FR-11 | Ekspor ke folder SAF atau ZIP; render ke temp lalu commit atomik; progress + cancel. Foreground service tidak dipakai (menyebabkan `RemoteServiceException` di perangkat pengguna); job berjalan sebagai coroutine selama aplikasi terbuka. | P0 | Cancel tidak meninggalkan file parsial di folder tujuan; progres dan error terlihat |
| FR-12 | Preview: thumbnail list + overview strip (downsample, render via `BitmapRegionDecoder`/tiling) | P0 | Preview strip 100 MP tidak OOM; zoom & scroll lancar |
| FR-13 | Settings: tema (dark default/light/system), bahasa ID/EN, preset default, quality default; sesi terakhir dipulihkan | P1 | Setting persist (DataStore); reopen app memulihkan daftar + setting |
| FR-14 | Batas ukuran file per potongan (opsional, mis. 2 MB): quality diturunkan bertahap sampai muat | P1 | Potongan ≤ batas; jika gagal di quality minimum → warning |

## Keputusan Default (resolusi pertanyaan terbuka)
1. **Preset default**: panjang **10.000 px**, tanpa batasan lebar
   (diputuskan 27 Nov 2026).
2. **Sensitivitas safe-cut default** (rendah): ambang ketat
   **stddev ≤ 3** dan **energi tepi ≤ 2** (skala 0–255).
3. **HEIC/BMP di v1**: tidak (default `BMP opsional`).

## Algoritma Safe-Cut (§7)
1. Downsample strip ke lebar analitis 512 px (grayscale; alpha 0 dianggap latar).
2. Per baris hitung: stddev luminansi + energi tepi vertikal (Sobel-y rata-rata).
3. Baris "tenang" bila **stddev ≤ ambang** dan **energi tepi ≤ ambang**
   (default: 3 / 2).
4. Gabungkan baris tenang menjadi pita; pita kandidat bila panjang ≥ 6 px
   (resolusi penuh).
5. Untuk target cut ke-i (≈ i×maxH), cari dalam jendela
   `[y_i − min(0.3×maxH, 800px), y_i]` (tidak pernah melebihi maxH): pilih
   pita terdekat ke titik ideal; seri → pita terlebar; potong di tengah pita.
6. Fallback bila tak ada pita: baris berenergi minimum di jendela + flag
   `risk: high` → UI menandai agar user menggeser manual. Keputusan manual
   selalu menang.

## Preset Platform
| Preset | Maks tinggi/potongan | Catatan |
|---|---|---|
| Webtoon | 1280 | Batas upload WEBTOON |
| Tapas | 4000 | ≤2 MB/file & ≤20 MB/episode |
| Long strip | 8000 | Situs baca umum |
| **Default** | **10.000** | Diputuskan 27 Nov 2026 |
| Custom | bebas | Input angka manual |
| Tanpa split | — | Hanya strip utuh (tunduk cap format) |

Lebar tidak pernah dinormalisasi; lebar strip mengikuti input terbesar.

Cap dimensi: JPEG maks 65.535 px/sisi; WebP maks 16.383 px/sisi.

## Milestone
| M | Deliverable | DoD |
|---|---|---|
| M0 | Skeleton repo, JNI hello-world, ci.yml hijau, APK artifact ter-install | Artifact bisa dibuka di perangkat |
| M1 | stitch-core: probe/plan/render + unit test lengkap | cargo test hijau; render fixture benar pixel-per-pixel |
| M2 | Import (ZIP/folder/bulk) + Editor + ekspor dasar | FR-01..07, 10, 11 lolos |
| M3 | Safe-cut analyze + Split Preview interaktif | FR-08, 09, 12 lolos |
| M4 | Settings, tema, i18n, FR-13/14, poles UX | QA manual penuh |
| M5 | Signing + release.yml, tag v1.0.0 | APK release tertanda tangan di GitHub Release |

## Risiko & Mitigasi
| Risiko | Mitigasi |
|---|---|
| OOM strip raksasa | Rendering per-segmen + preview tiling |
| Tanpa build lokal | Core Rust host-testable; commit kecil; fixture deterministik |
| Panic Rust | `catch_unwind` di semua boundary JNI → error JSON |
| Bug drag-drop Reorderable | Pin versi stabil, uji list panjang; fallback tombol naik/turun |
| Drift versi | Pin di version catalog + Cargo.lock; verifikasi Context7 |
| SAF kehilangan akses | Persistable URI permission + re-request flow |
