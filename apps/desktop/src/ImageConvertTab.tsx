import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { LocalFileInfo } from "./MediaConvertTab";

type ImageFormat = "jpg" | "png" | "webp" | "bmp" | "ico" | "pdf";

interface ImageConvertTabProps {
  formatBytes: (bytes: number) => string;
}

const IMAGE_FORMATS: { value: ImageFormat; label: string }[] = [
  { value: "jpg", label: "JPG" },
  { value: "png", label: "PNG" },
  { value: "webp", label: "WEBP" },
  { value: "bmp", label: "BMP" },
  { value: "ico", label: "ICO" },
  { value: "pdf", label: "PDF" },
];

export function ImageConvertTab({ formatBytes }: ImageConvertTabProps) {
  const [files, setFiles] = useState<LocalFileInfo[]>([]);
  const [format, setFormat] = useState<ImageFormat>("pdf");
  const [converting, setConverting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [savedPaths, setSavedPaths] = useState<string[]>([]);

  async function handlePickImages() {
    if (converting) return;
    setError(null);
    try {
      const chosen = await open({
        multiple: true,
        title: "Pilih Gambar Lokal",
        filters: [
          {
            name: "Gambar",
            extensions: ["jpg", "jpeg", "png", "webp", "bmp", "ico"],
          },
        ],
      });
      if (!chosen) return;
      const list = Array.isArray(chosen) ? chosen : [chosen];
      if (list.length === 0) return;

      const infos = await invoke<LocalFileInfo[]>("inspect_local_files", { paths: list });
      setFiles((prev) => {
        const seen = new Set(prev.map((item) => item.path));
        const merged = [...prev];
        for (const item of infos) {
          if (!seen.has(item.path)) {
            merged.push(item);
            seen.add(item.path);
          }
        }
        return merged;
      });
      setSavedPaths([]);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    }
  }

  function handleRemove(path: string) {
    if (converting) return;
    setFiles((prev) => prev.filter((item) => item.path !== path));
  }

  function handleClear() {
    if (converting) return;
    setFiles([]);
    setSavedPaths([]);
    setError(null);
  }

  async function handleConvert() {
    if (files.length === 0 || converting) return;
    setConverting(true);
    setError(null);
    setSavedPaths([]);

    try {
      const outputs = await invoke<string[]>("convert_images", {
        inputPaths: files.map((f) => f.path),
        format,
      });
      setSavedPaths(outputs);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setConverting(false);
    }
  }

  return (
    <section className="card main-card">
      <div className="panel-head">
        <div>
          <h2 className="panel-title">Konversi Gambar &amp; Gambar ke PDF</h2>
          <p className="field-hint">
            Diproses langsung di Rust tanpa internet dan tanpa biner eksternal.
          </p>
        </div>
        <span className="offline-badge">100% Offline</span>
      </div>

      <div className="picker-row">
        <button
          type="button"
          className="btn-secondary"
          onClick={() => void handlePickImages()}
          disabled={converting}
        >
          Pilih Gambar
        </button>
        {files.length > 0 && (
          <button
            type="button"
            className="btn-ghost"
            onClick={handleClear}
            disabled={converting}
          >
            Bersihkan ({files.length})
          </button>
        )}
        <span className="field-hint">Mendukung JPG, PNG, WEBP, BMP, ICO (maks 50 MB/file)</span>
      </div>

      {files.length > 0 && (
        <ul className="selected-file-list" aria-label="Daftar gambar terpilih">
          {files.map((file, idx) => (
            <li key={file.path} className="selected-file-item">
              <div className="selected-file-meta">
                <span className="muted-mono">{idx + 1}.</span>
                <span className="file-pill-name">{file.name}</span>
                <span className="muted-mono">{formatBytes(file.size_bytes)}</span>
              </div>
              <button
                type="button"
                className="btn-icon-remove"
                onClick={() => handleRemove(file.path)}
                disabled={converting}
                aria-label={`Hapus ${file.name}`}
              >
                &times;
              </button>
            </li>
          ))}
        </ul>
      )}

      <div className="controls-row">
        <div className="format-group" role="radiogroup" aria-label="Pilih format output gambar">
          {IMAGE_FORMATS.map((item) => (
            <button
              key={item.value}
              type="button"
              role="radio"
              aria-checked={format === item.value}
              className={`format-btn ${format === item.value ? "active" : ""}`}
              onClick={() => setFormat(item.value)}
              disabled={converting}
            >
              {item.label}
            </button>
          ))}
        </div>

        <div className="action-buttons">
          <button
            type="button"
            className="btn-primary"
            onClick={() => void handleConvert()}
            disabled={files.length === 0 || converting}
          >
            {converting
              ? "Memproses..."
              : format === "pdf" && files.length > 1
                ? `Gabung ${files.length} Gambar ke PDF`
                : `Konversi ke ${format.toUpperCase()}`}
          </button>
        </div>
      </div>

      <p className="field-hint">
        {format === "pdf"
          ? "Mode PDF menggabungkan semua gambar terpilih menjadi 1 file PDF (1 gambar per halaman)."
          : format === "ico"
            ? "Mode ICO otomatis mengecilkan gambar melebihi 256×256 piksel dengan rasio aspek terjaga."
            : "Setiap gambar akan disimpan ke folder Downloads tanpa menimpa file yang sudah ada."}
      </p>

      {savedPaths.length > 0 && (
        <div className="alert-success">
          <strong>
            {savedPaths.length === 1
              ? "Berhasil disimpan ke Downloads:"
              : `${savedPaths.length} file berhasil disimpan ke Downloads:`}
          </strong>
          {savedPaths.map((out) => (
            <code key={out} className="saved-path">
              {out}
            </code>
          ))}
        </div>
      )}

      {error && (
        <div className="alert-error">
          <p>{error}</p>
        </div>
      )}
    </section>
  );
}
