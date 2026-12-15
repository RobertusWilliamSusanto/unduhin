import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

type MediaFormat = "mp4" | "mkv" | "mov" | "webm" | "mp3" | "m4a" | "wav" | "flac" | "ogg";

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

interface MediaFileInfo {
  path: string;
  name: string;
  file_size_bytes: number;
  source_ext: string;
  duration_secs: number | null;
  has_video: boolean;
  has_audio: boolean;
  video_codec: string | null;
  audio_codec: string | null;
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

const VIDEO_TARGETS: { value: MediaFormat; label: string }[] = [
  { value: "mp4", label: "MP4" },
  { value: "mkv", label: "MKV" },
  { value: "mov", label: "MOV" },
  { value: "webm", label: "WEBM" },
];

const AUDIO_TARGETS: { value: MediaFormat; label: string }[] = [
  { value: "mp3", label: "MP3" },
  { value: "m4a", label: "M4A" },
  { value: "wav", label: "WAV" },
  { value: "flac", label: "FLAC" },
  { value: "ogg", label: "OGG" },
];

function formatDuration(secs: number | null): string | null {
  if (secs === null || !Number.isFinite(secs) || secs <= 0) return null;
  const total = Math.round(secs);
  const mins = Math.floor(total / 60);
  const rem = total % 60;
  return `${mins}:${String(rem).padStart(2, "0")}`;
}

function pickDefaultTarget(info: MediaFileInfo): MediaFormat {
  const src = info.source_ext.toLowerCase();
  if (info.has_video) {
    return src === "mp4" ? "mkv" : "mp4";
  }
  return src === "mp3" ? "m4a" : "mp3";
}

export function MediaConvertTab({
  mediaReady,
  engineUpdating,
  engineProgress,
  engineError,
  onInstallMedia,
  formatBytes,
}: MediaConvertTabProps) {
  const [fileInfo, setFileInfo] = useState<MediaFileInfo | null>(null);
  const [probing, setProbing] = useState(false);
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
    if (converting || probing || !mediaReady) return;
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
      setProbing(true);
      setSavedPath(null);
      setProgress(null);
      const info = await invoke<MediaFileInfo>("inspect_media_file", { path: chosen });
      setFileInfo(info);
      setFormat(pickDefaultTarget(info));
    } catch (err) {
      setFileInfo(null);
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setProbing(false);
    }
  }

  async function handleConvert() {
    if (!fileInfo || converting || probing || !mediaReady) return;
    setConverting(true);
    setError(null);
    setSavedPath(null);
    setProgress({
      stage: "probing",
      percent: null,
      message: "Mempersiapkan konversi...",
      output_path: null,
    });

    try {
      const output = await invoke<string>("start_media_convert", {
        inputPath: fileInfo.path,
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

  const sourceExtUpper = fileInfo ? fileInfo.source_ext.toUpperCase() : "";
  const isSameAsSource = Boolean(fileInfo && fileInfo.source_ext.toLowerCase() === format);
  const isAudioTargetDisabled = Boolean(fileInfo && !fileInfo.has_audio);
  const isWebmNotice = Boolean(fileInfo?.has_video && format === "webm");
  const isLossyToLossless = Boolean(
    fileInfo &&
      !fileInfo.has_video &&
      ["mp3", "m4a", "ogg"].includes(fileInfo.source_ext.toLowerCase()) &&
      (format === "wav" || format === "flac")
  );
  const durationLabel = fileInfo ? formatDuration(fileInfo.duration_secs) : null;

  return (
    <>
      <div className="page-header">
        <div>
          <h2 className="page-title">Konversi Media Lokal</h2>
          <p className="page-desc">
            Ubah format video &amp; audio dua arah secara lokal memakai FFmpeg tanpa mengunggah
            file.
          </p>
        </div>
        <span className="offline-badge">100% Offline</span>
      </div>

      <section className="card main-card" style={{ marginTop: "14px" }}>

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

      <div className="dropzone-card">
        <div className="dropzone-copy">
          <span className="dropzone-title">
            {fileInfo ? fileInfo.name : "Pilih file video atau audio dari komputer Anda"}
          </span>
          <span className="dropzone-hint">
            {probing
              ? "Memeriksa stream video & audio..."
              : "Mendukung MP4, MKV, WEBM, MOV, AVI, MP3, M4A, WAV, FLAC, OGG"}
          </span>
        </div>
        <button
          type="button"
          className="btn-secondary"
          onClick={() => void handlePickFile()}
          disabled={!mediaReady || converting || probing}
        >
          {probing ? "Memeriksa File..." : fileInfo ? "Ganti File Media" : "Pilih File Media"}
        </button>
      </div>

      {fileInfo && (
        <>
          <div className="convert-flow-bar">
            <div className="flow-side">
              <span className="flow-badge flow-badge-origin">
                {sourceExtUpper} &middot; {fileInfo.has_video ? "Video" : "Audio"}
              </span>
              <span className="file-pill-name" title={fileInfo.name}>
                {fileInfo.name}
              </span>
              <span className="muted-mono">
                {[
                  formatBytes(fileInfo.file_size_bytes),
                  durationLabel,
                  fileInfo.video_codec,
                  fileInfo.audio_codec,
                ]
                  .filter(Boolean)
                  .join(" • ")}
              </span>
            </div>
            <span className="flow-arrow" aria-hidden="true">
              &rarr;
            </span>
            <span className="flow-badge flow-badge-target">{format.toUpperCase()}</span>
          </div>

          {fileInfo.has_video && (
            <div className="format-section">
              <div className="format-section-label">Ubah Format Video</div>
              <div className="format-grid" role="radiogroup" aria-label="Pilih format video">
                {VIDEO_TARGETS.map((item) => {
                  const isOrigin = fileInfo.source_ext.toLowerCase() === item.value;
                  return (
                    <button
                      key={item.value}
                      type="button"
                      role="radio"
                      aria-checked={format === item.value}
                      className={`format-chip ${format === item.value ? "active" : ""}`}
                      onClick={() => setFormat(item.value)}
                      disabled={converting || isOrigin}
                    >
                      <span>{item.label}</span>
                      {isOrigin && <span className="format-chip-origin">Format asal</span>}
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div className="format-section">
            <div className="format-section-label">
              {fileInfo.has_video ? "Ekstrak ke Audio" : "Ubah Format Audio"}
            </div>
            <div className="format-grid" role="radiogroup" aria-label="Pilih format audio">
              {AUDIO_TARGETS.map((item) => {
                const isOrigin = fileInfo.source_ext.toLowerCase() === item.value;
                return (
                  <button
                    key={item.value}
                    type="button"
                    role="radio"
                    aria-checked={format === item.value}
                    className={`format-chip ${format === item.value ? "active" : ""}`}
                    onClick={() => setFormat(item.value)}
                    disabled={converting || isOrigin || isAudioTargetDisabled}
                  >
                    <span>{item.label}</span>
                    {isOrigin && <span className="format-chip-origin">Format asal</span>}
                  </button>
                );
              })}
            </div>
          </div>

          {isWebmNotice && (
            <p className="alert-info">
              Konversi WEBM membutuhkan proses re-encode sehingga lebih lambat.
            </p>
          )}
          {isLossyToLossless && (
            <p className="alert-info">
              Ukuran file membesar tanpa menaikkan kualitas audio asli.
            </p>
          )}

          <div className="controls-row">
            <span className="field-hint">
              {sourceExtUpper} &rarr; {format.toUpperCase()} disimpan ke folder Downloads
            </span>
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
                disabled={!mediaReady || converting || isSameAsSource}
              >
                {converting ? "Mengonversi..." : `Konversi ke ${format.toUpperCase()}`}
              </button>
            </div>
          </div>
        </>
      )}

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
    </>
  );
}
