# Arsitektur `unduhin`

> **Status Dokumen:** Bagian **1–21** mendokumentasikan arsitektur dan keamanan **Web Edition (Python / FastAPI)** di `src/unduhin/`. Bagian **22** mendokumentasikan arsitektur **Desktop Edition (Tauri v2)** di `apps/desktop/` yang sudah aktif di repositori.
> Keputusan desain awal di [`docs/DESIGN.md`](DESIGN.md) tetap dipertahankan; penyesuaian khusus Web Edition ditandai `[USULAN]`/`[REVISI-*]`, sedangkan implementasi aktual ditandai `[FAKTA dari repo]`.

---

## 1. Tujuan, Non-Tujuan, dan Asumsi

### Tujuan
- `[FAKTA dari repo]` Menyediakan alat pengunduh dan pengonversi media lokal (audio **MP3** dan video **MP4**) memakai `yt-dlp` dan `FFmpeg` tanpa iklan, tanpa pelacakan (*telemetry*), dan tanpa unggahan ke server pihak ketiga.
- `[USULAN]` `[REVISI-F0.2]` Menyediakan antarmuka web lokal (*Web UI* / PWA responsif) yang sangat mudah dipakai oleh pengguna awam non-teknis, berjalan di `127.0.0.1` (*localhost* — alamat jaringan lokal di komputer pengguna sendiri) dengan **budget Rp0** (tanpa biaya berulang), mendukung akses **desktop dan HP** (opsional via Tailscale Serve privat), serta mendukung **mode offline** sejauh secara fisik mungkin.

### Non-Tujuan (Yang Tidak Akan Dibangun)
- `[FAKTA dari repo]` **Bukan layanan publik/cloud:** Mode server publik tanpa autentikasi dan *hardening* (penguatan keamanan) **tidak didukung**.
- `[REVISI-F0.2]` **Tanpa engine di cloud/VPS/serverless:** Engine unduhan tidak boleh di-host di cloud karena IP datacenter diblokir YouTube (*"Sign in to confirm you're not a bot"*) dan proxy residensial berbayar melanggar budget Rp0.
- `[REVISI-F0.2]` **Tanpa Vercel/hosting statis dalam lingkup:** UI disajikan langsung oleh engine lokal (*same-origin*).
- `[FAKTA dari repo]` **Tanpa akun, login, atau pembacaan cookie browser:** Tidak pernah mengekstrak cookie/profil browser pengguna atau menyimpan kredensial.
- `[FAKTA dari repo]` **Tanpa bypass DRM:** Tidak mengakali perlindungan hak cipta digital (*Digital Rights Management*).
- `[FAKTA dari repo]` **Tanpa fitur playlist massal di v1 Web Edition** dan **tanpa database eksternal** pada v1 (state job cukup disimpan di memori/struktur ringan lokal, kecuali ada justifikasi tertulis di masa depan).
- `[FAKTA dari repo]` **Tanpa telemetri, analytics, iklan, atau aset CDN pihak ketiga.**

### Asumsi
- `[ASUMSI]` Lingkungan pengembangan utama adalah **Windows** (misalnya `d:\unduhin`, instalasi alat sistem seperti `FFmpeg` dan `Deno` melalui `winget`).
- `[FAKTA dari repo]` / `[USULAN]` Repo saat ini menargetkan Python `>=3.11` (`pyproject.toml`), sedangkan **Web Edition** diusulkan memakai **Python 3.12+**.
- `[ASUMSI]` `[REVISI-F0.2]` Pengguna menjalankan engine di perangkat host pribadi (laptop/PC dengan IP residensial); akses dari HP bersifat opsional via Tailscale Serve privat (mode lokal desktop-only tetap menjadi default).
- `[USULAN]` Mode LAN (bind non-loopback + token) maupun *self-host* privat hanya dicatat sebagai **future work** opt-in beserta threat model-nya, bukan target default.

---

## 2. Batasan Penggunaan dan Legal

- **Cakupan Penggunaan yang Diizinkan:** `unduhin` ditujukan hanya untuk mengunduh konten milik sendiri, konten berlisensi terbuka (*Creative Commons* / domain publik), atau konten yang pemilik hak ciptanya memberi izin eksplisit.
- **Kepatuhan Hukum & Ketentuan Layanan:** Ketentuan layanan (*Terms of Service*) YouTube dan hukum hak cipta yang berlaku tetap mengikat pengguna. Pengguna bertanggung jawab penuh atas URL yang diproses.
- **Teks Pemberitahuan Singkat untuk UI** (`[FAKTA dari repo]` selaras dengan `LEGAL_NOTICE_ID` / `LEGAL_NOTICE_EN` di `src/unduhin/config.py`):
  > *"Catatan Legal: Gunakan alat ini hanya untuk konten milik sendiri, berlisensi terbuka/Creative Commons, domain publik, atau dengan izin pemilik hak cipta. Pengguna bertanggung jawab penuh atas kepatuhan terhadap syarat layanan platform dan hukum hak cipta setempat."*

---

## 3. Gambaran Sistem `[REVISI-F0.2]`

Diagram berikut menunjukkan komponen utama dan **batas kepercayaan (*trust boundary*)**. **Tidak ada port yang dibuka ke LAN maupun internet publik**: engine selalu bind ke `127.0.0.1`, dan akses HP/desktop lain (opsional) hanya lewat **Tailscale Serve** terenkripsi di dalam *tailnet* pribadi pengguna.

```mermaid
flowchart TB
    subgraph TB_CLIENT["Zona Perangkat Klien (HP / Desktop, dalam Tailnet)"]
        Browser["Browser / PWA Lokal (Tanpa CDN/Font Eksternal)"]
    end

    subgraph TB_TAILSCALE["Batas Kepercayaan: Tailscale (WireGuard + Serve TLS)"]
        TServe["Tailscale Serve (HTTPS *.ts.net -> Proxy ke 127.0.0.1, Tanpa Funnel)"]
    end

    subgraph TB_LOCAL["Zona Host Lokal (127.0.0.1 - Tidak Terbuka ke LAN/Publik)"]
        WebAdapter["Web Adapter Tipis (API + PWA Statis, Host/Origin/CSRF, Pairing Token, Rate Limit)"]
        JobMgr["Job Manager & State Machine (Antrean Lokal + TTL Cleanup)"]
        Core["Core Library (validators.py, pipeline.py, errors.py, i18n.py)"]
        YtAdapter["ytdlp_adapter.py (Python API yt_dlp.YoutubeDL)"]
        SubProc["Subprocess Terisolasi: FFmpeg + Deno (tanpa shell=True)"]
        Staging[("Folder Staging (.unduhin-tmp-*)")]
        Downloads[("Folder Downloads Terbatas (UUID/job_id)")]
    end

    subgraph TB_EXT["Zona Internet (Eksternal - Tidak Dipercaya)"]
        DNS["DNS Resolver"]
        YouTube["Server YouTube (HTTPS, IP Residensial Host)"]
    end

    Browser -->|"Default: HTTP 127.0.0.1 (di Host)"| WebAdapter
    Browser -->|"Opsional HP: HTTPS via Tailscale WireGuard"| TServe
    TServe -->|"Proxy Lokal 127.0.0.1"| WebAdapter
    WebAdapter --> JobMgr
    JobMgr --> Core
    Core -->|"Validasi URL + Cek DNS/IP"| DNS
    Core --> YtAdapter
    YtAdapter -->|"HTTPS (setelah lulus SSRF check)"| YouTube
    YtAdapter --> SubProc
    SubProc --> Staging
    Core -->|"Validasi ekstensi & path containment"| Downloads
    WebAdapter -->|"Stream file by job_id"| Browser
```

---

## 4. Alur Utama

Diagram *sequence* berikut menggambarkan perjalanan satu permintaan unduhan dari awal hingga file dihapus otomatis (*TTL auto-delete*).

```mermaid
sequenceDiagram
    actor User as Pengguna (Browser)
    participant Web as Web Adapter (127.0.0.1)
    participant Val as Validator (SSRF & Input)
    participant Job as Job Worker (Pipeline)
    participant Yt as yt-dlp + FFmpeg
    participant FS as Disk (Staging & Downloads)

    User->>Web: POST /api/jobs {url, format: mp3/mp4}
    Web->>Val: Validasi skema, hostname, DNS -> IP publik
    alt URL tidak valid / IP privat / rate limit
        Val-->>Web: Tolak (400 / 429)
        Web-->>User: Pesan error ramah pengguna
    else Valid
        Web-->>User: 202 Accepted {job_id, status: "queued"}
        Job->>Job: Transisi: queued -> validating
        Job->>Yt: extract_info (tanpa unduh, cek durasi/ukuran/live/DRM)
        Job->>Job: Transisi: validating -> downloading
        Job->>FS: Buat folder staging .unduhin-tmp-*
        Job->>Yt: Unduh media ke staging (ID-based filename)
        Job->>Job: Transisi: downloading -> converting
        Yt->>FS: FFmpeg konversi ke .mp3 / mux .mp4
        Job->>Val: Cek ekstensi (.mp3/.mp4) & path containment
        Job->>FS: Pindahkan ke downloads/{job_id}.{ext}
        Job->>FS: Hapus folder staging
        Job->>Job: Transisi: converting -> done
    end

    User->>Web: GET /api/jobs/{job_id} (polling status)
    Web-->>User: {status: "done", filename_aman, size}
    User->>Web: GET /api/jobs/{job_id}/download
    Web->>FS: Resolve path wajib di dalam downloads/
    Web-->>User: Stream file (Content-Disposition: attachment)

    Note over Job,FS: Setelah TTL habis (mis. 30 menit)
    Job->>FS: Hapus file hasil & tandai status -> expired
```

### 4.1 Alur Akses Jarak Jauh dari HP via Tailscale Serve `[REVISI-F0.2]`

```mermaid
sequenceDiagram
    actor HP as Pengguna (HP / PWA)
    participant TS as Tailscale WireGuard + Serve (TLS *.ts.net)
    participant Web as Web Adapter (127.0.0.1)
    participant Engine as Core Engine + yt-dlp + FFmpeg

    HP->>TS: HTTPS POST /api/jobs (Host: host.tailnet.ts.net, Token Pairing)
    TS->>Web: Proxy ke http://127.0.0.1:PORT
    Web->>Web: Cek Host allowlist, Origin, CSRF & Token Pairing
    Web-->>HP: 202 Accepted {job_id}
    Web->>Engine: Jalankan validasi + unduh + konversi di Host
    HP->>TS: Polling GET /api/jobs/{job_id}
    TS->>Web: Proxy ke 127.0.0.1
    Web-->>HP: {status: "done", filename_aman}
    HP->>TS: GET /api/jobs/{job_id}/download
    TS->>Web: Proxy ke 127.0.0.1
    Web-->>HP: Stream file (Content-Disposition: attachment)
    Note over HP: Android: Download Manager | iOS PWA: Blob -> navigator.share() ("Save to Files")
```

