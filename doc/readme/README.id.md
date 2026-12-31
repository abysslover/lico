# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | **Bahasa Indonesia** | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex, dan agy dalam satu jendela kecil Pure Rust.** Tutup jendelanya, mereka tetap bekerja — di Linux dan Windows 11.

![Lico](../assets/lico-demo.gif)

## Mulai

Unduh biner Linux dari [Releases](https://github.com/abysslover/lico/releases) (atau bangun dari sumber di Linux dan Windows 11 — lihat [Tentang Lico](../about.md#build)), lalu:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Tekan **+**, pilih agen, lalu ketik. CLI penyedia belum terpasang? Lico memasangnya sesuai permintaan di folder home Anda, dan UI Inggris / Korea dapat diganti sekali klik.

## Biarkan satu agen bertanya kepada agen lain

Ketik `@` dan namanya. Tab khusus **Relay** menampilkan percakapan mereka, dan kontrol **Broadcast** / **Fleet** yang Anda setujui dapat menjeda, memperbarui, atau melanjutkan sesi bersama.

![Biarkan satu agen bertanya kepada agen lain](../assets/call.gif)

## Putuskan di Dasbor — atau lanjutkan dengan mode Otomatis

Agen yang memerlukan pilihan Anda menaruh kartu di **Dashboard** berisi pro, kontra, dan rekomendasi. Nyalakan mode **Automatic** saat Anda pergi: Lico memilih rekomendasi, melacak tren manual vs otomatis, dan Anda bisa meninjau atau mengubahnya nanti.

![Putuskan di Dasbor — atau lanjutkan dengan mode Otomatis](../assets/card.gif)

## Temukan percakapan lama seketika

Buka tab **Search** dan ketik satu kata. Indeks lokal langsung mencari di obrolan utama, relay antar-agen, dan sub-agen — bahkan setelah log penyedia kedaluwarsa.

![Temukan percakapan lama seketika](../assets/search.gif)

## Lihat pemakaian Anda

Pantau token harian, mingguan, dan bulanan untuk Claude, Codex, dan agy di satu layar lokal.

![Lihat pemakaian Anda](../assets/usage.png)

## Dirancang untuk pekerjaan panjang

- **Konteks baru mulus**: percakapan panjang berpindah ke konteks segar tanpa kompresi dan tanpa kehilangan tugas latar belakang, swarm, atau antrean pesan.
- **Dikte suara sesuai permintaan (Voice)**: aktifkan ikon telepon untuk streaming STT lokal ke editor (kelas `[voice]` + perintah bebas genggam `send`/`clear`/`undo`, nol RSS diam).
- **Katalog lokal bawaan**: cari proyek terdaftar dan akar pindai secara instan lewat `lico catalog list` / `find` tanpa pengaturan (atau hubungkan `~/.config/lico/catalog.json`).
- **Gambar asli**: tempel atau seret PNG, JPEG, WebP, atau GIF dengan token inline dan pratinjau hover.
- **Model lokal**: temukan server kompatibel Ollama dan OpenAI di komputer ini atau lewat SSH.
- **Khusus keyring OS**: bagikan entri keyring pilihan (seperti `gh`, dengan pembaruan otomatis di sisi host) per akun tanpa token teks biasa.

## Gunakan dari skrip

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## Selengkapnya

| Saya ingin | Baca |
|---|---|
| mengenal setiap layar | [Panduan](../manual_end_to_end.md) |
| tahu apa yang dilakukan dan tidak pernah dilakukan Lico dengan akun saya | [Tentang Lico](../about.md) |
| membangunnya sendiri (Linux / Windows 11) | [Tentang Lico](../about.md#build) |
| melihat apa yang berubah | [Catatan perubahan](../../CHANGELOG.md) |
| membantu | [Berkontribusi](../../CONTRIBUTING.md) / [Sponsor](https://github.com/sponsors/abysslover) |

Lico menjalankan program milik tiap penyedia tanpa mengubahnya, seperti `tmux` menjalankan `bash`. Lico tidak pernah mengakali batas pemakaian atau ketentuan penyedia.

[MIT](../../LICENSE). Proyek independen; nama penyedia tidak berarti dukungan dari mereka.
