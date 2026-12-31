# Third-Party Licenses & Attributions

`unduhin` is open-source software licensed under the [MIT License](LICENSE).

## Runtime Engines (Downloaded Locally, Not Bundled)

To comply with open-source licensing and keep the Windows installer clean, `unduhin` does **not** bundle static media or runtime binaries inside the installer. On first launch, the application downloads official releases directly into the user's local application data folder and verifies each download with SHA-256 checksums.

| Component | License | Source / Attribution |
|---|---|---|
| **yt-dlp** | The Unlicense | https://github.com/yt-dlp/yt-dlp |
| **FFmpeg** (`BtbN/FFmpeg-Builds` `win64-lgpl-shared`) | GNU Lesser General Public License (LGPL) v2.1 or later | https://github.com/BtbN/FFmpeg-Builds |
| **Deno** | MIT License | https://github.com/denoland/deno |

## Desktop Framework & Bundled Libraries

### Tauri v2
- **License:** MIT OR Apache-2.0
- **Source:** https://github.com/tauri-apps/tauri

### Frontend Dependencies (`apps/desktop/package.json`)
- **React & React DOM** (`react`, `react-dom`) — MIT License (https://github.com/facebook/react)
- **@tauri-apps/api** & **@tauri-apps/plugin-dialog** — MIT OR Apache-2.0
- **pdfjs-dist** (Mozilla PDF.js) — Apache-2.0 License (https://github.com/mozilla/pdf.js)
- **Vite** (`vite`, `@vitejs/plugin-react`) — MIT License
- **TypeScript** — Apache-2.0 License

### Rust Dependencies (`apps/desktop/src-tauri/Cargo.toml`)
- **serde / serde_json** — MIT OR Apache-2.0
- **tokio** — MIT License
- **reqwest** — MIT OR Apache-2.0
- **rustls** (via `reqwest` `rustls-tls`) — Apache-2.0 OR ISC OR MIT
- **sha2 / hex** — MIT OR Apache-2.0
- **zip** — MIT License
- **url** — MIT OR Apache-2.0
- **uuid** — Apache-2.0 OR MIT
- **windows-sys** — MIT OR Apache-2.0
- **tauri-plugin-dialog** — MIT OR Apache-2.0
- **image** (`image-rs/image`) — MIT OR Apache-2.0
- **pdf-writer** (`typst/pdf-writer`) — MIT OR Apache-2.0
- **lopdf** (`J-F-Liu/lopdf`) — MIT License (https://crates.io/crates/lopdf)
- **quick-xml** (`tafia/quick-xml`) — MIT License (https://crates.io/crates/quick-xml)
- **calamine** (`tafia/calamine`) — MIT License (https://crates.io/crates/calamine)
- **rust_xlsxwriter** (`jmcnamara/rust_xlsxwriter`) — MIT OR Apache-2.0 (https://crates.io/crates/rust_xlsxwriter)
