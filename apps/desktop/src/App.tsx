import { FormEvent, useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  EngineModal,
  type EngineScope,
  type EngineStatus,
  type EngineUpdateCheck,
} from "./EngineModal";
import { DocumentToolsTab } from "./DocumentToolsTab";
import { ImageConvertTab } from "./ImageConvertTab";
import { LicenseModal } from "./LicenseModal";
import { type EngineSetupProgress, MediaConvertTab } from "./MediaConvertTab";

type DownloadFormat = "mp3" | "mp4";
type ActiveTab = "download" | "media" | "image" | "document";

interface AppUpdateInfo {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  release_url: string;
}

const APP_VERSION_FALLBACK = "1.1.0";
const UPDATE_CHECK_STORAGE_KEY = "unduhin_last_update_check_ms";
const UPDATE_CHECK_COOLDOWN_MS = 24 * 60 * 60 * 1000;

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
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateCheck, setUpdateCheck] = useState<EngineUpdateCheck | null>(null);

  const [downloading, setDownloading] = useState(false);
  const [downloadProgress, setDownloadProgress] = useState<DownloadProgress | null>(null);
  const [downloadError, setDownloadError] = useState<string | null>(null);
  const [savedPath, setSavedPath] = useState<string | null>(null);
  const [showLicenses, setShowLicenses] = useState(false);
  const [showEngineModal, setShowEngineModal] = useState(false);

  const [checkingAppUpdate, setCheckingAppUpdate] = useState(false);
  const [appUpdateInfo, setAppUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [appUpdateStatus, setAppUpdateStatus] = useState<{
    kind: "idle" | "latest" | "error";
    message: string;
  }>({ kind: "idle", message: "" });

  const runEngineInstall = useCallback(async (scope: EngineScope) => {
    setEngineUpdating(true);
    setEngineError(null);
    setEngineProgress(null);
    try {
      const next = await invoke<EngineStatus>("update_engines", { scope });
      setEngineStatus(next);
      setUpdateCheck({
        has_installed_engines: next.media_ready || next.yt_dlp || next.deno,
        up_to_date: true,
        outdated_components: [],
        checked_components: [],
      });
    } catch (err) {
      setEngineError(typeof err === "string" ? err : String(err));
    } finally {
      setEngineUpdating(false);
    }
  }, []);

  const handleCheckUpdates = useCallback(async () => {
    if (checkingUpdates || engineUpdating) return;
    setCheckingUpdates(true);
    setEngineError(null);
    try {
      const result = await invoke<EngineUpdateCheck>("check_engine_updates");
      setUpdateCheck(result);
    } catch (err) {
      setEngineError(typeof err === "string" ? err : String(err));
    } finally {
      setCheckingUpdates(false);
    }
  }, [checkingUpdates, engineUpdating]);

  const handleCheckAppUpdate = useCallback(
    async (silent: boolean) => {
      if (checkingAppUpdate) return;
      if (!silent) {
        setCheckingAppUpdate(true);
        setAppUpdateStatus({ kind: "idle", message: "" });
      }
      try {
        localStorage.setItem(UPDATE_CHECK_STORAGE_KEY, String(Date.now()));
      } catch {
        // ignore storage errors
      }
      try {
        const info = await invoke<AppUpdateInfo>("check_app_update");
        setAppUpdateInfo(info);
        if (!silent && !info.has_update) {
          setAppUpdateStatus({
            kind: "latest",
            message: `Sudah versi terbaru (v${info.current_version})`,
          });
        }
      } catch (err) {
        if (!silent) {
          const msg = typeof err === "string" ? err : String(err);
          setAppUpdateStatus({
            kind: "error",
            message: msg.toLowerCase().includes("offline")
              ? "Gagal mengecek update (offline)"
              : msg,
          });
        }
      } finally {
        if (!silent) {
          setCheckingAppUpdate(false);
        }
      }
    },
    [checkingAppUpdate]
  );

  const handleOpenReleaseUrl = useCallback(async (releaseUrl: string) => {
    try {
      await invoke("open_release_url", { url: releaseUrl });
    } catch (err) {
      setAppUpdateStatus({
        kind: "error",
        message: typeof err === "string" ? err : String(err),
      });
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
        if (active) setEngineStatus(status);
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
  }, []);

  useEffect(() => {
    let shouldAutoCheck = true;
    try {
      const raw = localStorage.getItem(UPDATE_CHECK_STORAGE_KEY);
      if (raw) {
        const last = Number(raw);
        if (Number.isFinite(last) && Date.now() - last < UPDATE_CHECK_COOLDOWN_MS) {
          shouldAutoCheck = false;
        }
      }
    } catch {
      shouldAutoCheck = true;
    }
    if (shouldAutoCheck) {
      void handleCheckAppUpdate(true);
    }
  }, [handleCheckAppUpdate]);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!url.trim() || downloading || engineUpdating || !engineStatus?.youtube_ready) return;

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

  function openEngineUpdateShortcut() {
    setShowEngineModal(true);
    if (!updateCheck?.up_to_date) {
      void handleCheckUpdates();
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

  const mediaReady = Boolean(engineStatus?.media_ready);
  const youtubeReady = Boolean(engineStatus?.youtube_ready);
  const canDownload = youtubeReady && !engineUpdating && !downloading && url.trim().length > 0;

  let pillLabel = "Kelola Engine";
  let pillDotClass = "dot-pending";
  if (engineUpdating) {
    pillLabel = "Mengunduh Engine...";
  } else if (youtubeReady) {
    pillLabel = "Engine Siap";
    pillDotClass = "dot-ready";
  } else if (mediaReady) {
    pillLabel = "FFmpeg Siap";
    pillDotClass = "dot-ready";
  }

  return (
    <div className="desktop-layout">
      <aside className="sidebar" aria-label="Navigasi utama">
        <div className="sidebar-brand">
          <span className="brand-mark" aria-hidden="true">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none">
              <path
                d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14"
                stroke="currentColor"
                strokeWidth="2.2"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </span>
          <div>
            <h1 className="brand-title">unduhin</h1>
            <p className="brand-subtitle">Media Utility Lokal</p>
          </div>
        </div>

        <nav className="sidebar-nav" role="tablist" aria-label="Menu fitur">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "download"}
            className={`nav-item ${activeTab === "download" ? "active" : ""}`}
            onClick={() => setActiveTab("download")}
          >
            <svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="M12 4v10m0 0l-4-4m4 4l4-4M4 18h16"
                stroke="currentColor"
                strokeWidth="1.9"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            <span>Unduh URL</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "media"}
            className={`nav-item ${activeTab === "media" ? "active" : ""}`}
            onClick={() => setActiveTab("media")}
          >
            <svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="M4 7h11m0 0l-3-3m3 3l-3 3M20 17H9m0 0l3 3m-3-3l3-3"
                stroke="currentColor"
                strokeWidth="1.9"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            <span>Konversi Media</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "image"}
            className={`nav-item ${activeTab === "image" ? "active" : ""}`}
            onClick={() => setActiveTab("image")}
          >
            <svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <rect
                x="4"
                y="4"
                width="16"
                height="16"
                rx="2.5"
                stroke="currentColor"
                strokeWidth="1.8"
              />
              <path
                d="M8 15l3-3 3 3 2-2 2 2"
                stroke="currentColor"
                strokeWidth="1.8"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            <span>Gambar &amp; PDF</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "document"}
            className={`nav-item ${activeTab === "document" ? "active" : ""}`}
            onClick={() => setActiveTab("document")}
          >
            <svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="M7 3h7l5 5v11a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"
                stroke="currentColor"
                strokeWidth="1.8"
                strokeLinejoin="round"
              />
              <path
                d="M14 3v5h5M9 13h6M9 17h4"
                stroke="currentColor"
                strokeWidth="1.8"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            <span>Gabung Dokumen</span>
          </button>
        </nav>

        <div className="sidebar-footer">
          <button
            type="button"
            className="engine-pill-btn"
            onClick={() => setShowEngineModal(true)}
          >
            <span className="engine-pill-left">
              <span className={`status-dot ${pillDotClass}`} aria-hidden="true" />
              <span>{pillLabel}</span>
            </span>
            <span className="muted-mono">Kelola</span>
          </button>

          <button
            type="button"
            className="sidebar-link-btn"
            onClick={() => setShowLicenses(true)}
          >
            Tentang &amp; Lisensi
          </button>

          <div className="sidebar-update-row">
            <span className="muted-mono">
              v{appUpdateInfo?.current_version ?? APP_VERSION_FALLBACK}
            </span>
            <button
              type="button"
              className="sidebar-update-btn"
              onClick={() => void handleCheckAppUpdate(false)}
              disabled={checkingAppUpdate}
            >
              {checkingAppUpdate ? "Mengecek..." : "Cek Update"}
            </button>
          </div>

          {appUpdateInfo?.has_update && (
            <div className="sidebar-update-banner" role="status">
              <span className="sidebar-update-text">
                Versi baru <strong>v{appUpdateInfo.latest_version}</strong> tersedia
              </span>
              <button
                type="button"
                className="btn-primary btn-sm"
                onClick={() => void handleOpenReleaseUrl(appUpdateInfo.release_url)}
              >
                Unduh Versi Baru
              </button>
            </div>
          )}

          {!appUpdateInfo?.has_update && appUpdateStatus.kind !== "idle" && (
            <p
              className={`sidebar-update-status ${
                appUpdateStatus.kind === "error" ? "sidebar-update-error" : ""
              }`}
              role="status"
            >
              {appUpdateStatus.message}
            </p>
          )}

          <p className="sidebar-legal">
            Gunakan unduhan hanya untuk konten milik sendiri, Creative Commons, domain publik, atau
            izin resmi pemegang hak cipta.
          </p>
        </div>
      </aside>

      <main className="workspace">
        <div className="workspace-inner">
          <div hidden={activeTab !== "download"}>
            <div className="page-header">
              <div>
                <h2 className="page-title">Unduh Video &amp; Audio YouTube</h2>
                <p className="page-desc">
                  Simpan video MP4 atau audio MP3 langsung ke folder Downloads tanpa iklan.
                </p>
              </div>
            </div>

            <section className="card main-card" style={{ marginTop: "14px" }}>
              {!youtubeReady && (
                <div className="setup-inline" aria-live="polite">
                  <div className="setup-head">
                    <strong>
                      {mediaReady
                        ? "Pasang yt-dlp & Deno (~68 MB) untuk Unduh YouTube"
                        : "Engine YouTube belum terpasang (~147 MB)"}
                    </strong>
                    {engineUpdating && engineProgress && (
                      <span className="muted-mono">
                        Langkah {engineProgress.step_index}/{engineProgress.total_steps} &middot;{" "}
                        {engineProgress.component}
                      </span>
                    )}
                  </div>
                  <p className="setup-desc">
                    Mengunduh biner resmi <code>yt-dlp</code>, <code>Deno</code>, dan{" "}
                    <code>FFmpeg (LGPL)</code> dengan verifikasi SHA-256 hanya saat fitur ini
                    dipakai.
                  </p>

                  {engineUpdating ? (
                    <>
                      <div className="progress-track">
                        <div
                          className={`progress-fill ${setupPercent === null ? "progress-indeterminate" : ""}`}
                          style={setupPctStyle(setupPercent)}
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
                  ) : (
                    <button
                      type="button"
                      className="btn-secondary"
                      onClick={() => void runEngineInstall("youtube")}
                      disabled={engineUpdating}
                    >
                      {mediaReady
                        ? "Pasang yt-dlp & Deno (~68 MB)"
                        : "Pasang Engine YouTube (~147 MB)"}
                    </button>
                  )}

                  {engineError && (
                    <div className="alert-error">
                      <p>{engineError}</p>
                    </div>
                  )}
                </div>
              )}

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
                  <button
                    type="button"
                    className="btn-secondary btn-sm"
                    onClick={openEngineUpdateShortcut}
                  >
                    Cek Pembaruan Engine
                  </button>
                </div>
              )}
            </section>
          </div>

          <div hidden={activeTab !== "media"}>
            <MediaConvertTab
              mediaReady={mediaReady}
              engineUpdating={engineUpdating}
              engineProgress={engineProgress}
              engineError={engineError}
              onInstallMedia={() => void runEngineInstall("media")}
              formatBytes={formatSize}
            />
          </div>

          <div hidden={activeTab !== "image"}>
            <ImageConvertTab formatBytes={formatSize} />
          </div>

          <div hidden={activeTab !== "document"}>
            <DocumentToolsTab formatBytes={formatSize} />
          </div>
        </div>
      </main>

      <EngineModal
        open={showEngineModal}
        onClose={() => setShowEngineModal(false)}
        engineStatus={engineStatus}
        engineUpdating={engineUpdating}
        engineProgress={engineProgress}
        engineError={engineError}
        checkingUpdates={checkingUpdates}
        updateCheck={updateCheck}
        busyTask={downloading}
        onCheckUpdates={() => void handleCheckUpdates()}
        onInstallScope={(scope) => void runEngineInstall(scope)}
        formatBytes={formatSize}
      />

      <LicenseModal open={showLicenses} onClose={() => setShowLicenses(false)} />
    </div>
  );
}

function setupPctStyle(pct: number | null) {
  return pct !== null ? { width: `${pct}%` } : undefined;
}
