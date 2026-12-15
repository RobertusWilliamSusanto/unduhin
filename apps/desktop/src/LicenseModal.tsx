import { useEffect } from "react";

interface LicenseModalProps {
  open: boolean;
  onClose: () => void;
}

const COMPONENTS = [
  {
    name: "unduhin",
    license: "MIT License",
    note: "Aplikasi desktop pengunduh & konverter media lokal (MP3/MP4, audio/video, gambar & PDF) tanpa iklan dan tanpa pelacakan.",
    url: "https://github.com/RobertusWilliamSusanto/unduhin",
  },
  {
    name: "Tauri v2",
    license: "MIT / Apache-2.0",
    note: "Kerangka aplikasi desktop ringan berbasis Rust dan WebView sistem.",
    url: "https://tauri.app",
  },
  {
    name: "yt-dlp",
    license: "The Unlicense",
    note: "Diunduh langsung dari rilis resmi GitHub ke folder data lokal pengguna (tidak dibundel di installer).",
    url: "https://github.com/yt-dlp/yt-dlp",
  },
  {
    name: "FFmpeg (BtbN LGPL Shared Build)",
    license: "LGPL v2.1+",
    note: "Build LGPL shared resmi (ffmpeg.exe, ffprobe.exe, dan DLL) diunduh terpisah ke folder data lokal pengguna dan diverifikasi SHA-256; tidak dibundel di installer.",
    url: "https://github.com/BtbN/FFmpeg-Builds",
  },
  {
    name: "Deno",
    license: "MIT License",
    note: "Runtime JavaScript aman untuk membantu yt-dlp menyelesaikan tantangan JS YouTube. Diunduh terpisah saat setup awal.",
    url: "https://github.com/denoland/deno",
  },
  {
    name: "image & pdf-writer (Rust crates)",
    license: "MIT / Apache-2.0",
    note: "Pustaka Rust murni untuk konversi gambar offline dan penggabungan gambar ke PDF tanpa dependensi C/sistem eksternal.",
    url: "https://crates.io/crates/image",
  },
  {
    name: "PDF.js (pdfjs-dist)",
    license: "Apache-2.0 License",
    note: "Renderer PDF lokal di WebView untuk mengekstrak halaman PDF menjadi gambar secara offline.",
    url: "https://github.com/mozilla/pdf.js",
  },
];

export function LicenseModal({ open, onClose }: LicenseModalProps) {
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="license-modal-title"
      onClick={onClose}
    >
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div>
            <h2 id="license-modal-title">Tentang &amp; Lisensi Terbuka</h2>
            <p className="modal-subtitle">
              unduhin v0.1.0 &middot; 100% gratis, lokal, tanpa telemetri
            </p>
          </div>
          <button
            type="button"
            className="btn-ghost"
            onClick={onClose}
            aria-label="Tutup modal lisensi"
          >
            Tutup
          </button>
        </div>

        <div className="license-list">
          {COMPONENTS.map((item) => (
            <article key={item.name} className="license-item">
              <div className="license-item-head">
                <strong>{item.name}</strong>
                <span className="license-badge">{item.license}</span>
              </div>
              <p>{item.note}</p>
              <code className="license-url">{item.url}</code>
            </article>
          ))}
        </div>
      </div>
    </div>
  );
}
