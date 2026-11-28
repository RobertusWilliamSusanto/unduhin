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
   - Sesuai mandat, tidak ada unduhan YouTube nyata yang dijalankan oleh agent; jalankan **W01–W05** di `docs/MANUAL_TEST.md` secara manual.
