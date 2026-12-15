import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

type MediaFormat = "mp3" | "m4a" | "wav" | "mp4";

export interface LocalFileInfo {
  path: string;
  name: string;
  size_bytes: number;
}

export interface EngineSetupProgress {
  component: string;
  stage: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  step_index: number;
  total_steps: number;
  message: string;
}

interface MediaConvertProgress {
  stage: string;
  percent: number | null;
  message: string;
  output_path: string | null;
}

interface MediaConvertTabProps {
  mediaReady: boolean;
  engineUpdating: boolean;
  engineProgress: EngineSetupProgress | null;
  engineError: string | null;
  onInstallMedia: () => void;
  formatBytes: (bytes: number) => string;
}

const MEDIA_FORMATS: { value: MediaFormat; label: string }[] = [
  { value: "mp3", label: "MP3 (Audio)" },
  { value: "m4a", label: "M4A (AAC)" },
  { value: "wav", label: "WAV (PCM)" },
  { value: "mp4", label: "MP4 (H.264/AAC)" },
];

export function MediaConvertTab({
  mediaReady,
  engineUpdating,
  engineProgress,
  engineError,
  onInstallMedia,
  formatBytes,
}: MediaConvertTabProps) {
  const [selectedFile, setSelectedFile] = useState<LocalFileInfo | null>(null);
  const [format, setFormat] = useState<MediaFormat>("mp3");
  const [converting, setConverting] = useState(false);
  const [progress, setProgress] = useState<MediaConvertProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [savedPath, setSavedPath] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    async function subscribe() {
      unlisten = await listen<MediaConvertProgress>("media-convert-progress", (event) => {
        if (active) setProgress(event.payload);
      });
    }

    void subscribe();
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  async function handlePickFile() {
    if (converting) return;
    setError(null);
    try {
      const chosen = await open({
        multiple: false,
        title: "Pilih File Media Lokal",
        filters: [
          {
            name: "Media Audio/Video",
            extensions: ["mp4", "mkv", "webm", "mov", "avi", "mp3", "m4a", "wav", "flac", "ogg"],
          },
        ],
      });
      if (!chosen || Array.isArray(chosen)) return;
      const infos = await invoke<LocalFileInfo[]>("inspect_local_files", { paths: [chosen] });
      if (infos[0]) {
        setSelectedFile(infos[0]);
        setSavedPath(null);
        setProgress(null);
      }
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    }
  }

  async function handleConvert() {
    if (!selectedFile || converting || !mediaReady) return;
    setConverting(true);
    setError(null);
    setSavedPath(null);
    setProgress({
      stage: "probing",
      percent: null,
      message: "Memeriksa file media...",
      output_path: null,
    });

    try {
      const output = await invoke<string>("start_media_convert", {
        inputPath: selectedFile.path,
        format,
      });
      setSavedPath(output);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setConverting(false);
    }
  }

  async function handleCancel() {
    try {
      await invoke<boolean>("cancel_media_convert");
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    }
  }

  const pct =
    progress?.percent !== null && progress?.percent !== undefined
      ? Math.round(progress.percent)
      : null;

  const setupPct =
    engineProgress?.total_bytes && engineProgress.total_bytes > 0
      ? Math.min(100, Math.round((engineProgress.downloaded_bytes / engineProgress.total_bytes) * 100))
      : null;

  return (
    <section className="card main-card">
      <div className="panel-head">
        <div>
          <h2 className="panel-title">Konversi Media Lokal</h2>
          <p className="field-hint">
            Ubah format video &amp; audio secara lokal memakai FFmpeg tanpa mengunggah file ke
            server mana pun.
          </p>
        </div>
        <span className="offline-badge">100% Offline</span>
      </div>

      {!mediaReady && (
        <div className="setup-inline">
          <div className="setup-head">
            <strong>FFmpeg (LGPL Shared ~79 MB) diperlukan untuk fitur ini</strong>
            {engineUpdating && engineProgress && (
              <span className="muted-mono">
                Langkah {engineProgress.step_index}/{engineProgress.total_steps} &middot;{" "}
                {engineProgress.component}
              </span>
            )}
          </div>
          <p className="setup-desc">
            Hanya mengunduh <code>ffmpeg.exe</code>, <code>ffprobe.exe</code>, dan pustaka DLL
            resmi (diverifikasi SHA-256).
          </p>
          {engineUpdating ? (
            <>
              <div className="progress-track">
                <div
                  className={`progress-fill ${setupPct === null ? "progress-indeterminate" : ""}`}
                  style={setupPct !== null ? { width: `${setupPct}%` } : undefined}
                />
              </div>
              <div className="progress-meta">
                <span>{engineProgress?.message ?? "Menghubungi server rilis resmi..."}</span>
                <span className="muted-mono">
                  {engineProgress?.downloaded_bytes
                    ? engineProgress.total_bytes
                      ? `${formatBytes(engineProgress.downloaded_bytes)} / ${formatBytes(engineProgress.total_bytes)} (${setupPct ?? 0}%)`
                      : formatBytes(engineProgress.downloaded_bytes)
                    : ""}
                </span>
              </div>
            </>
          ) : (
            <button
              type="button"
              className="btn-secondary"
              onClick={onInstallMedia}
              disabled={engineUpdating}
            >
              Pasang FFmpeg (~79 MB)
            </button>
          )}
          {engineError && (
            <div className="alert-error">
              <p>{engineError}</p>
            </div>
          )}
        </div>
      )}

      <div className="picker-row">
        <button
          type="button"
          className="btn-secondary"
          onClick={() => void handlePickFile()}
          disabled={converting}
        >
          Pilih File Media
        </button>
        {selectedFile ? (
          <div className="file-pill">
            <span className="file-pill-name">{selectedFile.name}</span>
            <span className="muted-mono">{formatBytes(selectedFile.size_bytes)}</span>
          </div>
        ) : (
          <span className="field-hint">
            Mendukung MP4, MKV, WEBM, MOV, AVI, MP3, M4A, WAV, FLAC, OGG
          </span>
        )}
      </div>

      <div className="controls-row">
        <div className="format-group" role="radiogroup" aria-label="Pilih format output media">
          {MEDIA_FORMATS.map((item) => (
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
          {converting && (
            <button type="button" className="btn-danger" onClick={() => void handleCancel()}>
              Batal
            </button>
          )}
          <button
            type="button"
            className="btn-primary"
            onClick={() => void handleConvert()}
            disabled={!mediaReady || !selectedFile || converting || engineUpdating}
          >
            {converting ? "Mengonversi..." : `Konversi ke ${format.toUpperCase()}`}
          </button>
        </div>
      </div>

      {(converting || progress) && (
        <div className="progress-box" aria-live="polite">
          <div className="progress-track">
            <div
              className={`progress-fill ${pct === null && converting ? "progress-indeterminate" : ""}`}
              style={{ width: `${pct ?? (converting ? 100 : 0)}%` }}
            />
          </div>
          <div className="progress-meta">
            <span>{progress?.message ?? "Menyiapkan konversi..."}</span>
            {pct !== null && <span className="muted-mono">{pct}%</span>}
          </div>
        </div>
      )}

      {savedPath && (
        <div className="alert-success">
          <strong>Berhasil dikonversi ke Downloads:</strong>
          <code className="saved-path">{savedPath}</code>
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