---

## 5. Komponen dan Tanggung Jawab

| Komponen | Tugas Utama | Input | Output | Dependensi |
|---|---|---|---|---|
| **Web Adapter** (`[USULAN]` `web/` / `[FAKTA dari repo]` `ui.py`) | Menyajikan UI lokal, menerima request HTTP, cek CSRF & rate limit, memanggil Job Manager | HTTP Request (`url`, `format`, `job_id`) | JSON response, file stream (`mp3`/`mp4`) | Core Library, ASGI/Gradio |
| **Job Manager** (`[USULAN]`) | Mengelola antrean job, batas paralel, *state machine*, pembatalan, dan pembersihan TTL | `DownloadRequest` | `job_id`, status job, progres | `pipeline.py`, `threading`/`asyncio` |
| **Validators** (`[FAKTA dari repo]` `validators.py` + `[USULAN]` SSRF guard) | Validasi URL (`https`, allowlist host, anti-SSRF DNS/IP), sanitasi nama file, *path containment* | Raw URL, path, metadata | URL tervalidasi, `Path` aman | Stdlib (`ipaddress`, `socket`, `urllib`, `pathlib`) |
| **Pipeline** (`[FAKTA dari repo]` `pipeline.py`) | Orkestrasi validasi -> cek disk -> staging -> retry -> konversi -> pindah file -> cleanup | `DownloadRequest`, `MediaAdapter` | `BatchSummary` / `ItemResult` | `validators.py`, `errors.py`, `ytdlp_adapter.py` |
| **yt-dlp Adapter** (`[FAKTA dari repo]` `ytdlp_adapter.py`) | Satu-satunya modul yang mengimpor `yt_dlp`; membangun `ydl_opts` aman (tanpa cookie) | URL tervalidasi, `MediaMode`, `staging_dir` | `MediaInfo`, `AdapterDownloadResult` | `yt-dlp[default]`, `FFmpeg`, `Deno` |
| **Error Mapper & i18n** (`[FAKTA dari repo]` `errors.py`, `i18n.py`) | Memetakan error teknis ke `UnduhinError` dan pesan ramah pengguna (ID/EN) | Exception mentah, kode bahasa | Pesan ramah pengguna + kode error | Stdlib |

---

## 6. Kontrak API (`[USULAN]` untuk Web Edition)

**Aturan Mutlak:** Tidak ada *endpoint* yang boleh menerima *path* file atau nama folder dari klien. Semua operasi berkas memakai `job_id` yang dibuat server (UUIDv4).

| Method | Path | Request | Response (Sukses) | Kode Error |
|---|---|---|---|---|
| `GET` | `/` | — | Halaman HTML UI lokal (tanpa aset eksternal, CSP ketat) | `500` |
| `GET` | `/api/health` `[REVISI-F0.3]` | — | `200 OK` `{status: "ok", ffmpeg: bool, deno: bool, internet_reachable: bool}` (tanpa path/info sensitif) | `503` (FFmpeg tidak ada) |
| `GET` | `/api/status` `[UI-v2]` | Cookie sesi | `200 OK` `{engine: "ok", internet: "up"\|"down"\|"unknown", checked_at, ffmpeg: bool}` (`Cache-Control: no-store`, rate limit per-sesi) | `401`, `429` |
| `GET` | `/api/system` `[UI-v2]` | Cookie sesi | `200 OK` `{ffmpeg, deno, ytdlp, mode}` (status baca-saja tanpa path) | `401` |
| `GET` | `/api/jobs` `[UI-v2]` | Cookie sesi | `200 OK` `{jobs: [...]}` (daftar job sesi tanpa URL/path) | `401` |
| `POST` | `/api/auth/session` `[REVISI-F0.3]` | JSON `{token: string}` + header `X-Unduhin-CSRF: 1` | `200 OK` + `Set-Cookie: unduhin_session=...; HttpOnly; SameSite=Lax` (+ `Secure` jika HTTPS) | `401` (token salah), `403` (Origin/CSRF), `429` (lockout global) |
| `POST` | `/api/auth/logout` `[REVISI-F0.3]` | Cookie sesi + `X-Unduhin-CSRF: 1` | `200 OK` (hapus cookie & sesi aktif) | `403` |
| `POST` | `/api/auth/revoke` `[REVISI-F0.3]` | Cookie sesi + `X-Unduhin-CSRF: 1` | `200 OK` (cabut seluruh sesi & rotasi token) | `401`, `403` |
| `POST` | `/api/jobs` | JSON `{url: string, format: "mp3" \| "mp4", quality?: int}` + Cookie sesi + `X-Unduhin-CSRF: 1` | `202 Accepted` `{job_id: string, status: "queued"}` | `400`, `401`, `403`, `422` (batas/live/DRM), `429` (rate limit per-sesi/global) |
| `POST` | `/api/convert` `[REVISI-F0.3]` | `multipart/form-data` (file <= 500 MiB, `format`: `mp3`/`mp4`) + Cookie sesi + `X-Unduhin-CSRF: 1` | `202 Accepted` `{job_id: string, status: "queued"}` | `400` (magic bytes/ekstensi), `401`, `403`, `413` (terlalu besar), `429` |
| `GET` | `/api/jobs/{job_id}` | Path param `job_id` (UUID) + Cookie sesi | `200 OK` `{job_id, status, progress_pct, title_safe, error_message?}` | `400`, `401`, `404` |
| `POST` | `/api/jobs/{job_id}/cancel` | Path param `job_id` + Cookie sesi + `X-Unduhin-CSRF: 1` | `200 OK` `{job_id, status: "cancelled"}` | `401`, `403`, `404`, `409` |
| `GET` | `/api/jobs/{job_id}/download` | Path param `job_id` (UUID) + Cookie sesi | `200 OK` Binary stream (`audio/mpeg` / `video/mp4`, `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff`) | `401`, `404` (`expired`/tidak ada), `409` (belum `done`) |

---

## 7. State Machine Job

```mermaid
stateDiagram-v2
    [*] --> queued: POST /api/jobs atau /api/convert
    queued --> validating: Worker mengambil job
    queued --> cancelled: User membatalkan

    validating --> downloading: URL YouTube lolos (job unduh)
    validating --> converting: Upload lokal lolos magic bytes (job /api/convert) [REVISI-F0.3]
    validating --> failed: Error validasi / DRM / live / batas terlampaui
    validating --> cancelled: User membatalkan

    downloading --> converting: Unduhan mentah selesai di staging
    downloading --> failed: Koneksi putus / 429 / disk penuh
    downloading --> cancelled: User membatalkan (hapus staging)

    converting --> done: FFmpeg selesai + file dipindah ke downloads/
    converting --> failed: FFmpeg error / ekstensi tidak valid
    converting --> cancelled: User membatalkan (hapus staging)

    done --> expired: TTL habis (file dihapus otomatis)
    failed --> expired: TTL cleanup metadata
    cancelled --> expired: TTL cleanup metadata
```

**Aturan Transisi:**
1. Transisi hanya boleh maju ke *state* berikutnya yang valid; *terminal state* (`failed`, `cancelled`, `expired`) tidak bisa kembali ke `queued`/`downloading`.
2. Pembatalan (`cancelled`) di state mana pun wajib memicu pembersihan folder `.unduhin-tmp-*`.
3. Hanya job berstatus `done` yang file-nya boleh disajikan oleh `/api/jobs/{job_id}/download`.

---

## 8. Threat Model (STRIDE)

