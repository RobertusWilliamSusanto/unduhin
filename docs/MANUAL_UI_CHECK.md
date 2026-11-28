# Checklist Uji UI Manual ("Lite Glass" & PWA)

> Jalankan setelah menyalakan server Web Edition (`127.0.0.1:8000`) dan membuka di browser desktop/HP.

| ID | Skenario Uji | Perangkat / Kondisi | Ekspektasi Lulus | Status |
|---|---|---|---|---|
| **UI-01** | Responsif layar (`360px`, `390px`, `768px`, `1280px`) | DevTools Responsive / HP | Tidak ada horizontal scroll; di mobile job sheet tampil sebagai bottom sheet; di desktop kolom terpusat `<= 680px`. | |
| **UI-02** | Kelancaran scroll & intensitas efek (`Penuh` / `Lembut` / `Mati`) | HP Android kelas menengah & iPhone | Scroll lancar 60fps; mengganti efek langsung mengubah blur header/sheet; preferensi tersimpan saat reload. | |
| **UI-03** | Mode Gelap, Terang, Otomatis | Desktop & HP | Tema mengikuti OS pada `Otomatis`, dan berubah seketika saat memilih `Terang`/`Gelap`; teks tetap terbaca jelas. | |
| **UI-04** | Kontras Tinggi Windows & Teks Besar OS | Windows High Contrast + OS Font 150% | Border & teks tetap tegas, tombol tetap `>= 44px`, tidak ada teks terpotong. | |
| **UI-05** | `prefers-reduced-motion` & `prefers-reduced-transparency` | Aktifkan di OS/DevTools | Tidak ada animasi transisi; elemen kaca berubah solid (`alpha=1`, `blur=0`). | |
| **UI-06** | Alur Token via Tautan/QR (`#t=...` / `#token=...`) | Desktop & HP | Browser otomatis login lalu menghapus `#token=...` dari address bar (`history.replaceState`); tombol "Akhiri sesi" memunculkan dialog konfirmasi. | |
| **UI-07** | Mode Offline L1 & L2 | Putuskan internet host | Pil header berubah `Offline`, tombol YouTube nonaktif, tab `Konversi File` tetap bisa mengunggah & mengonversi file `< 500 MiB`. | |
| **UI-08** | Simpan File di Android & iOS PWA Standalone | Chrome Android & Safari iOS (Add to Home Screen) | Android menyimpan ke folder `Downloads`; iOS PWA memunculkan Share Sheet (`Save to Files`) tanpa terjebak WebView. | |
