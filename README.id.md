# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | **Bahasa Indonesia** | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

Workbench desktop native super ringan untuk mengelola alur kerja agen CLI (`v0.10.99`)

**Lico** adalah workbench desktop native yang ringan untuk memantau dan mengelola agen koding CLI yang berjalan lama (seperti Claude Code, Codex, dan `agy`) di berbagai folder, akun, dan mesin jarak jauh dari satu jendela.

Lico tidak dirancang menjadi IDE besar, runtime browser tertanam (Electron / WebView), atau penjadwal cloud. Layaknya `tmux` di bawah `bash`, Lico menjalankan biner CLI resmi tiap penyedia tanpa modifikasi sambil menyatukan konteks, persetujuan, status, dan pencarian.

![Lico Demo](doc/assets/lico-demo.gif)

## Fitur Utama

- **Pemisahan Eksekusi dan Tampilan:** Host sesi latar belakang (`lico host`) menangani proses agen, pengaliran output, dan log peristiwa permanen secara terpisah dari jendela GUI. Menutup atau menyembunyikan `lico gui` tidak menghentikan tugas yang sedang berjalan.
- **Biner Tunggal Rust Super Ringan:** Klien native yang digambar langsung tanpa WebView tertanam dalam satu biner (`lico`).
  - RSS jendela diam (idle): sekitar `~26 MiB` (host `~11 MiB`, target `< 50 MiB`)
  - Tambahan memori saat skala 10 → 100 sesi latar belakang: `< +1 MiB` (anggaran `<= +10 MiB`)
  - Build rilis yang identik byte-demi-byte (reproducible) di antara dua klon bersih
- **Kolaborasi Multi-Agen & Kontrol Jarak Jauh:**
  - Pengelolaan direktori lokal, Git worktree, dan sesi SSH jarak jauh
  - Call Rooms, penyebutan konteks bersama `@AgentName`, dan pembuatan sesi lintas penyedia
  - Pelacakan token & kuota real-time (5 jam dan mingguan 7 hari), persetujuan, serta mode izin
  - GUI (`lico gui`), CLI (`lico`), HTTP loopback (`/v1`), dan alat MCP loopback berbagi kontrak host yang sama
- **Keputusan lewat kartu di Dashboard:** Saat agen membutuhkan pilihan Anda, pertanyaannya tidak terkubur di dalam percakapan: agen menaruh kartu keputusan di Dashboard, berisi latar belakang, kelebihan dan kekurangan setiap pilihan, serta rekomendasinya. Jawaban Anda sampai sebagai pesan ke agen yang bertanya, lalu pekerjaan berlanjut.
- **Model lokal, di komputer ini atau lewat SSH:** Lico mencari server model dengan antarmuka Ollama atau OpenAI di komputer ini atau di komputer lain dalam konfigurasi SSH Anda. Pilih satu dan percakapan pun dimulai. Untuk komputer lain, Lico membuat sendiri terowongan SSH dan catatan percakapan disimpan di komputer tersebut. Server di komputer lain yang meminta kunci belum didukung.
- **Pencarian Riwayat Lokal Berbasis Indeks:** Gunakan ikon kaca pembesar atau `lico find WORDS` untuk mencari seluruh percakapan Claude, Codex, dan `agy` (judul, folder, pesan) menggunakan FM-index lokal berprioritas terendah di latar belakang (pecahan 32 MiB untuk riwayat > 64 MiB), serta pencarian mesin jarak jauh lewat `--ssh-host HOST` di dalam koneksi SSH (batas 8 detik).
- **Autentikasi Resmi & Isolasi Akun Ketat:** Hanya memakai alur login resmi penyedia dan menyimpan rahasia aplikasi hanya di keyring OS (fail closed tanpa fallback teks biasa). Mengubah akun default tidak memengaruhi tugas yang sedang berjalan, dan tidak pernah otomatis berpindah akun atau mode berbayar saat kuota habis atau terjadi galat.

## Platform yang Didukung

- **Linux:** Didukung lebih dulu
- **Windows:** Direncanakan menyusul di atas kontrak host dan protokol yang sama

## Instalasi & Penggunaan

### Prasyarat

- CLI resmi penyedia (`claude`, `codex`, dll.) harus dipasang secara terpisah.
- Membutuhkan toolchain Rust (`cargo`) untuk build dari kode sumber.

### Unduh rilis

Biner untuk Linux x86_64 tersedia di [Releases](https://github.com/abysslover/lico/releases). Rust tidak diperlukan; dibutuhkan glibc 2.35 atau lebih baru (misalnya Ubuntu 22.04 atau lebih baru). Rilis bisa lebih lama daripada kode sumber: versi yang tertulis di halaman ini adalah versi kode sumber.

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### Build dari Kode Sumber

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### Perintah Utama

- `lico` : Menjalankan workbench desktop (otomatis memulai `lico host` bila perlu)
- `lico gui` : Selalu meluncurkan GUI workbench
- `lico help` : Menampilkan seluruh perintah
- `lico status` / `lico capabilities` : Memeriksa status dan kapabilitas host lokal
- `lico find WORDS` : Mencari seluruh percakapan lokal (`--ssh-host HOST` untuk mesin jarak jauh)

### Verifikasi Reproducible Build

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## Peta Dokumentasi Proyek

- Catatan perubahan: [CHANGELOG.md](CHANGELOG.md)
- Spesifikasi produk: [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- Peta jalan: [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- Panduan menyeluruh: [manual_end_to_end.md](doc/manual_end_to_end.md)
- Referensi build host: [src/host/README.md](src/host/README.md)
- Status saat ini: [PLAN.md](PLAN.md)
- Panduan kontribusi: [CONTRIBUTING.md](CONTRIBUTING.md)

## Dukung Lico

Lico adalah proyek sumber terbuka independen berlisensi MIT yang dibangun tanpa Electron atau WebView.

Jika Lico menghemat waktu Anda saat mengelola Claude Code, Codex, atau alur kerja CLI multi-agen, pertimbangkan untuk mensponsori pengembangannya. Dukungan digunakan langsung untuk pemeliharaan rutin, build lintas platform, dan biaya API LLM untuk pengujian multi-agen.

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## Lisensi

[MIT License](LICENSE)

Lico adalah proyek sumber terbuka independen. Nama penyedia yang disebutkan hanya untuk mengidentifikasi integrasi yang didukung dan tidak berarti dukungan resmi.