| Kategori STRIDE | Ancaman | Vektor Serangan | Dampak | Mitigasi | Status |
|---|---|---|---|---|---|
| **Tampering / Info Disclosure** | **SSRF** (*Server-Side Request Forgery*) | Klien mengirim URL mengarah ke `http://127.0.0.1:...`, metadata cloud `169.254.169.254`, atau IP LAN | Pemindaian port lokal atau akses layanan internal | Hanya izinkan `https://`, *allowlist* hostname YouTube, resolve DNS & tolak IP privat/loopback/link-local | `[USULAN]` (saat ini `validators.py` izinkan `http`/`https` umum) |
| **Elevation of Privilege** | **Command Injection** | Judul video atau URL berisi karakter shell (`;`, `\|`, `&`, `$(...)`) | Eksekusi perintah sistem sewenang-wenang | Gunakan Python API `yt_dlp.YoutubeDL`; jika subprocess, wajib list argumen + `shell=False` + `--` sebelum URL | `[FAKTA dari repo]` (`ytdlp_adapter.py` pakai Python API, `shell=False`) |
| **Tampering / Info Disclosure** | **Path Traversal** | Judul video mengandung `../`, karakter kontrol, atau nama reserved Windows (`CON`, `NUL`) | Menulis/membaca file di luar folder `downloads/` | Endpoint tidak terima path klien; nama file staging pakai ID; `resolve()` wajib di dalam `downloads/`; sanitasi OS | `[FAKTA dari repo]` (`validators.py` sudah ada containment & sanitasi) |
| **Spoofing / Tampering** | **DNS Rebinding** | Domain penyerang awalnya resolve ke IP publik, lalu saat unduhan berubah ke `127.0.0.1` | Bypass pengecekan SSRF awal | Cek ulang IP setelah *redirect* dan/atau *pin* resolusi; batasi *allowlist* hostname hanya domain resmi YouTube | `[USULAN]` |
| **Spoofing** | **CSRF** (*Cross-Site Request Forgery*) | Situs web jahat lain mengirim `POST /api/jobs` ke `http://127.0.0.1:PORT` dari browser korban | Memicu unduhan tanpa izin pengguna di mesin lokal | Validasi header `Origin`/`Referer` hanya `http://127.0.0.1:*` / `localhost:*`, plus token CSRF per sesi & `SameSite=Lax` | `[USULAN]` |
| **Denial of Service** | **DoS / Resource Exhaustion** | Mengirim video 10 jam, 4K berukuran puluhan GB, atau spam ratusan request `POST /api/jobs` | Disk penuh, CPU/RAM habis, aplikasi macet | Batas durasi, batas ukuran file, batas job paralel (`1-2`), timeout, rate limit per menit, dan cek ruang disk kosong | `[FAKTA sebagian]` (disk & retry cap ada; durasi/size/rate limit `[USULAN]`) |
| **Tampering** | **Malicious Media File / Arbitrary Ext** | Server eksternal atau extractor generik menghasilkan `.html`/`.exe` atau file rusak | Eksekusi file berbahaya oleh pengguna awam | Tolak ekstensi selain `.mp3`/`.mp4`; set header `X-Content-Type-Options: nosniff` & `Content-Disposition: attachment` | `[FAKTA dari repo]` (allowlist `.mp3`/`.mp4` ada; header HTTP `[USULAN]`) |
| **Tampering** | **Supply Chain Attack** (`yt-dlp` / `FFmpeg` / `pip`) | Paket PyPI atau biner FFmpeg disusupi kode berbahaya | Kompromi mesin pengguna | Pin versi + hash (`--require-hashes`), audit rutin `pip-audit`, instalasi FFmpeg dari sumber resmi (`winget` / checksum SHA-256) | `[USULAN]` |
| **Information Disclosure** | **Kebocoran Privasi via Log / File Sisa** | Log menyimpan URL lengkap (riwayat tontonan) atau file unduhan tertinggal selamanya | Terungkapnya riwayat aktivitas pengguna di disk | Jangan log URL lengkap/query; hapus folder `.unduhin-tmp-*` segera; TTL auto-delete untuk file selesai | `[FAKTA sebagian]` (cleanup staging ada; redaksi URL & TTL `[USULAN]`) |
| **Tampering (Client)** | **XSS lewat Judul Video** | Judul video YouTube mengandung `<script>alert(1)</script>` lalu dirender sebagai HTML di UI | Eksekusi JavaScript di browser lokal pengguna | Render semua metadata video sebagai teks murni (`textContent`), escape HTML, dan terapkan CSP ketat (`default-src 'self'`) | `[USULAN]` |
| **Tampering (UI)** `[REVISI-F0.3]` | **Clickjacking** | Situs berbahaya menyematkan `http://127.0.0.1:PORT` di dalam `<iframe>` tersembunyi | Pengguna tertipu mengklik tombol unduh/revoke | `X-Frame-Options: DENY` dan CSP `frame-ancestors 'none'` pada semua respons | `[USULAN]` |
| **Elevation / Spoofing** `[REVISI-F0.2]` | **Kompromi Akun/Perangkat Tailscale** | Akun Tailscale diambil alih atau perangkat lain di tailnet mengakses UI | Akses tidak sah ke engine lokal host | Aktifkan MFA pada akun Tailscale, batasi ACL hanya perangkat sendiri, larang *node sharing*, wajibkan token/PIN pairing aplikasi | `[USULAN]` |
| **Elevation / Info Disclosure** `[REVISI-F0.2]` | **Salah Konfigurasi (Funnel / Bind Terbuka)** | Pengguna/skrip menjalankan `tailscale funnel` atau bind `0.0.0.0` | Engine terekspos ke internet publik / LAN | Larangan keras Funnel/`0.0.0.0`; validasi `Host` & `Origin` allowlist; pemeriksaan `doctor` | `[USULAN]` |
| **Spoofing** `[REVISI-F0.2]` | **Pemalsuan Header Identitas Tailscale** | Proses lokal lain di host atau proxy salah konfigurasi mengirim `Tailscale-User-Login` palsu ke `127.0.0.1` | Bypass autentikasi jika aplikasi percaya header | Default: jangan percaya header identitas; gunakan token/PIN pairing aplikasi (lihat ADR §19) | `[USULAN]` |
| **Tampering / DoS** `[REVISI-F0.2]` | **File Upload Berbahaya (Mode Offline L2)** | Klien mengunggah file non-media, ekstensi palsu, atau file kompresi/media rusak (*zip bomb* / parser bug) | Crash FFmpeg, disk penuh, atau eksekusi parser bug | Batas ukuran upload ketat, cek *magic bytes*, allowlist ekstensi input/output, staging terisolasi + TTL | `[USULAN]` |
| **Tampering / SSRF** `[REVISI-F0.2 / F0.3]` | **TOCTOU DNS** (*Time-of-Check to Time-of-Use*) | Validator cek DNS (`is_global`), lalu saat `yt-dlp` melakukan resolusi DNS internal sendiri, IP berubah ke loopback/privat/CGNAT | Bypass proteksi SSRF awal | Risiko sisa dicatat eksplisit (`AUD-05`): mitigasi memakai `allowed_extractors=["^youtube$"]` + cek `extractor_key`/`webpage_url` pasca-`extract_info` sebelum unduh; `yt-dlp` internal HTTP client tetap tidak bisa di-pin IP-nya tanpa custom socket/proxy | `[USULAN]` |
| **Tampering** `[REVISI-F0.2]` | **Integritas Installer / Rilis** | Pengunduhan wheel/FFmpeg dari sumber tidak resmi atau terkorupsi | Eksekusi biner/paket berbahaya | Verifikasi checksum SHA-256 resmi (`winget` / rilis GitHub resmi) & `--require-hashes` | `[USULAN]` |
| **Spoofing / Info Disclosure** `[REVISI-F0.2]` | **Kehilangan HP** | Perangkat HP yang sudah di-pairing hilang atau dicuri | Pencuri dapat mengakses UI di host atau melihat riwayat di HP | Sediakan tombol *Revoke* semua token pairing di host + hapus perangkat dari Tailscale Admin Console | `[USULAN]` |
| **Information Disclosure** `[REVISI-F0.2]` | **Privasi Nama File / Riwayat di HP** | File hasil unduhan di folder Downloads/Files HP dan cache browser menyimpan judul video sensitif | Kebocoran riwayat tontonan jika HP dipinjam orang lain | Jangan simpan riwayat URL di `localStorage`/SW cache; beri opsi nama file netral atau hapus manual dari Files HP | `[USULAN]` |

---

## 9. Desain Keamanan Detail

### 9.1 Validasi URL & Anti-SSRF (`[USULAN]` untuk Web Edition)
*Catatan: `validators.py` saat ini baru memeriksa skema `http`/`https` dan host tidak kosong. Untuk Web Edition, perketat menjadi aturan berikut:*

```python
ALLOWED_YOUTUBE_HOSTS = {
    "youtube.com", "www.youtube.com", "m.youtube.com",
    "youtu.be", "music.youtube.com",
}

def validate_youtube_url_strict(raw_url: str) -> str:
    url = raw_url.strip()
    parsed = urlsplit(url)
    # 1. Wajib HTTPS saja
    if parsed.scheme.lower() != "https":
        raise ValidationError("Hanya URL https:// yang diizinkan.")
    # 2. Tolak kredensial di URL (user:pass@host) atau backslash
    if parsed.username or parsed.password or "\\" in parsed.netloc:
        raise ValidationError("Format URL tidak valid.")
    host = (parsed.hostname or "").lower()
    # 3. Allowlist hostname YouTube
    if host not in ALLOWED_YOUTUBE_HOSTS:
        raise ValidationError("Saat ini hanya URL YouTube resmi yang didukung.")
    # 4. Resolve DNS dan tolak IP non-publik
    assert_public_dns_resolution(host, parsed.port or 443)
    return url

def assert_public_dns_resolution(host: str, port: int) -> None:
    addr_infos = socket.getaddrinfo(host, port, type=socket.SOCK_STREAM)
    for _, _, _, _, sockaddr in addr_infos:
        ip = ipaddress.ip_address(sockaddr[0])
        # [REVISI-F0.3] Unwrap IPv4-mapped IPv6 (::ffff:127.0.0.1) & tolak not is_global (mencakup 100.64.0.0/10)
        if getattr(ip, "ipv4_mapped", None) is not None:
            ip = ip.ipv4_mapped
        if not ip.is_global:
            raise ValidationError("Alamat tujuan mengarah ke jaringan lokal/terlarang.")
    # [REVISI-F0.3] Catatan risiko sisa (AUD-05): kita tidak mengontrol redirect internal di dalam HTTP client yt-dlp;
    # mitigasi dilakukan dengan allowed_extractors=["^youtube$"] + verifikasi extractor_key & webpage_url pasca-extract_info.
```

### 9.2 Pemanggilan `yt-dlp` yang Aman (`[FAKTA dari repo]` + `[USULAN]`)
Utamakan **Python API** (`yt_dlp.YoutubeDL`) seperti di `src/unduhin/ytdlp_adapter.py`:
```python
def build_safe_ydl_opts(staging_dir: Path, mode: MediaMode) -> dict[str, Any]:
    return {
        "noplaylist": True,
        "restrictfilenames": True,
        "windowsfilenames": True,
        "outtmpl": str(staging_dir / "%(id)s.%(ext)s"), # ID-based, bukan judul!
        "cookiefile": None,
        "cookiesfrombrowser": None,
        "allowed_extractors": ["^youtube$"], # [FAKTA dari repo] terverifikasi di yt_dlp 2026.10.26
        "socket_timeout": 30,
    }
```
> **Kebijakan Deno `[REVISI-F0.3]` (AUD-06):** `yt-dlp` memanggil `deno run --ext=js --no-code-cache --no-prompt --no-remote --no-lock --node-modules-dir=none --no-config --cached-only -` tanpa flag `--allow-*` (mode *default-deny* sandbox). Risiko sisa: `os.environ` diteruskan ke proses anak, meski tidak bisa dibaca skrip JS tanpa `--allow-env`.
Jika di masa depan terpaksa memanggil `yt-dlp` via `subprocess`:
```python
# WAJIB: list argumen, shell=False, dan pemisah "--" sebelum URL
cmd = ["yt-dlp", "--no-playlist", "--no-exec", "-o", str(staging_template), "--", validated_url]
subprocess.run(cmd, shell=False, check=True, timeout=DOWNLOAD_TIMEOUT_SECONDS)
```

### 9.3 Penyajian File Berdasarkan `job_id` (`[USULAN]`)
```python
def resolve_safe_download_path(job_id: str, downloads_dir: Path, ext: str) -> Path:
    # 1. Validasi format job_id adalah UUIDv4 murni (mencegah ../ di job_id)
    parsed_uuid = uuid.UUID(job_id, version=4)
    if ext not in {".mp3", ".mp4"}:
        raise PathSecurityError("Ekstensi file tidak diizinkan.")
    # 2. Nama file dibuat server sepenuhnya dari UUID
    base_dir = downloads_dir.resolve()
    candidate = (base_dir / f"{parsed_uuid}{ext}").resolve()
    # 3. Path containment check
    if not candidate.is_relative_to(base_dir):
        raise PathSecurityError("Akses path di luar folder downloads ditolak.")
    if not candidate.is_file():
        raise FileNotFoundError("File hasil tidak ditemukan atau sudah kedaluwarsa.")
    return candidate
```

