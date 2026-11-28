# Checklist Uji UI Manual ("Lite Glass" & PWA)

> Jalankan setelah menyalakan server Web Edition (`127.0.0.1:8000`) dan membuka di browser desktop/HP.

| ID | Skenario Uji | Perangkat / Kondisi | Ekspektasi Lulus | Status |
|---|---|---|---|---|
| **UI-01** | Responsif sidebar & layar (`360px`, `768px`, `1200px`, `1920px`) | DevTools Responsive / HP | `< 768px`: bottom tab bar aman safe-area; `768–1199px`: sidebar ikon saja; `>= 1200px`: sidebar penuh + grid 2 kolom di `Unduh`; nol scroll horizontal. | |
| **UI-02** | Status koneksi real-time (matikan Wi-Fi, putus Tailscale, tidurkan host) | HP & Desktop | Pil status berubah sesuai keadaan (`Memeriksa...` -> `Offline`/`Host Mati`/`Online`) tanpa kedip (< 1,5s); tab `YouTube` nonaktif saat offline dan pulih otomatis + toast saat online. | |
| **UI-03** | Mode Gelap, Terang, Otomatis | Desktop & HP | Tema mengikuti OS pada `Otomatis`, dan berubah seketika saat memilih `Terang`/`Gelap`; teks tetap terbaca jelas. | |
| **UI-04** | Kontras Tinggi Windows & Teks Besar OS | Windows High Contrast + OS Font 150% | Border & teks tetap tegas, tombol tetap `>= 44px`, tidak ada teks terpotong. | |
| **UI-05** | `prefers-reduced-motion` & `prefers-reduced-transparency` | Aktifkan di OS/DevTools | Tidak ada animasi transisi; elemen kaca berubah solid (`alpha=1`, `blur=0`). | |
| **UI-06** | Alur Token via Tautan/QR (`#t=...` / `#token=...`) | Desktop & HP | Browser otomatis login lalu menghapus `#token=...` dari address bar (`history.replaceState`); tombol "Akhiri sesi" memunculkan dialog konfirmasi. | |
| **UI-07** | Mode Offline L1 & L2 | Putuskan internet host | Pil header berubah `Offline`, tombol YouTube nonaktif, tab `Konversi File` tetap bisa mengunggah & mengonversi file `< 500 MiB`. | |
| **UI-08** | Simpan File di Android & iOS PWA Standalone | Chrome Android & Safari iOS (Add to Home Screen) | Android menyimpan ke folder `Downloads`; iOS PWA memunculkan Share Sheet (`Save to Files`) tanpa terjebak WebView. | |
| **UI-09** | Saklar biner `Efek kaca` (`Nyala` / `Mati`) (`[REVISI-R2b]`) | HP nyata, Windows High Contrast, & DevTools `prefers-reduced-transparency` | Mengubah saklar langsung menyalakan/mematikan blur pada sidebar & job panel; scroll tetap lancar; saat `prefers-reduced-transparency: reduce` aktif, saklar terkunci `Mati` dengan label *"Dimatikan oleh pengaturan sistem"*. | |
