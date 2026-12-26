# Ruztpi Scanner (`rscan`)

Pemindai dokumen untuk [Ruztpi OS](https://github.com/sutriadi/ruztpi-os) di Raspberry Pi 1 (ARMv6, Alpine):
memindai lewat jaringan, lalu menyimpan PDF, PDF yang bisa dicari (OCR), atau teks.

Dibuat untuk Epson L3250. **Belum diuji dengan pemindai asli.**

## Cara pakai

1. Letakkan dokumen di kaca, tekan **Pindai halaman** (F5). Ulangi untuk halaman berikutnya.
2. Putar, urutkan, atau hapus halaman bila perlu.
3. **Simpan PDF** (Ctrl+S), **Simpan PDF + teks** (Ctrl+O), atau **Simpan teks** (Ctrl+T).

Alamat pemindai diambil dari printer yang terpasang (`lpstat -v`), dicari lewat **Cari** (F3), atau diketik.
Bahasa OCR: Indonesia, Inggris, atau keduanya (lebih lambat).

## Yang diperlukan

`sane-utils sane-backend-epsonds sane-airscan tesseract-ocr font-dejavu`. Tesseract tidak ada di Alpine
armhf; paketnya dibangun di [apkrepo](https://github.com/dev-sutriadi/apkrepo).

Berkas SANE ditulis ke `~/.cache/rscan/sane`, jadi `/etc/sane.d` tidak diubah. Bila epsonds tidak
menemukan pemindai, aktifkan **WSD scan** di halaman web printer; `sane-airscan` memakainya.

## Membangun

```sh
cargo test --locked
sh armv6/build-armv6-musl.sh
```