### 9.4 Autentikasi Sesi, CSRF, Header Keamanan, FFmpeg L2 & Startup Sweeper `[REVISI-F0.3]`
- **Token Sesi Wajib (AUD-01, AUD-09):** Setiap peluncuran server menghasilkan token acak (`secrets.token_urlsafe(32)`), dikirim di *fragment* URL (`http://127.0.0.1:PORT/#token=...` / QR Tailscale Serve) agar tidak masuk log/Referer. UI menukarkannya ke `POST /api/auth/session` (diverifikasi dengan `hmac.compare_digest`) menjadi cookie `HttpOnly; SameSite=Lax; Path=/` (atribut `Secure` ditambahkan saat skema/proxy adalah `https`, dan dihilangkan di `http://127.0.0.1`/`localhost` agar Safari lokal berfungsi).
- **CSRF & CORS (AUD-07):** Semua endpoint `POST`/`DELETE` wajib memiliki `Origin` di allowlist, header kustom `X-Unduhin-CSRF: 1`, dan `Content-Type: application/json` (kecuali `/api/convert` `multipart/form-data`). CORS **dinonaktifkan eksplisit** (tanpa `CORSMiddleware`).
- **Header Keamanan & Server Hardening (AUD-08, AUD-11):**
  - `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'; worker-src 'self'`
  - `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=()`.
  - `/docs`, `/redoc`, `/openapi.json` dinonaktifkan (`None`); Uvicorn `server_header=False`, `access_log=False`; batas body streaming upload (`500 MiB`).
- **Hardening FFmpeg Offline L2 (AUD-04):** Jalankan `ffmpeg` dengan `-nostdin -protocol_whitelist file,pipe -f <demuxer_eksplisit_dari_magic_bytes> -i <file_staging>`, tolak format playlist/teks/concat (`m3u8`/`hls`/`concat`), timeout `300s`, input hanya dari folder staging.
- **Startup & TTL Sweeper (AUD-14):** Saat startup, bersihkan sisa `.unduhin-tmp-*` dan file `downloads/` yang melewati TTL; sweeper melacak *active stream lock/refcount* agar file yang sedang di-stream ke klien tidak pernah dihapus di tengah jalan.

---

## 10. Batas Sumber Daya (`[FAKTA sebagian]` + `[USULAN]`)

| Parameter | Nilai Default | Sumber / Status | Alasan |
|---|---|---|---|
| **Durasi video maksimum** | `3600` detik (60 menit) | `[USULAN]` | Mencegah unduhan maraton berjam-jam yang menghabiskan disk/waktu |
| **Ukuran file maksimum** | `2 GiB` (`2 * 1024^3` byte) | `[USULAN]` | Melindungi disk pengguna lokal dari file 4K raksasa |
| **Ruang disk kosong minimum** | `50 MiB` floor + `200 MiB` fallback | `[FAKTA dari repo]` (`config.py`) | Mencegah disk penuh total saat konversi |
| **Job paralel maksimum** | `1` (antrean maks `5` job) | `[FAKTA dari repo]` (`ui.py` `concurrency_limit=1`) | Menjaga CPU/jaringan pengguna awam tetap responsif |
| **Timeout unduhan & konversi** | `600` detik (10 menit) per job | `[USULAN]` | Mencegah worker *hang* selamanya jika koneksi macet |
| **Sleep retry maksimum** | `120.0` detik per item; max `3` retry | `[FAKTA dari repo]` (`config.py`) | Mencegah proses terjebak *backoff* terlalu lama |
| **Rate limit API** `[REVISI-F0.3]` | `10` request `POST /api/jobs` per menit **per-sesi + global** (BUKAN per-IP, karena semua request datang dari `127.0.0.1`) | `[USULAN]` | Mencegah spam tanpa memblokir diri sendiri atau salah sasaran di `127.0.0.1` |
| **Upload konversi lokal (Offline L2)** `[REVISI-F0.2 / F0.3]` | Maks `500 MiB` per file (streaming check, tolak `413` sebelum buffer penuh), timeout konversi `300` detik | `[USULAN]` | Mencegah RAM/disk penuh saat upload multipart & konversi FFmpeg lokal |
| **Sesi & Token Pairing (Akses HP)** `[REVISI-F0.2 / F0.3]` | Token acak >= 256-bit per peluncuran, TTL sesi `24` jam, maks `5` percobaan salah (lockout **per-sesi + global** 5 menit) | `[USULAN]` | Mencegah brute-force dari perangkat lain dan membatasi dampak kehilangan HP |

---

## 11. Privasi dan Data Lifecycle

- **Apa yang disimpan sementara:**
  - Folder staging `.unduhin-tmp-*` berisi potongan unduhan mentah (dihapus segera setelah konversi selesai/gagal/dibatalkan dengan 3x retry).
  - File hasil akhir `.mp3`/`.mp4` di folder `downloads/` dengan nama berbasis `job_id` dan metadata judul di memori.
- **TTL Auto-Delete (`[USULAN]`):** File hasil di `downloads/` dihapus otomatis setelah **30 menit** (atau segera setelah diunduh + masa tenggang singkat, dan saat server dimatikan). Metadata job di memori dibersihkan setelah **60 menit**.
- **Apa yang TIDAK BOLEH di-log:**
  - URL lengkap YouTube (termasuk parameter `v=...`, `list=...`, timestamp, atau token).
  - Judul video secara penuh di log persisten (cukup `job_id` dan status/kode error).
  - *Path* direktori pribadi pengguna (`C:\Users\NamaAsli\...`) ke respons API/UI web.

---

## 12. Strategi Dependensi

- **Pin Versi + Hash (`[USULAN]`):** Saat ini `pyproject.toml` memakai rentang versi (`>=`). Untuk Web Edition, hasilkan `requirements.lock` menggunakan `uv pip compile --generate-hashes` dan instal dengan `--require-hashes` agar integritas paket terjamin.
- **Audit Rutin:** Jalankan `pip-audit` secara berkala dan di alur CI (`.github/workflows/ci.yml`) untuk mendeteksi kerentanan CVE pada dependensi Python.
- **Kebijakan Update `yt-dlp`:**
  - YouTube sering mengubah struktur halaman/JS challenge sehingga `yt-dlp` perlu diperbarui rutin (misalnya bulanan atau saat error extractor muncul).
  - `[FAKTA dari repo]` `unduhin doctor` sudah memiliki pengecekan umur versi `yt-dlp` secara *offline* (> 90 hari memberi peringatan tanpa melakukan panggilan jaringan).
  - Setiap update `yt-dlp` wajib diuji dengan `pytest` (offline) + minimal 1 *smoke test* unduhan nyata sebelum rilis.
- **Verifikasi Checksum FFmpeg:**
  - `[FAKTA dari repo]` Di Windows, rekomendasi utama adalah `winget install Gyan.FFmpeg` (mengandalkan manifest & hash resmi `winget`). Jika pengguna mengunduh arsip manual, verifikasi checksum **SHA-256** terhadap rilis resmi sebelum dijalankan.

---

## 13. Error Taxonomy

| Kode Error Internal | Pesan Ramah Pengguna Awam (UI) | Detail Teknis untuk Log Server |
|---|---|---|
| `INVALID_URL` | *"Link tidak valid. Pastikan Anda menyalin link video YouTube yang benar (https://...)."* | `ValidationError`: scheme/host/DNS check failed (`job_id`, `reason_code`, **tanpa URL penuh**) |
| `UNSUPPORTED_LIVE` | *"Video siaran langsung (live stream) belum didukung."* | `UnsupportedMediaError`: `is_live=True` / `live_status` |
| `DRM_PROTECTED` | *"Video ini dilindungi hak cipta (DRM) dan tidak dapat diunduh."* | `DrmProtectedError`: extractor reported DRM |
| `MEDIA_UNAVAILABLE` | *"Video tidak ditemukan, bersifat privat, atau dibatasi wilayah/usia."* | `MediaUnavailableError`: private/deleted/geo/age (`job_id`) |
| `RATE_LIMITED` | *"YouTube sedang membatasi permintaan. Coba lagi beberapa menit lagi."* | `RateLimitError`: HTTP 429 / consecutive breaker tripped |
| `LIMIT_EXCEEDED` | *"Video terlalu panjang atau ukurannya melebihi batas maksimum."* | `ValidationError`: `duration > 3600` or `filesize > 2GiB` |
| `MISSING_DEPENDENCY` | *"Komponen sistem (FFmpeg) belum terpasang. Jalankan pemeriksaan sistem."* | `DependencyError`: `shutil.which("ffmpeg") is None` |
| `DISK_FULL` | *"Ruang penyimpanan di komputer Anda hampir habis."* | `DiskSpaceError`: `ENOSPC` or `< 50 MiB` free |
| `CANCELLED` | *"Unduhan dibatalkan."* | `CancelledError`: user requested cancel, staging cleaned |
| `INTERNAL_ERROR` | *"Terjadi kesalahan sistem. Silakan coba lagi."* | Exception class + sanitized summary (tanpa path sensitif/URL) |
| `HOST_UNREACHABLE` `[REVISI-F0.2]` | *"Komputer utama (host) sedang mati atau tidur. Nyalakan komputer utama Anda lalu coba lagi."* | Client/PWA fetch timeout or Tailscale peer offline |
| `NETWORK_OFFLINE` `[REVISI-F0.2]` | *"Tidak ada koneksi internet. Unduhan YouTube dinonaktifkan; Anda tetap bisa memakai konversi file lokal."* | `/api/health` reports `internet_reachable=false` |
| `FORBIDDEN_ORIGIN_HOST` `[REVISI-F0.2]` | *"Permintaan ditolak karena alamat asal tidak diizinkan."* | Middleware rejected invalid `Host`, `Origin`, or CSRF token (`403`) |

---

## 14. Strategi Pengujian

