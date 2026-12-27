# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | **Bahasa Indonesia** | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex, dan agy dalam satu jendela kecil.** Tutup jendelanya, mereka tetap bekerja.

![Lico](../assets/lico-demo.gif)

## Mulai

Unduh program Linux dari [Releases](https://github.com/abysslover/lico/releases), lalu:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Tekan **+**, pilih agen, lalu ketik.

## Biarkan satu agen bertanya kepada agen lain

Ketik `@` dan namanya. Tab **Call** menampilkan percakapan mereka.

![Biarkan satu agen bertanya kepada agen lain](../assets/call.gif)

## Putuskan dengan memilih opsi

Agen yang memerlukan keputusan Anda menaruh kartu di Dasbor.

![Putuskan dengan memilih opsi](../assets/card.png)

## Temukan percakapan lama

Klik kaca pembesar dan ketik satu kata.

![Temukan percakapan lama](../assets/search.gif)

## Lihat pemakaian Anda

![Lihat pemakaian Anda](../assets/usage.png)

## Gunakan model lokal

Lico menemukan server bergaya Ollama dan OpenAI, di komputer ini atau lewat SSH. Pilih satu dan mulailah berbicara.

## Gunakan dari skrip

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## Selengkapnya

| Saya ingin | Baca |
|---|---|
| mengenal setiap layar | [Panduan](../manual_end_to_end.md) |
| tahu apa yang dilakukan dan tidak pernah dilakukan Lico dengan akun saya | [Tentang Lico](../about.md) |
| membangunnya sendiri | [Tentang Lico](../about.md#build) |
| melihat apa yang berubah | [Catatan perubahan](../../CHANGELOG.md) |
| membantu | [Berkontribusi](../../CONTRIBUTING.md) / [Sponsor](https://github.com/sponsors/abysslover) |

Lico menjalankan program milik tiap penyedia tanpa mengubahnya, seperti `tmux` menjalankan `bash`. Lico tidak pernah mengakali batas pemakaian atau ketentuan penyedia.

[MIT](../../LICENSE). Proyek independen; nama penyedia tidak berarti dukungan dari mereka.
