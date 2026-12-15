import { useEffect } from "react";
import type { EngineSetupProgress } from "./MediaConvertTab";

export interface EngineStatus {
  ready: boolean;
  media_ready: boolean;
  youtube_ready: boolean;
  yt_dlp: boolean;
  ffmpeg: boolean;
  ffprobe: boolean;
  deno: boolean;
  bin_dir: string;
}

export interface EngineUpdateCheck {
  has_installed_engines: boolean;
  up_to_date: boolean;
  outdated_components: string[];
  checked_components: string[];
}

export type EngineScope = "media" | "youtube" | "installed";

interface EngineModalProps {
  open: boolean;
  onClose: () => void;
  engineStatus: EngineStatus | null;
  engineUpdating: boolean;
  engineProgress: EngineSetupProgress | null;
  engineError: string | null;
  checkingUpdates: boolean;
  updateCheck: EngineUpdateCheck | null;
  busyTask: boolean;
  onCheckUpdates: () => void;
  onInstallScope: (scope: EngineScope) => void;
  formatBytes: (bytes: number) => string;
}

export function EngineModal({
  open,
  onClose,
  engineStatus,
  engineUpdating,
  engineProgress,
  engineError,
  checkingUpdates,
  updateCheck,
  busyTask,
  onCheckUpdates,
  onInstallScope,
  formatBytes,
}: EngineModalProps) {
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const hasAnyInstalled = Boolean(
    engineStatus && (engineStatus.yt_dlp || engineStatus.deno || engineStatus.ffmpeg)
  );
  const hasOutdated = Boolean(
    updateCheck && !updateCheck.up_to_date && updateCheck.outdated_components.length > 0
  );
  const isUpToDate = Boolean(updateCheck?.has_installed_engines && updateCheck.up_to_date);

  const setupPct =
    engineProgress?.total_bytes && engineProgress.total_bytes > 0
      ? Math.min(100, Math.round((engineProgress.downloaded_bytes / engineProgress.total_bytes) * 100))
      : null;

  const items = [
    {
      name: "yt-dlp",
      installed: Boolean(engineStatus?.yt_dlp),
      desc: "Ekstraktor & pengunduh video YouTube resmi.",
    },
    {
      name: "Deno",
      installed: Boolean(engineStatus?.deno),
      desc: "Runtime JS lokal untuk tantangan YouTube.",
    },
    {
      name: "FFmpeg (LGPL Shared)",
      installed: Boolean(engineStatus?.media_ready),
      desc: "Konversi audio/video & penggabungan MP4/MP3.",
    },
  ];

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="engine-modal-title"
      onClick={onClose}
    >
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div>
            <h2 id="engine-modal-title">Kelola Engine Lokal</h2>
            <p className="modal-subtitle">
              Diunduh sesuai kebutuhan &amp; diverifikasi SHA-256 ke data lokal.
            </p>
          </div>
          <button
            type="button"
            className="btn-ghost"
            onClick={onClose}
            aria-label="Tutup modal kelola engine"
          >
            Tutup
          </button>
        </div>

        <div className="license-list">
          {items.map((item) => (
            <div key={item.name} className="license-item">
              <div className="license-item-head">
                <strong>{item.name}</strong>
                <span
                  className={`license-badge ${item.installed ? "" : "license-badge-muted"}`}
                >
                  {item.installed ? "Terpasang" : "Belum dipasang"}
                </span>
              </div>
              <p>{item.desc}</p>
            </div>
          ))}
        </div>

        {engineUpdating && (
          <div className="progress-box" aria-live="polite">
            <div className="progress-track">
              <div
                className={`progress-fill ${setupPct === null ? "progress-indeterminate" : ""}`}
                style={setupPct !== null ? { width: `${setupPct}%` } : undefined}
              />
            </div>
            <div className="progress-meta">
              <span>{engineProgress?.message ?? "Mengunduh komponen engine..."}</span>
              <span className="muted-mono">
                {engineProgress?.downloaded_bytes
                  ? engineProgress.total_bytes
                    ? `${formatBytes(engineProgress.downloaded_bytes)} / ${formatBytes(engineProgress.total_bytes)} (${setupPct ?? 0}%)`
                    : formatBytes(engineProgress.downloaded_bytes)
                  : ""}
              </span>
            </div>
          </div>
        )}

        {engineError && (
          <div className="alert-error">
            <p>{engineError}</p>
          </div>
        )}

        <p className="field-hint" style={{ marginTop: "12px" }}>
          Gunakan <strong>Cek Pembaruan</strong> hanya jika unduhan YouTube gagal.
        </p>

        <div className="modal-actions-bar">
          <div className="action-buttons">
            {!engineStatus?.media_ready && (
              <button
                type="button"
                className="btn-secondary"
                onClick={() => onInstallScope("media")}
                disabled={engineUpdating || busyTask}
              >
                Pasang FFmpeg (~79 MB)
              </button>
            )}
            {!engineStatus?.youtube_ready && (
              <button
                type="button"
                className="btn-secondary"
                onClick={() => onInstallScope("youtube")}
                disabled={engineUpdating || busyTask}
              >
                {engineStatus?.media_ready ? "Pasang yt-dlp & Deno" : "Pasang Semua Engine"}
              </button>
            )}
          </div>

          <div className="action-buttons">
            {hasOutdated ? (
              <button
                type="button"
                className="btn-primary"
                onClick={() => onInstallScope("installed")}
                disabled={engineUpdating || busyTask}
              >
                Perbarui ({updateCheck?.outdated_components.join(", ")})
              </button>
            ) : (
              <button
                type="button"
                className="btn-primary"
                onClick={onCheckUpdates}
                disabled={
                  !hasAnyInstalled || checkingUpdates || engineUpdating || busyTask || isUpToDate
                }
              >
                {isUpToDate
                  ? "Sudah Terbaru"
                  : checkingUpdates
                    ? "Memeriksa..."
                    : "Cek Pembaruan"}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
