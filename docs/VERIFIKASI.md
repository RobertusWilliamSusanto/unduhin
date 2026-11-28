# Verifikasi Teknis & Keamanan (`unduhin` Web Edition) `[REVISI-F0.3]`

> **Tanggal Verifikasi:** `2026-11-29`
> **Prinsip:** Seluruh verifikasi lokal dijalankan **tanpa mengunduh media** dan **tanpa panggilan jaringan ke YouTube**.

---

## A1(a) `yt-dlp`: `allowed_extractors` & `extractor_key`

- **Metode Verifikasi:** Inspeksi langsung kode terpasang di `.venv/Lib/site-packages/yt_dlp/` (`version.py`, `YoutubeDL.py`, `extractor/youtube/*.py`).
- **Hasil `[FAKTA dari repo]` (`yt-dlp==2026.10.26`):**
  - `YoutubeDL.py` mendokumentasikan `allowed_extractors`: *"List of regexes to match against extractor names that are allowed"*.
  - Daftar `IE_NAME` di modul `yt_dlp/extractor/youtube/`:
    - `_video.py`: `'youtube'` (`YoutubeIE`, `extractor_key` = `'Youtube'`)
    - `_tab.py`: `'youtube:tab'`, `'youtube:playlist'`
    - `_clip.py`: `'youtube:clip'`
    - `_redirect.py`: `'youtube:user'`, `'youtube:favorites'`, `'youtube:watchlater'`, `'youtube:shorts:pivot:audio'`, `'youtube:consent'`
    - `_search.py`: `'youtube:search'`, `'youtube:music:search_url'`
    - `_mistakes.py`: `'youtube:truncated_url'`, `'youtube:truncated_id'`
    - `_notifications.py`: `'youtube:notif'`
- **Keputusan:** Untuk mode ketat Web Edition (hanya video tunggal YouTube), gunakan `allowed_extractors: ["^youtube$"]` (regex berjangkar) dan verifikasi pasca-`extract_info` bahwa `extractor_key == "Youtube"` serta `webpage_url` berada di allowlist hostname YouTube.

---

## A1(b) `yt-dlp` Memanggil Deno (Flag, Izin, Risiko Sisa)

- **Metode Verifikasi:** Inspeksi `yt_dlp/extractor/youtube/jsc/_builtin/deno.py` dan `yt_dlp/utils/_jsruntime.py`.
- **Hasil `[FAKTA dari repo]`:**
  - `DenoJCP._DENO_BASE_OPTIONS = ['--ext=js', '--no-code-cache', '--no-prompt', '--no-remote', '--no-lock', '--node-modules-dir=none', '--no-config']`.
  - Ditambah `--cached-only` (dan `--no-npm` jika tidak memakai `DENO_NPM`), lalu dieksekusi sebagai `deno run <options> -` via `stdin`.
  - **Izin Jaringan & Berkas:** `yt-dlp` **tidak** melewatkan flag `--allow-*` atau `-A` apa pun. Di Deno, seluruh izin bersifat *default-deny* (tanpa `--allow-net`, `--allow-read`, `--allow-write`, `--allow-env`, atau `--allow-run`).
- **Risiko Sisa:** `DenoJCP._get_env_options()` menyalin `os.environ.copy()` ke `env` proses anak Deno (meski skrip JS di dalam Deno tidak bisa membacanya tanpa `--allow-env`). Tetap pastikan tidak ada rahasia sensitif di environment host.

---

## A1(c) Perilaku `ipaddress` Python (`is_global` vs `is_private`)

- **Perintah Verifikasi:**
  ```powershell
  .venv\Scripts\python.exe -c "import ipaddress; addrs=['100.64.0.1','::ffff:127.0.0.1','::1','169.254.169.254','0.0.0.0','10.0.0.1','192.168.1.1','8.8.8.8']; [print(a, 'is_global=', ipaddress.ip_address(a).is_global, 'is_private=', ipaddress.ip_address(a).is_private, 'mapped=', getattr(ipaddress.ip_address(a), 'ipv4_mapped', None)) for a in addrs]"
  ```
- **Output Aktual (`Python 3.13` di `.venv`):**
  - `100.64.0.1`: `is_global=False`, `is_private=False` (**PENTING:** CGNAT/Tailscale `100.64.0.0/10` lolos jika hanya cek `is_private`!)
  - `::ffff:127.0.0.1`: `is_global=False`, `is_private=True`, `ipv4_mapped=127.0.0.1`
  - `::1`: `is_global=False`, `is_private=True`
  - `169.254.169.254`: `is_global=False`, `is_private=True`
  - `0.0.0.0`: `is_global=False`, `is_private=True`
  - `10.0.0.1` / `192.168.1.1`: `is_global=False`, `is_private=True`
  - `8.8.8.8`: `is_global=True`, `is_private=False`
- **Keputusan:** Validator SSRF wajib unwrap `ip.ipv4_mapped` terlebih dahulu lalu menolak setiap IP dengan `not ip.is_global`.

---

## A1(d) Starlette/FastAPI & Uvicorn Hardening