1. **Unit Test (Validator & Core):** Menguji `validate_youtube_url_strict`, sanitasi nama file (Windows reserved names `CON`/`NUL`, Unicode), batas panjang path `240` karakter, dan transisi *state machine*.
2. **Negative & Security Test (Wajib Lulus)** `[REVISI-F0.3]`:
   - URL jahat: `http://`, `file://`, `javascript:`, userinfo (`user:pass@`), backslash, domain non-YouTube, `127.0.0.1`, `[::1]`, `[::ffff:127.0.0.1]`, `169.254.169.254`, `100.64.0.1` (CGNAT), `0.0.0.0`, dan host punycode/unicode tipuan.
   - `Host` & `Origin` / CSRF: header `Host` palsu / DNS rebinding ditolak (`400`); tanpa `Origin`, `Origin` asing, `Content-Type: text/plain`, atau tanpa `X-Unduhin-CSRF` ditolak (`403`); tidak ada header CORS (`Access-Control-Allow-*`).
   - Autentikasi & Brute-force: endpoint terproteksi tanpa token/cookie ditolak (`401`); token salah memicu lockout global (`429`); `/api/auth/revoke` mencabut sesi aktif.
   - Path traversal & Injeksi: `job_id` bukan UUID, `../`, UUID valid tapi bukan file-nya, ekstensi non-`.mp3`/`.mp4`; metakarakter shell tidak pernah mencapai shell; judul XSS dirender via `textContent`.
   - Upload L2 & Header & Lifecycle: upload `> 500 MiB`, *magic bytes* palsu, ekstensi ganda, `m3u8`/concat ditolak; semua header keamanan hadir (CSP, `X-Frame-Options: DENY`, `nosniff`, `Referrer-Policy`); `/docs` & `/openapi.json` -> `404`; header `Server` tidak membocorkan versi; TTL & startup sweeper tidak menghapus file yang sedang di-stream; tidak ada URL lengkap di log; Service Worker tidak cache `/api/*`.
3. **Integration Test (Offline Mock):** Menguji alur lengkap `POST /api/jobs` -> polling -> `GET /download` -> TTL auto-delete menggunakan *fake* `MediaAdapter` (tanpa internet).
4. **Smoke Test Unduhan Nyata (Manual / Opt-in `-m network`):** Mengunduh 1 video pendek berlisensi terbuka ke MP3 dan MP4, memastikan file bisa diputar dan folder staging bersih.

---

## 15. Alternatif yang Dipertimbangkan (ADR Singkat)

### (a) Framework Web
| Opsi | Kelebihan | Kekurangan | Keputusan |
|---|---|---|---|
| **Gradio 6** (`[FAKTA dari repo]` ada di `ui.py`) | Sudah terpasang; cepat membuat form UI | Footprint besar (~220 MB), perlu *hardening* ekstra matikan telemetri/font, kurang fleksibel untuk REST API murni | Dipertahankan **hanya untuk CLI lama `unduhin ui`** |
| **FastAPI + HTML/JS Statis Lokal** (`[REVISI-F0.3]`) | Sangat ringan, kontrak REST API jelas (`/api/jobs`), kontrol penuh atas CSP/CSRF/header keamanan, 0 aset eksternal | Perlu menulis HTML/CSS/JS sederhana sendiri | **Dipilih secara final untuk Web Edition**; core library tetap terpisah |
| **Flask** | Sederhana, matang | Dukungan async/ASGI tidak sealami FastAPI untuk streaming & SSE | Ditolak |

### (b) Pemanggilan `yt-dlp`: Python Library vs Subprocess
| Opsi | Kelebihan | Kekurangan | Keputusan |
|---|---|---|---|
| **Python API (`yt_dlp.YoutubeDL`)** (`[FAKTA dari repo]`) | Tanpa parsing stdout/stderr, bebas risiko *command injection* shell, integrasi *progress hook* & `CancelledError` langsung | Berjalan di proses yang sama (perlu hati-hati isolasi error & memory) | **Dipilih** (sudah berjalan di `ytdlp_adapter.py`) |
| **Subprocess CLI `yt-dlp`** | Isolasi memori/proses penuh | Overhead startup, parsing teks rentan pecah, wajib `shell=False` + `--` | Cadangan hanya jika isolasi proses ketat diperlukan |

### (c) Cara Menjalankan Job: Thread vs Async vs Queue Eksternal
| Opsi | Kelebihan | Kekurangan | Keputusan |
|---|---|---|---|
| **In-process Worker Thread / `ThreadPoolExecutor(max_workers=1)`** | Tidak butuh Redis/Celery; cocok untuk aplikasi lokal single-user; `yt_dlp` bersifat blocking/synchronous | State job hilang jika server di-restart | **Dipilih `[USULAN]` untuk v1 Web Edition** (selaras dengan batas paralel `1` dan tanpa database) |
| **Pure `asyncio` tanpa thread** | Ringan untuk I/O jaringan | `yt_dlp` dan `subprocess` FFmpeg memblokir *event loop* jika tidak dibungkus thread | Ditolak (harus tetap pakai executor) |
| **Celery + Redis** | Skalabel untuk multi-server | Terlalu berat untuk pengguna awam lokal di Windows | Ditolak (di luar lingkup) |

### (d) Strategi Akses & Deployment `[REVISI-F0.2]`
| Opsi | Kelebihan | Kekurangan | Keputusan |
|---|---|---|---|
| **Lokal host saja (`127.0.0.1`)** | Zero setup jaringan, aman maksimal | Tidak bisa diakses dari HP | **Default** untuk penggunaan desktop |
| **Lokal `127.0.0.1` + Tailscale Serve (opsional)** | Gratis (Personal), TLS otomatis, privat dalam tailnet, IP residensial host tetap dipakai untuk YouTube, 0 port terbuka | Butuh instalasi Tailscale di host & HP; host harus menyala | **Dipilih `[REVISI-F0.2]`** untuk akses HP opsional |
| **Mode LAN (`0.0.0.0` + token)** | Tidak butuh Tailscale/internet untuk pairing LAN | Risiko paparan di Wi-Fi publik/bersama, butuh TLS manual untuk PWA | **Future work opt-in** (bukan default) |
| **Tunnel publik (Funnel / ngrok)** | Mudah diakses dari mana saja | Terekspos ke internet publik, melanggar non-goal | **Dilarang** |
| **Cloud / Serverless (VPS / Vercel)** | Selalu online | IP datacenter diblokir YouTube, butuh proxy berbayar (langgar budget Rp0) | **Dilarang** untuk engine |

### (e) Validator Ketat Web Edition vs CLI Multi-Situs (T3) `[REVISI-F0.2]`
| Opsi | Kelebihan | Kekurangan | Keputusan |
|---|---|---|---|
| **Satu validator ketat "hanya YouTube" untuk semua** | Permukaan serangan minimal | Memecah kompatibilitas CLI multi-situs yang sudah ada di `docs/DESIGN.md` | Ditolak |
| **Profil Validasi Terpisah (`WEB_YOUTUBE_STRICT` vs `CLI_GENERAL`)** | Web Edition mendapat proteksi SSRF ketat (`https` + allowlist YouTube + DNS check), CLI tetap berjalan sesuai `DESIGN.md` | Dua jalur konfigurasi validator yang harus diuji terpisah | **Dipilih `[REVISI-F0.2]`** (selaras tanpa menimpa `DESIGN.md`) |

---

## 16. Risiko Terbuka dan Edge Case

- **Playlist:** Default ditolak di Web Edition v1 (`noplaylist=True` + cek `_type == "playlist"`), tampilkan pesan jelas bahwa hanya video tunggal yang didukung di v1.
- **Live Stream / Premiere:** Ditolak saat fase `validating` (`is_live` / `is_upcoming`).
- **Video Berumur Terbatas / Geo-Block:** Karena aplikasi **tidak pernah** membaca cookie browser, video yang butuh login tidak dapat diunduh; tampilkan pesan ramah agar pengguna tahu alasannya.
- **Nama File Unicode / Karakter Aneh:** Judul dengan emoji/aksara non-Latin harus aman di Windows console/filesystem (`validators.py` sudah menangani sanitasi & batas `240` karakter; download pakai `job_id` di server, lalu nama tampilan aman di `Content-Disposition`).
- **Disk Penuh & Koneksi Putus:** Cek ruang disk sebelum unduh (`>= 50 MiB` + estimasi) dan bersihkan folder `.unduhin-tmp-*` di blok `finally` dengan retry.
- **Perubahan YouTube / `yt-dlp` Usang:** `yt-dlp` dapat gagal sewaktu-waktu jika YouTube mengubah algoritma; mitigasi dengan peringatan `doctor` dan panduan update mudah.

---

## 17. Rencana Fase dengan GATE

| Fase | Tujuan | Deliverable | Kriteria Lulus | Pertanyaan Review untuk Manusia (GATE) |
|---|---|---|---|---|
| **Fase 0 (Selesai)** `[REVISI-F0.3]` | Menetapkan arsitektur, threat model, verifikasi awal, dan aturan kerja | `AGENTS.md`, `docs/ARSITEKTUR.md`, `docs/VERIFIKASI.md` | Semua audit AUD-01..17 tertutup & lulus *pre-flight check* |
| **Fase B1: Core Hardening** | Profil `WEB_YOUTUBE_STRICT` (`https`, allowlist host, `not ip.is_global` + `ipv4_mapped`), batas durasi/ukuran, cek `extractor_key` pasca-`extract_info` | Update `validators.py`, `config.py`, `ytdlp_adapter.py`, unit & negative SSRF tests | `pytest`, `ruff`, `mypy --strict`, `bandit` hijau; `CLI_GENERAL` tidak regresi |
| **Fase B2: Web Adapter + Keamanan Baseline** `[REVISI-F0.3]` | App factory FastAPI (`127.0.0.1`), middleware `Host`/`Origin`/CSRF, header keamanan, CORS nonaktif, token sesi + rate limit/lockout per-sesi & global, batas body, docs nonaktif, job manager (`ThreadPoolExecutor(max_workers=1)`), TTL & startup sweeper | Modul `src/unduhin/web/` + security & integration test suite | Semua tes Auth, CSRF, Host, Header, Path traversal, dan TTL sweeper lulus |
| **Fase B3: UI Statis Mobile-First + PWA** | Antarmuka web lokal ramah orang awam (tanpa inline script/style, `textContent`, tanpa aset eksternal, SW hanya aset statis ber-versi + kill-switch, fallback iOS `navigator.share`, teks legal, pesan error EN/ID) | Halaman HTML/CSS/JS/SW statis lokal + tes XSS/SW/UI | Tidak ada request ke domain eksternal; lolos tes CSP/XSS/SW |
| **Fase B4: Mode Offline L1/L2** | `/api/health` (`internet_reachable`), penonaktifan unduh YouTube saat offline, `/api/convert` (streaming limit `500 MiB`, *magic bytes*, allowlist ekstensi, hardening FFmpeg AUD-04, staging + TTL) | Update `web/` + tes upload berbahaya & konversi offline | Tes upload berbahaya/palsu/timeout ditolak; konversi lokal sukses |
| **Fase B5: Akses Jarak Jauh (Docs + Doctor)** | Allowlist 1 nama `*.ts.net` via config eksplisit, cek `doctor` (bind, Funnel/Host/Origin), panduan nama host netral (tanpa otomatisasi instalasi Tailscale) | Update `doctor.py`, panduan setup Tailscale | Tes `doctor` & allowlist `*.ts.net` tunggal lulus |
| **Fase B6: Audit Akhir & Lockfile** | `pip-audit`, `bandit`, `ruff`, `mypy --strict`, seluruh `pytest`, `requirements.lock` ber-hash, update `README.md`, `docs/MANUAL_TEST.md`, `docs/RISIKO_SISA.md` | `requirements.lock`, `README.md`, `docs/MANUAL_TEST.md`, `docs/RISIKO_SISA.md` | Seluruh gate keamanan & kualitas hijau 100% |

