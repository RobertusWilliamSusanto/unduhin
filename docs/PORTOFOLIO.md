# Portofolio & Studi Kasus: `unduhin` (Local-First Media Converter)

> **Catatan Legal:** Gunakan `unduhin` hanya untuk konten milik sendiri, berlisensi terbuka/Creative Commons, domain publik, atau dengan izin pemilik hak cipta.
> **Catatan Deployment Demo:** Mode demo statis (`dist-demo/`) dapat di-host di Vercel Hobby khusus **penggunaan pribadi / non-komersial** (`PERLU VERIFIKASI` syarat terkini di [vercel.com/legal/terms](https://vercel.com/legal/terms)).

---

## 1. Kerangka Studi Kasus
- **Masalah:** Situs converter online dipenuhi iklan agresif, pelacak, dan risiko malware, sementara hosting *downloader* di cloud terkena blokir anti-bot IP datacenter dan butuh proxy berbayar.
- **Keputusan Arsitektur:**
  - **Local-First (`127.0.0.1`):** Engine `yt-dlp` + `FFmpeg` + `Deno` berjalan di perangkat pengguna (budget **Rp0**), akses HP opsional lewat **Tailscale Serve** (tanpa Funnel/port terbuka).
  - **Keamanan Berlapis:** Profil validasi `WEB_YOUTUBE_STRICT` (`https`, allowlist host, `not ip.is_global`, `allowed_extractors=["^youtube$"]`), token sesi `HttpOnly` + `hmac.compare_digest`, CSRF + `Origin`/`Host` allowlist, CSP ketat tanpa `unsafe-inline`, dan FFmpeg `-protocol_whitelist file,pipe`.
  - **PWA & Offline L1/L2:** UI "Lite Glass" tanpa aset/font eksternal, status real-time via TLS handshake + histeresis, konversi file lokal offline.
- **Metrik Terukur (dari repo `feat/ui-v2`):**
  - Total suite uji: `250+` unit/security/UI test offline hijau, `ruff` + `mypy --strict` + `bandit` + `pip-audit` bersih.
  - Aset UI produksi: `< 20 KB` gzip, `0` request eksternal, `0` dependensi frontend.

---

## 2. Panduan Screenshot & Video Demo (45–60 Detik)
- **Folder Aset Besar (di-gitignore):** Simpan screenshot mentah, video, dan laporan Lighthouse di `artifacts/` agar repo tetap ringan.
- **Skenario Screenshot:** (1) Desktop Dark `1280x800` Online; (2) Desktop Light `1280x800`; (3) Mobile `390x844` dengan simulasi Offline; (4) Panel Pengaturan (Tema/Efek).
- **Naskah Video (45–60 dtk):**
  - `0–10s`: Masalah situs converter beriklan -> buka `unduhin` lokal (`127.0.0.1`).
  - `10–25s`: Tunjukkan sidebar, status real-time Online -> simulasi Offline, lalu pindah ke Konversi File.
  - `25–45s`: Tunjukkan progres 4 tahap, kontrol Tema/Efek *Lite Glass*, dan responsif mobile.
  - `45–60s`: Ringkasan arsitektur (Rp0, zero telemetry, CSP ketat) + catatan legal.
- **Tips Performa Portofolio:** Gunakan gambar poster statis dan muat GIF/WebM saat diklik (*click-to-load*), hindari *autoplay embed* berat agar skor Lighthouse portofolio tetap optimal.
