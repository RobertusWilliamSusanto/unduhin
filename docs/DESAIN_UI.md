# Spesifikasi Desain UI "Lite Glass" (`unduhin` Web Edition)

> **Status:** Spesifikasi Tahap U1 (di branch `feat/ui-lite-glass`).
> **Referensi:** [`AGENTS.md`](../AGENTS.md), [`docs/ARSITEKTUR.md`](ARSITEKTUR.md), [`docs/RISIKO_SISA.md`](RISIKO_SISA.md).

---

## 1. Verifikasi Dukungan Browser & CSP (U0, diakses `2026-11-29`)

| Fitur | Status Terverifikasi | Sumber | Strategi Aman |
|---|---|---|---|
| `backdrop-filter` | `[FAKTA terverifikasi]` Gunakan `-webkit-backdrop-filter` sebelum `backdrop-filter` untuk kompatibilitas Safari/WebKit | [MDN backdrop-filter](https://developer.mozilla.org/en-US/docs/Web/CSS/backdrop-filter) | Deklarasikan `@supports not ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px)))` dengan permukaan solid kontras sama |
| `prefers-reduced-transparency` | `[FAKTA terverifikasi]` Media query CSS (`reduce` / `no-preference`) | [MDN prefers-reduced-transparency](https://developer.mozilla.org/en-US/docs/Web/CSS/@media/prefers-reduced-transparency) | Otomatis turunkan `--glass-alpha` ke `1` (solid) & `--glass-blur: 0px` |
| `prefers-contrast` & `forced-colors` | `[FAKTA terverifikasi]` Media query CSS (`high` / `forced`) | [MDN prefers-contrast](https://developer.mozilla.org/en-US/docs/Web/CSS/@media/prefers-contrast) | Pertegas border `1px` -> `2px` solid & matikan transparansi |
| `dvh` & `env(safe-area-inset-*)` | `[FAKTA terverifikasi]` Unit tinggi dinamis & safe-area | [MDN env()](https://developer.mozilla.org/en-US/docs/Web/CSS/env) | Pakai `min-height: 100vh; min-height: 100dvh;` + `viewport-fit=cover` |
| `color-scheme` | `[FAKTA terverifikasi]` Menyelaraskan kontrol form & scrollbar OS | [MDN color-scheme](https://developer.mozilla.org/en-US/docs/Web/CSS/color-scheme) | `<meta name="color-scheme" content="light dark">` + `:root { color-scheme: light dark; }` |
| CSSOM `el.style.setProperty()` | `[FAKTA terverifikasi]` Diizinkan di bawah CSP `style-src 'self'` (berbeda dengan atribut `style="..."` yang diblokir) | [MDN CSP style-src](https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/Content-Security-Policy/style-src) | Dilarang atribut `style=` di HTML; gunakan class CSS atau `style.setProperty` / `<progress>` |

---

## 2. Sistem Token Desain (Satu Sumber Kebenaran di `style.css`)

- **Spasi & Bentuk:** Grid `4pt` (`4px`, `8px`, `12px`, `16px`, `24px`); radius `16px` (`--radius-md`), `24px` (`--radius-lg`), `9999px` (`--radius-pill`). Target sentuh `>= 44px`, input font `>= 16px` (mencegah auto-zoom iOS).
- **Tipografi:** `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`; angka progres memakai `font-variant-numeric: tabular-nums`.
- **Warna (Satu Hue Aksen Teal `#0F6B5C` + Skala Tonal):**
  - **Light Mode:** `--bg: #F3F6F5`, `--surface-raised: #FFFFFF`, `--glass-bg: rgba(255, 255, 255, var(--glass-alpha))`, `--text: #141A18`, `--text-muted: #4A5552`, `--accent: #0F6B5C`, `--accent-strong: #0B5347`.
  - **Dark Mode:** `--bg: #0E1412`, `--surface-raised: #17201D`, `--glass-bg: rgba(23, 32, 29, var(--glass-alpha))`, `--text: #F0F5F3`, `--text-muted: #A7B5B0`, `--accent: #2CA58D`, `--accent-strong: #3CC0A5`.
  - **Semantik:** `--ok: #157F4A` (dark `#34D399`), `--warn: #9A5B00` (dark `#FBBF24`), `--err: #B42318` (dark `#F87171`), `--info: #0E6BA8` (dark `#38BDF8`).
- **3 Level Permukaan & Batas Blur (`<= 3` elemen bersamaan):**
  1. **Dasar solid + Mesh CSS murni** (2–3 `radial-gradient` lembut bernuansa aksen).
  2. **Kartu Raised** (nyaris solid, bayangan berlapis halus, tanpa blur).
  3. **Kaca (*Lite Glass*)** (`backdrop-filter: blur(var(--glass-blur)) saturate(var(--glass-sat))`, border sorotan `1px`, *highlight* inset atas) **HANYA** pada: (a) Header sticky, (b) Panel/Bottom-sheet status job, (c) Dialog konfirmasi.
- **Efek Kaca (`[REVISI-R2b]`):** Saklar biner `Efek kaca` (`data-glass="on|off"`, satu set parameter: `--glass-blur: 18px; --glass-sat: 155%; --glass-alpha: 0.78;`). Seluruh `backdrop-filter` hanya aktif di bawah `:root[data-glass="on"] .glass-surface`; jika `off` atau `prefers-reduced-transparency: reduce`, permukaan menjadi solid (`--surface-raised`) dan saklar dinonaktifkan dengan keterangan *"Dimatikan oleh pengaturan sistem"*.
- **Gerak:** `150–220ms`, hanya `transform` & `opacity` (tekan tombol `scale(0.98)`), mati total pada `@media (prefers-reduced-motion: reduce)`.

---

## 3. Wireframe ASCII (Mobile 390px & Desktop 560–720px)

```text
Mobile (390px)                               Desktop (560-720px terpusat)
+-----------------------------------+        +-------------------------------------------+
| [unduhin] [●Online] [ID|EN] [⚙]   | <--    | [unduhin]    [● Online] [ID|EN] [Tema/Efek]|
+-----------------------------------+        +-------------------------------------------+
| [ YouTube ]  [ Konversi File ]    |        |      [ YouTube ]    [ Konversi File ]      |
| +-------------------------------+ |        | +---------------------------------------+ |
| | URL YouTube         [Tempel]  | |        | | URL YouTube                 [Tempel]  | |
| | [youtube.com]                 | |        | | [youtube.com]                         | |
| | [ Video MP4 | Audio MP3 ]     | |        | | [ Video MP4 | Audio MP3 ]             | |
| | [       Mulai Unduh         ] | |        | | [           Mulai Unduh             ] | |
| +-------------------------------+ |        | +---------------------------------------+ |
| Catatan Legal (selalu terlihat)   |        | Catatan Legal (selalu terlihat)           |
|===================================|        |===========================================|
| / Bottom Sheet Job (Kaca)       \ |        | / Panel Status Job (Kaca)               \ |
| | (✓)>(●)>( )>( )  45%          | |        | | (✓)Val > (●)Unduh > ( )Konv > ( )Siap | |
| | [=========>--------]          | |        | | [===============>--------] 45%        | |
| | [Simpan File]  [Batalkan]     | |        | | [Simpan File] [Mulai Lagi] [Batalkan] | |
| \ Dihapus otomatis dalam 29 mnt / |        | \ Dihapus otomatis dalam 29 menit       / |
+-----------------------------------+        +-------------------------------------------+
```

---

## 4. Anggaran Performa & Daftar Perbaikan UX (UX-01..UX-11)

- **Baseline U0 (diukur):** Total aset statis `19,607 B` raw / `6,771 B` gzip (`style.css` `932 B` gz, `app.js` `3,262 B` gz).
- **Anggaran Target (`[USULAN]`):** Total aset `<= 60 KB` gzip; CSS `<= 15 KB` gzip; JS `<= 30 KB` gzip; `0` web font; `0` gambar raster (hanya SVG `icon.svg`); `<= 3` elemen `backdrop-filter` bersamaan; animasi hanya `transform`/`opacity`.

| ID | Perbaikan UX | Status |
|---|---|---|
| **UX-01** | Header sticky + pil status Online/Offline + segmented bahasa ID\|EN + menu Tema/Efek | Direncanakan (U2) |
| **UX-02** | Navigasi tab/segmented "YouTube" \| "Konversi File" (badge Offline) | Direncanakan (U2) |
| **UX-03** | Input URL + tombol Tempel (Clipboard API bila tersedia) + chip hostname + validasi inline | Direncanakan (U2) |
| **UX-04** | Segmented format Video MP4 \| Audio MP3 | Direncanakan (U2) |
| **UX-05** | Zona drop/pilih file kustom (input aksesibel tersembunyi) + pra-cek 500 MiB + info nama/ukuran | Direncanakan (U3) |
| **UX-06** | Semua status job, error, label lewat i18n ID/EN (nol string mentah dari server) | Direncanakan (U2) |
| **UX-07** | Job sheet (bottom sheet di mobile) + stepper 4 tahap + `tabular-nums` + TTL countdown + Mulai lagi | Direncanakan (U3) |
| **UX-08** | Toast / pengumuman status via `aria-live="polite"` | Direncanakan (U2) |
| **UX-09** | Layar sesi: auto-login `#t=` / `#token=` + tombol Tempel/Tampilkan + countdown lockout + dialog konfirmasi Akhiri Sesi | Direncanakan (U3) |
| **UX-10** | Mode Terang/Gelap/Otomatis + saklar biner `Efek kaca` (`on`/`off`) di `localStorage` | Selesai (`REVISI-R2b`) |
| **UX-11** | Catatan legal selalu terlihat, kontras WCAG 2.2 AA (`>= 4.5:1`) | Direncanakan (U2) |
