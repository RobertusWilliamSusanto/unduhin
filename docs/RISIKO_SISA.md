# Risiko Sisa & Item `PERLU VERIFIKASI` (`unduhin` Web Edition)

1. **TOCTOU DNS pada `yt-dlp` Internal HTTP Client:**
   - Validator melakukan resolusi DNS dan menolak `not ip.is_global` sebelum `extract_info`, serta memeriksa `allowed_extractors=["^youtube$"]` dan `extractor_key == "Youtube"` pasca-`extract_info`.
   - Namun, HTTP client internal `yt-dlp` melakukan resolusi DNS dan koneksi sendiri saat mengunduh, sehingga perubahan IP di antara dua fase (TOCTOU) tidak dapat dihentikan sepenuhnya tanpa *custom socket/proxy hook*.
2. **Environment Variable ke Proses Anak Deno:**
   - `yt-dlp` menjalankan `deno run` tanpa flag `--allow-*` (*default-deny* sandbox), tetapi meneruskan `os.environ.copy()` ke environment proses anak. Pastikan tidak ada rahasia sensitif di environment host.
3. **Tailscale L3 Saat Internet Mati (`PERLU VERIFIKASI`):**
   - Tailscale tidak dapat diinisialisasi tanpa internet. Uji lapangan di **W05** (`docs/MANUAL_TEST.md`) diperlukan untuk memverifikasi apakah koneksi P2P LAN yang sudah aktif bertahan saat WAN terputus.
4. **Unduhan iOS PWA Standalone & File Besar:**
   - iOS PWA menggunakan `fetch()` Blob + `navigator.share()`. File berukuran sangat besar dapat dibatasi oleh kapasitas RAM Safari iOS.
5. **Lisensi Bundling FFmpeg (`PERLU VERIFIKASI` jika dibundel):**
   - Saat ini `unduhin` hanya memanggil `ffmpeg` eksternal (`subprocess`, `shell=False`). Jika kelak biner FFmpeg statis (`--enable-gpl`) dibundel dalam installer distribusi, kewajiban lisensi GPL/LGPL harus diverifikasi terlebih dahulu.
6. **Smoke Test Media Nyata & Uji Browser Nyata:**
   - Sesuai mandat, tidak ada unduhan YouTube nyata yang dijalankan oleh agent; jalankan **W01–W05** di `docs/MANUAL_TEST.md` dan checklist UI di `docs/MANUAL_UI_CHECK.md` secara manual.
7. **Audit UI "Lite Glass" (AU4):**
   - **XSS via judul/nama file:** seluruh metadata dirender via `textContent`; tanpa `innerHTML` atau handler inline.
   - **Efek Kaca & Kontras:** nilai terburuk `--glass-alpha: 0.78` telah diuji otomatis `>= 4.5:1` untuk Light & Dark; `@media (prefers-reduced-transparency: reduce)` dan `@media (prefers-contrast: high)` otomatis mematikan blur/transparansi.
   - **Storage & SW:** `localStorage` hanya menyimpan `unduhin_lang`, `unduhin_theme`, `unduhin_effect`; tidak pernah token, URL, atau riwayat; `sw.js` hanya cache aset statis versi `v4`.
8. **Audit UI v2 & Mode Demo (AU4):**
   - **Probe Koneksi (`/api/status`):** Jabat tangan TLS singkat ke satu host konstan (`www.youtube.com:443`) dibatasi oleh *active-client gate* (hanya aktif jika ada polling dalam 30 detik), cache `>= 5` detik, histeresis 2x gagal, dan rate limit per-sesi (`30/menit`). SSE sengaja tidak dipakai agar koneksi HTTP tetap sederhana di balik Tailscale Serve.
   - **Isolasi Mode Demo (`dist-demo/`):** Berkas `demo.html` dan `mock-api.js` terpisah dari `src/unduhin/web/static/`, diuji otomatis agar tidak pernah masuk ke paket produksi, dan memakai banner permanen `"DEMO: simulasi, tanpa unduhan nyata"`.
