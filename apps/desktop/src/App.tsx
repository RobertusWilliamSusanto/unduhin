import { FormEvent, useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ImageConvertTab } from "./ImageConvertTab";
import { LicenseModal } from "./LicenseModal";
import { MediaConvertTab } from "./MediaConvertTab";

type DownloadFormat = "mp3" | "mp4";
type ActiveTab = "download" | "media" | "image";

interface EngineStatus {
  ready: boolean;
  yt_dlp: boolean;
  ffmpeg: boolean;
  ffprobe: boolean;
  deno: boolean;
  bin_dir: string;
}

interface EngineSetupProgress {
  component: string;
  stage: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  step_index: number;
  total_steps: number;
  message: string;
}

interface DownloadProgress {
  stage: string;
  percent: number | null;
  speed: string | null;
  eta: string | null;
  message: string;
  output_path: string | null;
}

function formatSize(bytes: number): string {
  if (bytes < 1024 * 1024) {
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export default function App() {
  const [activeTab, setActiveTab] = useState<ActiveTab>("download");
  const [url, setUrl] = useState("");
  const [format, setFormat] = useState<DownloadFormat>("mp3");
  const [engineStatus, setEngineStatus] = useState<EngineStatus | null>(null);
  const [engineUpdating, setEngineUpdating] = useState(false);
  const [engineProgress, setEngineProgress] = useState<EngineSetupProgress | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);

  const [downloading, setDownloading] = useState(false);
  const [downloadProgress, setDownloadProgress] = useState<DownloadProgress | null>(null);
  const [downloadError, setDownloadError] = useState<string | null>(null);
  const [savedPath, setSavedPath] = useState<string | null>(null);
  const [showLicenses, setShowLicenses] = useState(false);

  const runEngineUpdate = useCallback(async () => {
    setEngineUpdating(true);
    setEngineError(null);
    try {
      const next = await invoke<EngineStatus>("update_engines");
      setEngineStatus(next);
    } catch (err) {
      setEngineError(typeof err === "string" ? err : String(err));
    } finally {
      setEngineUpdating(false);
    }
  }, []);

  useEffect(() => {
    let active = true;
    let unlistenEngine: (() => void) | undefined;
    let unlistenDownload: (() => void) | undefined;

    async function init() {
      unlistenEngine = await listen<EngineSetupProgress>("engine-setup-progress", (event) => {
        if (active) setEngineProgress(event.payload);
      });
      unlistenDownload = await listen<DownloadProgress>("download-progress", (event) => {
        if (active) setDownloadProgress(event.payload);
      });

      try {
        const status = await invoke<EngineStatus>("check_engine_status");
        if (!active) return;
        setEngineStatus(status);
        if (!status.ready) {
          await runEngineUpdate();
        }
      } catch (err) {
        if (active) {
          setEngineError(typeof err === "string" ? err : String(err));
        }
      }
    }

    void init();
    return () => {
      active = false;
      unlistenEngine?.();
      unlistenDownload?.();
    };
  }, [runEngineUpdate]);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!url.trim() || downloading || engineUpdating || !engineStatus?.ready) return;

    setDownloading(true);
    setDownloadError(null);
    setSavedPath(null);
    setDownloadProgress({
      stage: "inspecting",
      percent: null,
      speed: null,
      eta: null,
      message: "Memvalidasi tautan...",
      output_path: null,
    });

    try {
      const outputPath = await invoke<string>("start_download", { url, format });
      setSavedPath(outputPath);
    } catch (err) {
      setDownloadError(typeof err === "string" ? err : String(err));
    } finally {
      setDownloading(false);
    }
  }

  async function handleCancel() {
    try {
      await invoke<boolean>("cancel_download");
    } catch (err) {
      setDownloadError(typeof err === "string" ? err : String(err));
    }
  }

  const setupPercent =
    engineProgress?.total_bytes && engineProgress.total_bytes > 0
      ? Math.min(100, Math.round((engineProgress.downloaded_bytes / engineProgress.total_bytes) * 100))
      : null;

  const dlPercent =
    downloadProgress?.percent !== null && downloadProgress?.percent !== undefined
      ? Math.round(downloadProgress.percent)
      : null;

  const canDownload =
    Boolean(engineStatus?.ready) && !engineUpdating && !downloading && url.trim().length > 0;
  const ffmpegReady = Boolean(engineStatus?.ffmpeg && engineStatus?.ffprobe);

  return (
    <main className="app-shell">
      <header className="topbar">
        <div>
          <h1 className="brand-title">unduhin</h1>
          <p className="brand-subtitle">Pengunduh &amp; Konverter Media Lokal</p>
        </div>

        <div className="topbar-actions">
          <span
            className={`status-pill ${engineStatus?.ready ? "status-ready" : "status-pending"}`}
          >
            {engineUpdating
              ? "Menyiapkan Engine..."
              : engineStatus?.ready
                ? "Engine Siap"
                : "Setup Diperlukan"}
          </span>
          <button
            type="button"
            className="btn-secondary"
            onClick={() => void runEngineUpdate()}
            disabled={engineUpdating || downloading}
          >
            {engineUpdating ? "Mengunduh..." : "Update Engine"}
          </button>
          <button type="button" className="btn-ghost" onClick={() => setShowLicenses(true)}>
            Tentang &amp; Lisensi
          </button>
        </div>
      </header>

      <nav className="tab-bar" role="tablist" aria-label="Menu fitur utama">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "download"}
          className={`tab-btn ${activeTab === "download" ? "active" : ""}`}
          onClick={() => setActiveTab("download")}
        >
          Unduh URL
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "media"}
          className={`tab-btn ${activeTab === "media" ? "active" : ""}`}
          onClick={() => setActiveTab("media")}
        >
          Konversi Media
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "image"}
          className={`tab-btn ${activeTab === "image" ? "active" : ""}`}
          onClick={() => setActiveTab("image")}
        >
          Gambar &amp; PDF
        </button>
      </nav>

      {(engineUpdating || !engineStatus?.ready || engineError) && (
        <section className="card setup-card" aria-live="polite">
          <div className="setup-head">
            <strong>
              {engineStatus?.ready
                ? "Memperbarui Komponen Engine"
                : "Setup Awal Engine Lokal (~248 MB)"}
            </strong>
            {engineProgress && (
              <span className="muted-mono">
                Langkah {engineProgress.step_index}/{engineProgress.total_steps} &middot;{" "}
                {engineProgress.component}
              </span>
            )}
          </div>
          <p className="setup-desc">
            Mengunduh biner resmi <code>yt-dlp</code>, <code>Deno</code>, dan{" "}
            <code>FFmpeg (LGPL)</code> beserta verifikasi SHA-256 ke folder data lokal Anda.
          </p>

          {engineUpdating && (
            <>
              <div className="progress-track">
                <div
                  className={`progress-fill ${setupPercent === null ? "progress-indeterminate" : ""}`}
                  style={setupPercent !== null ? { width: `${setupPercent}%` } : undefined}
                />
              </div>
              <div className="progress-meta">
                <span>{engineProgress?.message ?? "Menghubungi server rilis resmi..."}</span>
                <span className="muted-mono">
                  {engineProgress?.downloaded_bytes
                    ? engineProgress.total_bytes
                      ? `${formatSize(engineProgress.downloaded_bytes)} / ${formatSize(engineProgress.total_bytes)} (${setupPercent ?? 0}%)`
                      : formatSize(engineProgress.downloaded_bytes)
                    : ""}
                </span>
              </div>
            </>
          )}

          {engineError && (
            <div className="alert-error">
              <p>{engineError}</p>
              <button
                type="button"
                className="btn-secondary"
                onClick={() => void runEngineUpdate()}
                disabled={engineUpdating}
              >
                Coba Unduh Engine Lagi
              </button>
            </div>
          )}
        </section>
      )}

      <div hidden={activeTab !== "download"}>
        <section className="card main-card">
          <form onSubmit={handleSubmit} className="download-form">
            <label htmlFor="yt-url" className="field-label">
              Tautan Video YouTube
            </label>
            <input
              id="yt-url"
              type="url"
              className="url-input"
              placeholder="https://www.youtube.com/watch?v=..."
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              disabled={downloading}
              autoComplete="off"
              spellCheck={false}
            />
            <p className="field-hint">
              Hanya <code>https://</code> dari domain resmi YouTube untuk satu video (playlist,
              live, dan konten DRM ditolak).
            </p>

            <div className="controls-row">
              <div className="format-group" role="radiogroup" aria-label="Pilih format output">
                <button
                  type="button"
                  role="radio"
                  aria-checked={format === "mp3"}
                  className={`format-btn ${format === "mp3" ? "active" : ""}`}
                  onClick={() => setFormat("mp3")}
                  disabled={downloading}
                >
                  Audio (MP3)
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={format === "mp4"}
                  className={`format-btn ${format === "mp4" ? "active" : ""}`}
                  onClick={() => setFormat("mp4")}
                  disabled={downloading}
                >
                  Video (MP4)
                </button>
              </div>

              <div className="action-buttons">
                {downloading && (
                  <button type="button" className="btn-danger" onClick={() => void handleCancel()}>
                    Batal
                  </button>
                )}
                <button type="submit" className="btn-primary" disabled={!canDownload}>
                  {downloading ? "Memproses..." : `Unduh ${format.toUpperCase()}`}
                </button>
              </div>
            </div>
          </form>

          {(downloading || downloadProgress) && (
            <div className="progress-box" aria-live="polite">
              <div className="progress-track">
                <div
                  className={`progress-fill ${dlPercent === null && downloading ? "progress-indeterminate" : ""}`}
                  style={{ width: `${dlPercent ?? (downloading ? 100 : 0)}%` }}
                />
              </div>
              <div className="progress-meta">
                <span>{downloadProgress?.message ?? "Menyiapkan unduhan..."}</span>
                <span className="muted-mono">
                  {[
                    dlPercent !== null ? `${dlPercent}%` : null,
                    downloadProgress?.speed ?? null,
                    downloadProgress?.eta ? `ETA ${downloadProgress.eta}` : null,
                  ]
                    .filter(Boolean)
                    .join(" • ")}
                </span>
              </div>
            </div>
          )}

          {savedPath && (
            <div className="alert-success">
              <strong>Berhasil disimpan ke Downloads:</strong>
              <code className="saved-path">{savedPath}</code>
            </div>
          )}

          {downloadError && (
            <div className="alert-error">
              <p>{downloadError}</p>
            </div>
          )}
        </section>
      </div>

      <div hidden={activeTab !== "media"}>
        <MediaConvertTab engineReady={ffmpegReady} formatBytes={formatSize} />
      </div>

      <div hidden={activeTab !== "image"}>
        <ImageConvertTab formatBytes={formatSize} />
      </div>

      <footer className="legal-footer">
        Catatan legal: gunakan fitur unduhan hanya untuk konten milik Anda sendiri, berlisensi
        Creative Commons, domain publik, atau dengan izin resmi dari pemegang hak cipta.
      </footer>

      <LicenseModal open={showLicenses} onClose={() => setShowLicenses(false)} />
    </main>
  );
}