---

## 18. Budget & Deployment `[REVISI-F0.2]`

### Aturan Budget Guard
Semua komponen aplikasi, infrastruktur pendukung, dan dependensi **wajib gratis (Rp0 biaya berulang)** dan **OSS-compatible**. Dilarang keras menambahkan API berbayar, proxy residensial berbayar, database cloud berbayar, atau domain berbayar.

### Tabel Biaya & Batas Kuota Komponen

| Komponen | Biaya | Batas Kuota | Yang Terjadi Saat Terlampaui | Mitigasi |
|---|---|---|---|---|
| **Tailscale Personal** (`[FAKTA terverifikasi]` [tailscale.com](https://tailscale.com/pricing), diakses 2026-11-29) | **Rp0** (Gratis selamanya) | Maks **6 pengguna** per tailnet, perangkat per pengguna tidak terbatas, maks 50 *tagged resources*, 3 grup ACL. **Hanya untuk penggunaan non-komersial/pribadi.** | Fitur tambahan/pengguna > 6 tidak tersedia; penggunaan komersial melanggar syarat layanan | Gunakan khusus pribadi/keluarga non-komersial; mode lokal desktop tetap berjalan tanpa Tailscale |
| **Sertifikat HTTPS (`*.ts.net`)** (`[FAKTA terverifikasi]` [tailscale.com](https://tailscale.com/kb/1153/enabling-https), diakses 2026-11-29) | **Rp0** | Dikelola otomatis oleh Tailscale Serve (Let's Encrypt) untuk domain `.ts.net` | Gagal terbit jika MagicDNS/HTTPS belum aktif atau kuota rate-limit CA tercapai | Aktifkan sekali di Admin Console; `127.0.0.1` lokal tidak butuh sertifikat eksternal |
| **CI/CD (GitHub Actions)** (`[FAKTA dari repo]`) | **Rp0** (Repo publik) | Kuota runner publik GitHub standar | Antrean CI melambat atau tertunda | Jalankan `pytest`/`ruff`/`mypy` secara lokal sebelum push |
| **Dependensi Python & Biner (`yt-dlp`, `FFmpeg`, `Deno`)** | **Rp0** (OSS) | Tidak ada kuota berbayar; `yt-dlp` dibatasi rate-limit YouTube | HTTP 429 dari YouTube | *Circuit breaker* 3x 429 berturut-turut & jeda antar unduhan |
| **Domain Kustom** | **Rp0** (Tidak dipakai) | — | — | Pakai `127.0.0.1` atau domain gratis `*.ts.net` bawaan Tailscale |

---

## 19. Akses Jarak Jauh (HP / Desktop Lain) `[REVISI-F0.2]`

> **Catatan:** Mode lokal di host (`127.0.0.1`, tanpa Tailscale) adalah **DEFAULT**. Akses HP via Tailscale Serve bersifat **OPSIONAL**.

### 19.1 Langkah Setup Konseptual (Tanpa Funnel)
1. Instal Tailscale di komputer host (Windows) dan di HP (Android/iOS), masuk dengan akun pribadi yang sama.
2. Di Tailscale Admin Console, aktifkan **MagicDNS** dan **HTTPS Certificates** (`[FAKTA terverifikasi]` prasyarat wajib Tailscale Serve, [tailscale.com](https://tailscale.com/kb/1153/enabling-https), diakses 2026-11-29).
3. Jalankan `unduhin` di host (tetap bind ke `127.0.0.1:PORT`).
4. Jalankan **Tailscale Serve** (bukan Funnel) untuk mem-proxy HTTPS `https://<nama-host>.<tailnet>.ts.net` ke `http://127.0.0.1:PORT`.
   - **Panduan Nama Host Netral `[REVISI-F0.3]` (AUD-13):** Sertifikat `*.ts.net` dicatat di log *Certificate Transparency* publik. Gunakan nama mesin yang netral (misalnya `media-box` atau `node-01`), **jangan** gunakan nama lengkap, username pribadi, atau identitas sensitif sebagai nama host Tailscale.
5. **Larangan Mutlak:** Jangan pernah menjalankan `tailscale funnel` atau membuka port firewall ke LAN/publik.

### 19.2 Konfigurasi Keamanan Akses Jarak Jauh
- **Allowlist `Host` Header:** Server wajib menolak request dengan `Host` selain `127.0.0.1:<port>`, `localhost:<port>`, dan **SATU** nama `<host>.<tailnet>.ts.net` yang dikonfigurasi eksplisit (tanpa wildcard `*.ts.net`). Ini mencegah serangan *DNS rebinding*.
- **Allowlist `Origin` & CSRF:** Request pengubah state (`POST`, `DELETE`) wajib memiliki header `Origin`/`Referer` yang cocok persis dengan `http://127.0.0.1:<port>`, `http://localhost:<port>`, atau `https://<host>.<tailnet>.ts.net`, serta token CSRF.
- **ACL Tailscale & Larangan Node Sharing:** Atur ACL agar hanya perangkat milik pengguna sendiri (`autogroup:self`) yang dapat mengakses port Serve; dilarang membagikan (*node sharing*) host `unduhin` ke pengguna lain.

### 19.3 ADR: Autentikasi — Header Identitas Tailscale vs Token/PIN Pairing Aplikasi
- **Konteks:** Tailscale Serve dapat menyisipkan header identitas seperti `Tailscale-User-Login` saat mem-proxy ke `localhost` (`[FAKTA terverifikasi]` [tailscale.com](https://tailscale.com/kb/1312/serve), diakses 2026-11-29).
- **Analisis Risiko:** Sesuai praktik keamanan Tailscale, mempercayai header identitas hanya aman jika layanan **hanya** mendengarkan `localhost` dan **tidak ada** proses lokal atau reverse proxy lain di host yang bisa meneruskan/memalsukan header `Tailscale-User-Login` mentah ke `127.0.0.1`.
- **Keputusan (`[USULAN]`):** Default menggunakan **autentikasi level aplikasi sendiri** berupa **PIN/Token Pairing** (ditampilkan di layar host saat startup, ditukar menjadi cookie sesi `HttpOnly; SameSite=Lax; Secure` saat diakses via HTTPS). Header identitas Tailscale **tidak dipercaya secara default** dan hanya boleh diaktifkan sebagai opsi lanjutan jika ada ADR persetujuan khusus.

### 19.4 Batas Ketersediaan (Host Sleep / Mati)
- Karena engine berjalan di komputer pribadi pengguna, **host harus dalam keadaan menyala dan tidak sleep** agar HP dapat mengaksesnya.
- Jika host mati/sleep, PWA di HP menampilkan pesan ramah (`HOST_UNREACHABLE`): *"Komputer utama Anda sedang mati atau tidur. Nyalakan komputer utama lalu muat ulang halaman ini."*

---

## 20. UI Mobile & PWA `[REVISI-F0.2]`

### 20.1 Persyaratan Mobile-First (`[REVISI-F0.3 + Lite Glass]`)
- Tata letak **satu kolom** responsif (desktop terpusat maks `680px`, mobile bottom-sheet `dvh` + `env(safe-area-inset-*)`), tanpa scroll horizontal.
- Target sentuh (*touch target*) tombol dan input minimal `44x44 px`, font input `>= 16px` untuk mencegah auto-zoom iOS.
- Sistem permukaan 3 level (*Lite Glass*): maksimal 3 elemen `backdrop-filter` bersamaan (header sticky, job sheet, dialog konfirmasi) dengan opsi intensitas `off`/`soft`/`full`, mode `auto`/`light`/`dark`, dan kontras WCAG 2.2 AA (`>= 4.5:1`).
- Semua aset (HTML, CSS, JS, ikon SVG, `manifest.json`, `sw.js`) **disajikan langsung oleh engine lokal (*same-origin*)**, tanpa CDN, web font, atau skrip eksternal.

### 20.2 Manifest, Service Worker & Syarat Secure Context
- `[FAKTA terverifikasi]` (diakses `2026-11-29`, [MDN Secure Contexts](https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts)): **Chrome (Desktop/Android)**, **Safari (iOS/macOS)**, dan **Firefox (Desktop/Android)** mewajibkan **Secure Context** (`https://...` atau `http://localhost` / `http://127.0.0.1`) untuk mendaftarkan Service Worker dan instalasi PWA.
- **Aturan Service Worker `[REVISI-F0.3]` (AUD-10):**
  - Service Worker (`sw.js`) **hanya** men-cache aset statis ber-versi (`/`, `/app.js`, `/style.css`, `/manifest.json`, `/icon.svg`).
  - **DILARANG** men-cache endpoint `/api/*` atau stream `/api/jobs/*/download` (agar tidak menyimpan riwayat/data sensitif atau respons API usang).
  - Sediakan mekanisme **kill-switch** (misalnya parameter/flag atau versi cache baru yang memanggil `caches.delete()` dan `registration.unregister()` saat diperlukan).

### 20.3 Perilaku Unduh/Simpan File di Android & iOS (Batasan Platform)
| Platform | Perilaku `Content-Disposition: attachment` | Strategi & Batasan Jujur |
|---|---|---|
| **Android (Chrome / Firefox)** (`[FAKTA terverifikasi]`, diakses `2026-11-29`, [MDN Content-Disposition](https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/Content-Disposition)) | Bekerja normal; memicu Android Download Manager dan menyimpan ke folder `Downloads` HP. | Gunakan tautan langsung `/api/jobs/{job_id}/download`. |
| **iOS (Safari PWA Standalone)** (`[FAKTA terverifikasi]`, diakses `2026-11-29`, [skippednote.dev](https://skippednote.dev/blog/ios-pwa-file-download/)) | **Bermasalah di mode PWA standalone:** tautan `download` atau `Content-Disposition: attachment` dapat membuat WebView membuka file secara *inline* dan menjebak pengguna tanpa tombol kembali. | Gunakan *fallback* JavaScript untuk iOS PWA: `fetch()` sebagai `Blob` -> bungkus `File` -> panggil `navigator.share({ files: [file] })` agar muncul Share Sheet untuk memilih **"Save to Files"**. Catatan: ukuran file besar di memori Safari iOS dibatasi RAM perangkat. |

---

## 21. Mode Offline `[REVISI-F0.2]`

| Level | Kemampuan | Perilaku & Desain Keamanan |
|---|---|---|
| **L1: Engine + UI Offline** | UI & server lokal host tetap berjalan penuh tanpa internet (aset 100% lokal). | `/api/health` melaporkan `internet_reachable: false`. Tombol unduh YouTube dinonaktifkan dengan pesan `NETWORK_OFFLINE`. |
| **L2: Konversi File Lokal (FFmpeg)** | Pengguna dapat mengonversi file video/audio lokal menjadi `.mp3`/`.mp4` tanpa internet. | Karena **klien dilarang mengirim path file**, file dikirim via **upload multipart** (`POST /api/convert`) ke folder staging `.unduhin-tmp-*`. Wajib: batas ukuran `500 MiB`, validasi *magic bytes* (header biner MP4/WebM/MKV/MP3/WAV, bukan sekadar ekstensi), allowlist ekstensi, proteksi file rusak/*decompression bomb* (timeout FFmpeg `300s`), dan TTL auto-delete 30 menit. |
| **L3: Akses HP Saat Internet Mati** | **PERLU VERIFIKASI / BATASAN JUJUR.** | `[FAKTA terverifikasi]` ([tailscale.com](https://tailscale.com/kb/1021/install-windows) / dokumentasi control plane, diakses 2026-11-29): **Tailscale tidak dapat diinisialisasi atau mulai terhubung jika internet mati total** karena membutuhkan *coordination server* untuk autentikasi dan pertukaran kunci. Jika koneksi sudah aktif sebelum internet putus, lalu lintas P2P di LAN yang sama *mungkin* bertahan sementara, tetapi **tidak dijamin**. Cara verifikasi: uji putus WAN router saat host & HP sudah terhubung, lalu muat ulang PWA di HP. |

### Strategi Instalasi Offline & Lisensi FFmpeg
- **Instalasi Offline:** Paket Python dapat diinstal offline menggunakan kumpulan *wheel* lokal (`uv pip install --no-index --find-links ./wheels -r requirements.lock`) yang sebelumnya diverifikasi hash-nya.
- **Verifikasi Biner:** Biner `FFmpeg` (via `winget` atau arsip resmi) wajib diverifikasi checksum **SHA-256** sebelum digunakan.
- **Catatan Lisensi FFmpeg (`[FAKTA terverifikasi]` [ffmpeg.org/legal.html](https://ffmpeg.org/legal.html), diakses 2026-11-29):** Jika `unduhin` hanya memanggil `ffmpeg.exe` terpisah lewat proses eksternal (`subprocess`), hal itu tidak dianggap *linking*; namun jika di masa depan biner FFmpeg statis (`--enable-gpl`) **dibundel langsung** di dalam installer distribusi `unduhin`, kewajiban lisensi GPL/LGPL (penyediaan source code/objek relinkable) berlaku — **PERLU VERIFIKASI** hukum/lisensi sebelum membuat installer bundel.

---

## 22. Desktop Edition (Tauri v2, `apps/desktop/`) `[FAKTA dari repo]`

### 22.1 Arsitektur & Pembagian Modul

Desktop Edition berjalan sebagai aplikasi Windows native tanpa server HTTP lokal: antarmuka **React 19 + TypeScript + Vite** berkomunikasi langsung dengan backend **Rust (Tauri v2)** melalui Tauri IPC (`invoke` dan event `listen`).

- **Frontend (`apps/desktop/src/`):**
  - `App.tsx` & `styles.css`: Sistem desain **Warm Cream** (`#FAF7F2`) dengan layout 2 kolom (sidebar kiri tetap `232px` `#F1ECE3` + kanvas kerja kanan, responsif `< 760px`). Mempertahankan 4 panel ter-mount (`Unduh URL`, `Konversi Media`, `Gambar & PDF`, `Gabung Dokumen`) agar progres tugas tidak hilang saat berpindah menu.
  - `EngineModal.tsx`: Modal **Kelola Engine** yang menampung cek pembaruan SHA-256 (`Cek Pembaruan`) dan pemasangan engine per fitur.
  - `MediaConvertTab.tsx`: UI konversi media 2 arah dinamis (`[Format Asal] -> [Format Tujuan]`) yang memicu inspeksi stream `ffprobe` saat file dipilih.
  - `ImageConvertTab.tsx`: UI konversi gambar 2 arah dengan pengurutan halaman (**Naik/Turun/Hapus**) dan renderer PDF lokal `pdfjs-dist` (`Apache-2.0`).
  - `DocumentToolsTab.tsx`: UI penggabungan sesama format (`PDF`, `Word (.docx)`, `Excel (.xlsx)`), pemotongan rentang halaman/sheet 100% offline, serta sub-mode konversi **PDF ↔ DOCX** via bridge aplikasi sistem (`LibreOffice` / `Microsoft Word`).
  - `LicenseModal.tsx`: Modal atribusi lisensi terbuka (`unduhin`, `Tauri v2`, `yt-dlp`, `FFmpeg LGPL Shared`, `Deno`, `image`, `pdf-writer`, `pdfjs-dist`, `lopdf`, `quick-xml`, `calamine`, `rust_xlsxwriter`).
- **Backend Rust (`apps/desktop/src-tauri/src/`):**
  - `lib.rs`: Menginisialisasi `tauri-plugin-dialog` (izin minimal `dialog:allow-open`), state (`DownloadState`, `EngineUpdateState`, `MediaConvertState`), dan mendaftarkan 19 command IPC (`check_engine_status`, `check_engine_updates`, `update_engines`, `start_download`, `cancel_download`, `inspect_local_files`, `inspect_media_file`, `start_media_convert`, `cancel_media_convert`, `convert_images`, `read_pdf_bytes`, `prepare_pdf_export_dir`, `save_rendered_pdf_page`, `inspect_document_files`, `merge_and_split_documents`, `check_app_update`, `open_release_url`, `check_doc_bridge_status`, `convert_document`).
  - `validator.rs`: Validasi URL `https://` domain resmi YouTube (tolak userinfo, port kustom, backslash, playlist, live), sanitasi nama file Windows (hapus karakter terlarang, blokir device name `CON`/`NUL`/`COM*`/`LPT*`), dan anti-collision `(1)`, `(2)` di folder `Downloads`.
  - `engine.rs`: Lazy downloader & updater SHA-256 ke `app_local_data_dir()/bin/`.
  - `downloader.rs`: Eksekusi unduhan YouTube via `yt-dlp.exe` + `deno.exe` + `ffmpeg.exe` dengan Windows Job Object.
  - `media_converter.rs`: Inspeksi stream `ffprobe.exe` dan konversi media lokal 2 arah via `ffmpeg.exe`.
  - `image_converter.rs`: Pemrosesan gambar & penggabungan PDF murni Rust (`image` + `pdf-writer`) serta validasi/penyimpanan hasil render halaman PDF.
  - `doc_tools.rs`: Penggabungan sesama format & pemilihan halaman/sheet murni Rust (`lopdf`, `zip` + `quick-xml`, `calamine` + `rust_xlsxwriter`) tanpa ketergantungan Office/LibreOffice.
  - `doc_converter.rs`: System Bridge PDF ↔ DOCX 0 MB yang mendeteksi `soffice.exe` (LibreOffice) dan registrasi COM `Word.Application` (Microsoft Word) dengan isolasi `JobObject`, profil LibreOffice URI (`file:///C:/...`), serta PowerShell COM anti-hang (`Visible=$false`, `DisplayAlerts=0`, `ConfirmConversions=$false`, `ReadOnly=$true`, `ReleaseComObject`).
  - `app_updater.rs`: Pengecek versi aplikasi tanpa batas GitHub REST API (`HEAD`/`GET` dengan `Policy::none()` ke `/releases/latest`), perbandingan SemVer, validasi ketat prefix URL rilis, dan peluncuran browser default aman via `ShellExecuteW`.

### 22.2 Diagram Arsitektur & Batas Kepercayaan

```mermaid
flowchart TB
    subgraph UI["Frontend WebView2 (React + TypeScript + pdfjs-dist Worker)"]
        Sidebar["Sidebar Navigasi, Cek Update & Modal Kelola Engine"]
        PdfRender["Renderer Halaman PDF Sekuensial (Canvas -> Blob)"]
        DocUI["DocumentToolsTab (Gabung/Potong & Konversi PDF/DOCX)"]
    end

    subgraph Rust["Backend Rust (Tauri v2 IPC)"]
        Val["validator.rs (URL, Nama File Windows, Path Containment)"]
        Eng["engine.rs (Lazy Download, SHA-256, engine-state.json)"]
        Upd["app_updater.rs (Redirect Policy::none, SemVer, ShellExecuteW)"]
        Dl["downloader.rs & media_converter.rs (Windows Job Object)"]
        Img["image_converter.rs (image 0.25 + pdf-writer 0.16)"]
        Doc["doc_tools.rs (lopdf + quick-xml + calamine + rust_xlsxwriter)"]
        Bridge["doc_converter.rs (System Bridge + Job Object)"]
    end

    subgraph Subproc["Subprocess Lokal Terisolasi (CREATE_NO_WINDOW, Tanpa Shell)"]
        Bin["yt-dlp.exe + deno.exe + ffmpeg.exe + ffprobe.exe (*.dll)"]
        SysDoc["Opsional: soffice.exe / MS Word COM (PowerShell env var)"]
    end

    subgraph Disk["Disk Lokal Pengguna"]
        AppData[("app_local_data_dir/bin & staging/uuid")]
        Downloads[("Folder Downloads Pengguna")]
    end

    subgraph Net["Internet Publik (Hanya Tab Unduh URL / Cek Update / Kelola Engine)"]
        GitHub["GitHub Releases Langsung (Checksum, Tag & Biner Resmi)"]
        YouTube["Server YouTube (HTTPS)"]
    end

    Sidebar -->|"Tauri IPC invoke()"| Val
    Sidebar -->|"Tauri IPC invoke()"| Eng
    Sidebar -->|"Tauri IPC invoke()"| Upd
    PdfRender -->|"Bytes halaman PNG/JPG/WEBP"| Img
    DocUI -->|"Path file + range opsional"| Doc
    DocUI -->|"Path file + target format"| Bridge
    Val --> Dl
    Dl -->|"Array args + Job Object"| Bin
    Bridge -->|"Array args / env var + Job Object"| SysDoc
    Eng -->|"Unduh & verifikasi SHA-256"| GitHub
    Upd -->|"HEAD/GET /releases/latest"| GitHub
    Eng -->|"Ekstrak aman (zip-slip guard)"| AppData
    Bin -->|"HTTPS (strict YouTube only)"| YouTube
    Bin -->|"Output staging"| AppData
    SysDoc -->|"Output staging"| AppData
    Dl -->|"Validasi ekstensi & pindah"| Downloads
    Img -->|"Path containment"| Downloads
    Doc -->|"Path containment"| Downloads
    Bridge -->|"Path containment"| Downloads
```

### 22.3 Lazy Download, FFmpeg LGPL Shared & Smart Update SHA-256

- **Zero Bundling:** Installer `.exe` (`NSIS`) tidak membundel `yt-dlp.exe`, `deno.exe`, atau `ffmpeg.exe` guna menjaga ukuran installer kecil dan memenuhi lisensi LGPL `FFmpeg`.
- **URL Langsung Tanpa GitHub REST API:** Seluruh aset dan file checksum diambil melalui URL rilis langsung (`/releases/latest/download/...` untuk `yt-dlp` dan `deno`, serta `/releases/download/latest/` untuk `BtbN/FFmpeg-Builds`) sehingga bebas batas 60 request/jam.
- **FFmpeg LGPL Shared (`~79 MB`):** `engine.rs` mengunduh `ffmpeg-master-latest-win64-lgpl-shared.zip`, memverifikasi SHA-256 terhadap `checksums.sha256`, mengekstrak hanya `ffmpeg.exe`, `ffprobe.exe`, dan `*.dll` dari folder `bin/` dengan proteksi zip-slip (`enclosed_name()`), serta menghapus `.dll` lama (`cleanup_stale_dlls`) setelah update.
- **Kesiapan Bertahap (`EngineStatus`) & `engine-state.json`:**
  - `Gambar & PDF` dan `Gabung Dokumen` (gabung/potong sesama format) siap dipakai pada **0 MB** tanpa biner eksternal; konversi `PDF ↔ DOCX` opsional melalui LibreOffice atau Microsoft Word yang sudah terpasang.
  - `media_ready` memeriksa keberadaan `ffmpeg.exe`, `ffprobe.exe`, dan seluruh `.dll` yang tercatat di `bin/engine-state.json`.
  - `youtube_ready` mensyaratkan `yt-dlp.exe`, `deno.exe`, dan `media_ready`.
  - `check_engine_updates` hanya mengunduh berkas teks checksum resmi dan membandingkannya dengan hash lokal di `engine-state.json`; `update_engines` dengan `scope: "installed"` hanya mengunduh komponen yang berubah.

### 22.4 Konversi Media 2 Arah & Isolasi Proses Windows

- **Inspeksi Stream Nyata (`inspect_media_file`):** Sebelum target dipilih, `ffprobe.exe` membaca durasi dan codec stream dengan mengabaikan stream sampul gambar (`disposition.attached_pic != 0`). File audio yang di-rename menjadi `.mp4` tetap terdeteksi sebagai `has_video = false`.
- **Validasi Ganda:** Ekstensi input membatasi ke `mp4`, `mkv`, `webm`, `mov`, `avi`, `mp3`, `m4a`, `wav`, `flac`, `ogg` dan menolak playlist/skrip (`m3u8`, `m3u`, `pls`, `txt`, `concat`, `ffconcat`, `sdp`, `asx`). Backend menolak target yang sama dengan ekstensi asal, menolak target video saat `!has_video`, dan menolak target audio saat `!has_audio`.
- **Stream Copy & Encoder LGPL:** Remux cepat (`-c:v copy` / `-c:a copy`) dipakai otomatis pada `mp4`, `mkv`, `mov`, `webm`, `m4a`, dan `ogg` bila codec sumber kompatibel. Fallback re-encode memeriksa encoder yang tersedia di build lokal (`libx264`/`libopenh264`/`h264_mf` + `aac`, `libvpx-vp9`/`libvpx` dengan `-deadline good -cpu-used 4` + `libopus`/`libvorbis`, `libmp3lame`, `pcm_s16le`, `flac`).
- **Isolasi & Pembatalan Tuntas:** Seluruh proses anak dijalankan dengan `CREATE_NO_WINDOW`, argumen array (tanpa shell), `-nostdin`, `-protocol_whitelist file,pipe`, dan diikat ke **Windows Job Object** (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`). Saat pengguna menekan **Batal**, `TerminateJobObject` memutus `yt-dlp.exe`/`ffmpeg.exe` beserta anak prosesnya sebelum folder `staging/<uuid>/` dihapus dengan retry untuk mencegah `OS Error 32`.

### 22.5 Gambar & PDF 2 Arah Offline + Kebijakan CSP WebView2

- **Gambar -> Gambar / PDF (`image_converter.rs`):** Menggunakan crate Rust murni `image` (`0.25`, fitur `jpeg`, `png`, `webp`, `bmp`, `ico`, tanpa default features) dan `pdf-writer` (`0.16`, `Filter::DctDecode`). Melindungi dari *decompression bomb* lewat batas file `50 MB`, dimensi maksimal `16384x16384 px`, batas alokasi decoder `256 MB`, maksimal `50` gambar per batch, resize otomatis `<= 256x256` untuk `ICO`, serta pengurutan halaman dari UI.
- **PDF -> Gambar (`ImageConvertTab.tsx` + `image_converter.rs`):**
  - Menggunakan `pdfjs-dist` (`^4.10.38`, Apache-2.0) dengan worker lokal `pdf.worker.min.mjs?url` yang dibundel Vite (nol request jaringan).
  - Merender halaman secara **sekuensial satu per satu** pada `<canvas>` (`150` atau `200 DPI`), langsung mengosongkan `<canvas>` dan memanggil `page.cleanup()` setelah dikirim ke Rust, membatasi maksimal `50` halaman, mendukung pembatalan, dan menangani PDF ber-password.
  - Backend Rust memvalidasi `.pdf` + magic header `%PDF-` (`read_pdf_bytes`), menyiapkan subfolder aman anti-collision di `Downloads` jika halaman `> 1` (`prepare_pdf_export_dir`), dan menegakkan allowlist ekstensi `png`/`jpg`/`webp` serta canonical path containment di dalam `Downloads` (`save_rendered_pdf_page`).
- **CSP & Capabilities (`tauri.conf.json`, `capabilities/default.json`):**
  - CSP mengunci seluruh skrip, style, dan koneksi jaringan ke `'self'` (`default-src 'self'; script-src 'self'; worker-src 'self' blob:; style-src 'self'; img-src 'self' data: blob:; connect-src 'self' ipc: http://ipc.localhost; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'`).
  - Capabilities hanya memberi izin minimal `core:default`, `core:event:default`, dan `dialog:allow-open`.

### 22.6 Gabung & Potong Dokumen Sesama Format (100% Pure Rust, Offline)

- **Zero IPC Byte Transfer & Zero Office Dependency:** Frontend hanya mengirim path file, `page_range` opsional, dan nama file output ke Rust (`inspect_document_files`, `merge_and_split_documents`). Seluruh operasi berjalan di backend Rust tanpa LibreOffice, Microsoft Word, maupun PowerShell COM.
- **PDF -> PDF (`lopdf 0.48`):** Mendukung penggabungan multi-file dan pemotongan/pemilihan halaman per file (`parse_page_ranges`, *lossless* tanpa rasterisasi). PDF terenkripsi ditolak dengan pesan ramah pengguna tanpa panic.
- **DOCX -> DOCX (`zip` + `quick-xml 0.43`):** Menggunakan `.docx` pertama sebagai wadah gaya/struktur utama, menyisipkan pemisah halaman (`<w:br w:type="page"/>`), dan menggabungkan elemen isi `<w:body>` (kecuali `<w:sectPr>` akhir) dari file berikutnya. Unmapped media/drawing/pict dilewati aman agar hasil tetap valid.
- **XLSX -> XLSX (`calamine 0.41` + `rust_xlsxwriter 0.107`):** Menggabungkan sheet dari satu atau lebih workbook dengan filter rentang sheet opsional serta deduplikasi nama sheet otomatis (misal `Sheet1 (2)`) dalam batas maksimal **31 karakter**.
- **Guardrails Keamanan (`doc_tools.rs`):** Validasi magic bytes (`%PDF-` dan `PK\x03\x04`), verifikasi entri ZIP wajib (`word/document.xml` / `xl/workbook.xml`), batas anti-*zip bomb*, batas `50 MB`/file, `50` file/batch, `1000` halaman output (PDF), `200` sheet output (XLSX), staging `app_local_data_dir()/staging/<uuid>/` dengan cleanup retry, serta output eksklusif di folder `Downloads` dengan *canonical path containment* dan anti-collision `(1)`, `(2)`.
- **System Bridge PDF ↔ DOCX (`doc_converter.rs`):** Fitur opsional 0 MB biner tambahan. `DOCX -> PDF` mengutamakan LibreOffice (`-env:UserInstallation=file:///...`) lalu fallback MS Word COM; `PDF -> DOCX` mengutamakan MS Word COM (tanpa interpolasi path, via environment variable `UNDUHIN_*`, `Visible=$false`, `DisplayAlerts=0`, `ConfirmConversions=$false`, `ReadOnly=$true`, `ReleaseComObject` di `finally`) lalu fallback LibreOffice (`--infilter=writer_pdf_import`). Dijalankan dengan `CREATE_NO_WINDOW`, `JobObject`, dan timeout `120` detik.
- **Cek Update Aplikasi (`app_updater.rs`):** Menggunakan `reqwest` `Policy::none()` + timeout `10` detik ke `/releases/latest` (tanpa GitHub REST API), menangani redirect tanpa `/releases/tag/` sebagai belum ada rilis baru, dan membuka tautan tervalidasi via `ShellExecuteW` tanpa menambah izin `shell:allow-open` di `capabilities/default.json`.

### 22.7 CI/CD Monorepo & Rilis Otomatis

- **Verifikasi PR/Push (`.github/workflows/desktop-ci.yml`):** Menjalankan `npm ci`, `npm run build` (`tsc --noEmit && vite build`), `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan `cargo test` pada runner `windows-latest`.
- **Rilis Tag `v*` (`.github/workflows/release.yml`):** Job `build-desktop` pada `windows-latest` membangun bundel `nsis` (`unduhin_0.1.0_x64-setup.exe`) melalui `tauri-apps/tauri-action@v0` dengan `releaseDraft: true`, terstruktur untuk dapat berjalan paralel bersama job `apps/android/` di masa depan.

