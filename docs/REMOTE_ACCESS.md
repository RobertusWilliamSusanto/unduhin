# Panduan Akses Jarak Jauh Opsional (HP / Desktop Lain via Tailscale Serve)

> **Default:** `unduhin` berjalan **lokal di komputer Anda (`127.0.0.1`)** tanpa Tailscale.
> Panduan ini hanya untuk pengguna yang ingin mengakses `unduhin` dari HP secara **privat** dan **gratis (Rp0)** menggunakan **Tailscale Serve**.

---

## 1. Syarat & Aturan Keamanan
1. **Tailscale Personal (Gratis, Non-Komersial):** Hanya untuk penggunaan pribadi/keluarga (maks 6 pengguna di tailnet).
2. **DILARANG memakai Tailscale Funnel:** Funnel membuka server Anda ke internet publik. Selalu gunakan **Tailscale Serve** (hanya perangkat di dalam tailnet pribadi Anda).
3. **Gunakan Nama Host Netral:** Sertifikat `*.ts.net` dicatat di log *Certificate Transparency* publik. Beri nama komputer yang netral (misalnya `media-box` atau `node-01`), **jangan** gunakan nama lengkap atau data pribadi.
4. **Komputer Host Harus Menyala:** Karena proses unduhan berjalan di komputer utama Anda, komputer harus menyala dan tidak dalam mode *sleep*.

## 2. Langkah Setup Konseptual
1. Instal **Tailscale** secara manual di komputer host (Windows) dan di HP (Android/iOS), lalu masuk dengan akun pribadi yang sama.
2. Di [Tailscale Admin Console](https://login.tailscale.com/admin/dns), aktifkan **MagicDNS** dan **HTTPS Certificates**.
3. Catat nama host Tailscale komputer Anda (misalnya `media-box.tail1234.ts.net`).
4. Konfigurasikan variabel lingkungan sebelum menjalankan Web Edition:
   ```powershell
   $env:UNDUHIN_TAILSCALE_HOST = "media-box.tail1234.ts.net"
   ```
5. Jalankan `unduhin` Web Edition di host (tetap bind ke `127.0.0.1:8000`).
6. Jalankan **Tailscale Serve** (BUKAN Funnel) untuk mem-proxy HTTPS ke `127.0.0.1:8000`:
   ```powershell
   tailscale serve --bg http://127.0.0.1:8000
   ```
7. Buka `https://media-box.tail1234.ts.net/#token=<TOKEN_SESI>` di browser HP Anda.

## 3. Jika HP Hilang / Dicuri
1. Di komputer host atau sesi aktif, klik **Revoke** (`POST /api/auth/revoke`) untuk membatalkan semua sesi.
2. Buka Tailscale Admin Console dan hapus (*Remove*) perangkat HP tersebut dari tailnet Anda.