- **Metode Verifikasi:** Inspeksi `starlette.middleware.trustedhost.TrustedHostMiddleware` (`starlette==1.10.0`, `fastapi==0.162.4`, `uvicorn==0.54.0` di `.venv`) dan dokumentasi FastAPI/Uvicorn.
- **Hasil `[FAKTA dari repo & terverifikasi]`:**
  - `TrustedHostMiddleware` mem-parsing `Host` via `parse_host_header` (mengambil hostname tanpa port) dan mengembalikan `400 Invalid host header` jika tidak cocok. Set `www_redirect=False` dan isi `allowed_hosts` secara eksplisit (`["127.0.0.1", "localhost"]` + maks 1 `<host>.<tailnet>.ts.net`, tanpa wildcard).
  - Nonaktifkan docs bawaan: `FastAPI(docs_url=None, redoc_url=None, openapi_url=None)`.
  - Uvicorn: `server_header=False` (`--no-server-header`) dan `access_log=False` (`--no-access-log`) agar tidak membocorkan header `Server: uvicorn` maupun URL/query di access log.

---

## A1(e) Perilaku Cookie `Secure` pada `http://127.0.0.1` & `http://localhost`

- **Hasil `[FAKTA terverifikasi]`** (diakses `2026-11-29`, sumber: [flaviocopes.com](https://flaviocopes.com/cookies-localhost-safari/) & [MDN Set-Cookie](https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/Set-Cookie)):
  - **Chrome & Firefox:** Mengizinkan cookie `Secure` pada `http://localhost` dan `http://127.0.0.1`.
  - **Safari (WebKit):** **Menolak** cookie `Secure` pada `http://localhost` maupun `http://127.0.0.1` karena transport-nya bukan `https://`.
- **Strategi Cookie Dua Konteks:**
  - Saat request datang melalui `https://` (mis. Tailscale Serve yang mengirim `X-Forwarded-Proto: https` atau skema HTTPS): set `HttpOnly; SameSite=Lax; Secure; Path=/`.
  - Saat request datang melalui `http://` langsung pada `127.0.0.1` / `localhost`: set `HttpOnly; SameSite=Lax; Path=/` (tanpa `Secure`, agar Safari lokal tetap berfungsi).

---

## A1(f) Tailscale Serve: `Host` Header, Certificate Transparency, & Mode Offline

- **Hasil `[FAKTA terverifikasi]`** (diakses `2026-11-29`):
  - **Forward `Host` header:** Tailscale Serve memutus TLS dan meneruskan header `Host` asli (`<node>.<tailnet>.ts.net`) ke `127.0.0.1` ([Tailscale Serve docs](https://tailscale.com/kb/1312/serve)).
  - **Certificate Transparency (CT):** Sertifikat `*.ts.net` diterbitkan oleh CA publik (Let's Encrypt), sehingga FQDN `<node>.<tailnet>.ts.net` tercatat di **log Certificate Transparency publik** ([Tailscale HTTPS docs](https://tailscale.com/kb/1153/enabling-https)). **Implikasi:** Gunakan nama host yang netral (mis. `media-box`, bukan nama asli/NIK/identitas pribadi).
  - **Koneksi saat internet mati:** Tailscale **tidak dapat diinisialisasi/mulai** tanpa koneksi internet ke *coordination server*. Jika koneksi sudah aktif sebelum internet putus, jalur P2P di LAN yang sama *mungkin* bertahan sementara, namun tidak dijamin ([Tailscale KB](https://tailscale.com/kb/1021/install-windows)) — **PERLU VERIFIKASI** di lapangan (uji putus WAN saat tunnel sudah aktif).

---

## R0 Verifikasi UI v2 & Status Real-Time (`2026-11-29`)

- **Baseline terukur (`feat/ui-v2`):** aset statis `46,337 B` raw / `13,229 B` gzip; `import unduhin.web.app` = `523.5 ms`; `create_app()` = `51.4 ms`; TLS handshake `ssl.create_default_context()` ke `www.youtube.com:443` = `87.6 ms` (berhasil di Windows Python 3.13); `node v24.14.0` tersedia lokal untuk menguji reducer JS.
- **Browser API & CSS (`[FAKTA terverifikasi]`, diakses `2026-11-29`):**
  - `navigator.onLine` hanya mendeteksi status antarmuka jaringan lokal, bukan keterjangkauan internet ([MDN navigator.onLine](https://developer.mozilla.org/en-US/docs/Web/API/Navigator/onLine)).
  - Page Visibility API (`visibilitychange`) menghentikan polling saat tab tersembunyi ([MDN Page Visibility](https://developer.mozilla.org/en-US/docs/Web/API/Page_Visibility_API)).
  - `AbortController` + `setTimeout` membatalkan `fetch` setelah timeout 4 detik ([MDN AbortController](https://developer.mozilla.org/en-US/docs/Web/API/AbortController)).
  - `<dialog>` (`.showModal()`/`.close()`), `@container` ([MDN Container Queries](https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_containment/Container_queries)), dan `color-scheme: light dark` + `scrollbar-color` ([MDN scrollbar-color](https://developer.mozilla.org/en-US/docs/Web/CSS/scrollbar-color)) didukung untuk scrollbar gelap/terang.
- **Vercel Hobby (`[FAKTA terverifikasi]`, diakses `2026-11-29`):** Hanya untuk penggunaan **pribadi / non-komersial** ([Vercel Terms](https://vercel.com/legal/terms)).
