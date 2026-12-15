use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex;

use crate::downloader::{
    attach_child_to_job, cleanup_staging_with_retry, configure_command, move_to_downloads,
    JobObject,
};
use crate::engine::{get_engine_status, resolve_engine_paths};
use crate::validator::resolve_unique_destination_with_allowed;

const ALLOWED_MEDIA_INPUT_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "mp3", "m4a", "wav", "flac", "ogg",
];

const BLOCKED_PLAYLIST_EXTS: &[&str] = &[
    "m3u8", "m3u", "pls", "txt", "concat", "ffconcat", "sdp", "asx",
];

const ALLOWED_MEDIA_OUTPUT_EXTS: &[&str] = &["mp3", "m4a", "wav", "mp4"];

#[derive(Clone, Debug, Serialize)]
pub struct LocalFileInfo {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MediaOutputFormat {
    Mp3,
    M4a,
    Wav,
    Mp4,
}

impl MediaOutputFormat {
    fn ext(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Wav => "wav",
            Self::Mp4 => "mp4",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MediaConvertProgress {
    pub stage: String,
    pub percent: Option<f32>,
    pub message: String,
    pub output_path: Option<String>,
}

struct ActiveConvert {
    cancelled: Arc<AtomicBool>,
    job: Arc<JobObject>,
}

#[derive(Default)]
pub struct MediaConvertState {
    active: Mutex<Option<ActiveConvert>>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct FfprobeOutput {
    streams: Option<Vec<FfprobeStream>>,
    format: Option<FfprobeFormat>,
}

struct ProbeInfo {
    duration_secs: Option<f64>,
    video_codec: Option<String>,
}

pub fn inspect_local_files_info(paths: Vec<String>) -> Result<Vec<LocalFileInfo>, String> {
    let mut items = Vec::with_capacity(paths.len());
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        let meta = std::fs::metadata(&path)
            .map_err(|e| format!("Gagal membaca info file '{}': {e}", path.display()))?;
        if !meta.is_file() {
            return Err(format!("Path bukan file reguler: {}", path.display()));
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        items.push(LocalFileInfo {
            path: path.to_string_lossy().into_owned(),
            name,
            size_bytes: meta.len(),
        });
    }
    Ok(items)
}

pub fn validate_media_input(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Pilih file media lokal terlebih dahulu.".to_string());
    }

    let path = PathBuf::from(trimmed);
    let meta = std::fs::metadata(&path)
        .map_err(|_| "File media tidak ditemukan atau tidak dapat diakses.".to_string())?;
    if !meta.is_file() {
        return Err("Path yang dipilih bukan file media yang valid.".to_string());
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if BLOCKED_PLAYLIST_EXTS.contains(&ext.as_str()) {
        return Err("Format playlist atau skrip tidak diizinkan demi keamanan.".to_string());
    }
    if !ALLOWED_MEDIA_INPUT_EXTS.contains(&ext.as_str()) {
        return Err(format!(
            "Ekstensi '.{ext}' tidak didukung. Gunakan mp4, mkv, webm, mov, avi, mp3, m4a, wav, flac, atau ogg."
        ));
    }

    Ok(path)
}

pub fn parse_ffmpeg_progress_us(line: &str) -> Option<u64> {
    let trimmed = line.trim();
    if let Some(val) = trimmed.strip_prefix("out_time_us=") {
        return val.trim().parse::<u64>().ok();
    }
    if let Some(val) = trimmed.strip_prefix("out_time_ms=") {
        // Older FFmpeg builds emit out_time_ms in microseconds on -progress pipe:1
        return val.trim().parse::<u64>().ok();
    }
    None
}

pub fn compute_progress_percent(out_us: u64, duration_secs: Option<f64>) -> Option<f32> {
    let dur = duration_secs?;
    if !dur.is_finite() || dur <= 0.0 {
        return None;
    }
    let ratio = (out_us as f64 / (dur * 1_000_000.0)) * 100.0;
    Some(ratio.clamp(0.0, 99.9) as f32)
}

pub fn pick_h264_encoder(encoders_stdout: &str) -> Option<&'static str> {
    let candidates = ["libx264", "libopenh264", "h264_mf"];
    for candidate in candidates {
        for line in encoders_stdout.lines() {
            let trimmed = line.trim_start();
            if !trimmed.starts_with('V') {
                continue;
            }
            if line.split_whitespace().nth(1) == Some(candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn emit_convert_progress(
    app: &AppHandle,
    stage: &str,
    percent: Option<f32>,
    message: &str,
    output_path: Option<String>,
) {
    let _ = app.emit(
        "media-convert-progress",
        MediaConvertProgress {
            stage: stage.to_string(),
            percent,
            message: message.to_string(),
            output_path,
        },
    );
}

async fn probe_media(
    ffprobe_exe: &Path,
    input_path: &Path,
    job: &Arc<JobObject>,
    cancelled: &Arc<AtomicBool>,
) -> Result<ProbeInfo, String> {
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_entries".to_string(),
        "format=duration:stream=codec_type,codec_name".to_string(),
        "-of".to_string(),
        "json".to_string(),
        "--".to_string(),
        input_path.to_string_lossy().into_owned(),
    ];

    let mut cmd = configure_command(ffprobe_exe, &args);
    let child = cmd
        .spawn()
        .map_err(|e| format!("Gagal menjalankan ffprobe: {e}"))?;
    attach_child_to_job(&child, job)?;

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Gagal membaca hasil ffprobe: {e}"))?;

    if cancelled.load(Ordering::SeqCst) {
        return Err("Konversi dibatalkan oleh pengguna.".to_string());
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.lines().next().unwrap_or("File media tidak valid.");
        return Err(format!("Gagal memeriksa file media: {detail}"));
    }

    let parsed: FfprobeOutput = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Output ffprobe tidak valid: {e}"))?;

    let duration_secs = parsed
        .format
        .and_then(|f| f.duration)
        .and_then(|d| d.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);

    let video_codec = parsed.streams.and_then(|streams| {
        streams
            .into_iter()
            .find(|s| s.codec_type.as_deref() == Some("video"))
            .and_then(|s| s.codec_name)
    });

    Ok(ProbeInfo {
        duration_secs,
        video_codec,
    })
}

async fn detect_h264_encoder(
    ffmpeg_exe: &Path,
    job: &Arc<JobObject>,
) -> Result<&'static str, String> {
    let args = vec!["-hide_banner".to_string(), "-encoders".to_string()];
    let mut cmd = configure_command(ffmpeg_exe, &args);
    let child = cmd
        .spawn()
        .map_err(|e| format!("Gagal memeriksa daftar encoder FFmpeg: {e}"))?;
    attach_child_to_job(&child, job)?;
    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Gagal membaca encoder FFmpeg: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    pick_h264_encoder(&stdout).ok_or_else(|| {
        "Encoder video H.264 (libx264/libopenh264/h264_mf) tidak tersedia di build FFmpeg ini."
            .to_string()
    })
}

pub async fn run_media_convert(
    app: &AppHandle,
    state: &MediaConvertState,
    input_path: String,
    format: MediaOutputFormat,
) -> Result<String, String> {
    let source = validate_media_input(&input_path)?;
    let engine_status = get_engine_status(app)?;
    if !engine_status.media_ready {
        return Err(
            "FFmpeg dan pustaka DLL belum tersedia. Pasang FFmpeg di tab Konversi Media dahulu."
                .to_string(),
        );
    }
    let paths = resolve_engine_paths(app)?;

    let cancelled = Arc::new(AtomicBool::new(false));
    let job = Arc::new(JobObject::new()?);

    {
        let mut guard = state.active.lock().await;
        if guard.is_some() {
            return Err("Masih ada proses konversi media yang sedang berjalan.".to_string());
        }
        *guard = Some(ActiveConvert {
            cancelled: Arc::clone(&cancelled),
            job: Arc::clone(&job),
        });
    }

    let base_data = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("Gagal mengakses folder data lokal: {e}"))?;
    let staging_dir = base_data
        .join("staging")
        .join(uuid::Uuid::new_v4().to_string());

    let result = execute_media_convert(
        app,
        &paths.ffmpeg,
        &paths.ffprobe,
        &source,
        format,
        &staging_dir,
        &job,
        &cancelled,
    )
    .await;

    job.terminate();
    {
        let mut guard = state.active.lock().await;
        *guard = None;
    }
    cleanup_staging_with_retry(&staging_dir).await;

    if let Err(ref err_msg) = result {
        let stage = if cancelled.load(Ordering::SeqCst) {
            "cancelled"
        } else {
            "error"
        };
        emit_convert_progress(app, stage, None, err_msg, None);
    }

    result
}

#[allow(clippy::too_many_arguments)]
async fn execute_media_convert(
    app: &AppHandle,
    ffmpeg_exe: &Path,
    ffprobe_exe: &Path,
    source: &Path,
    format: MediaOutputFormat,
    staging_dir: &Path,
    job: &Arc<JobObject>,
    cancelled: &Arc<AtomicBool>,
) -> Result<String, String> {
    tokio::fs::create_dir_all(staging_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder staging: {e}"))?;

    emit_convert_progress(
        app,
        "probing",
        None,
        "Memeriksa durasi dan codec file...",
        None,
    );
    let probe = probe_media(ffprobe_exe, source, job, cancelled).await?;

    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-y".to_string(),
        "-protocol_whitelist".to_string(),
        "file,pipe".to_string(),
        "-i".to_string(),
        source.to_string_lossy().into_owned(),
    ];

    match format {
        MediaOutputFormat::Mp3 => {
            args.extend([
                "-vn".to_string(),
                "-c:a".to_string(),
                "libmp3lame".to_string(),
                "-q:a".to_string(),
                "2".to_string(),
            ]);
        }
        MediaOutputFormat::M4a => {
            args.extend([
                "-vn".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
            ]);
        }
        MediaOutputFormat::Wav => {
            args.extend([
                "-vn".to_string(),
                "-c:a".to_string(),
                "pcm_s16le".to_string(),
            ]);
        }
        MediaOutputFormat::Mp4 => {
            let Some(vcodec) = probe.video_codec.as_deref() else {
                return Err(
                    "File sumber tidak memiliki stream video untuk dikonversi ke MP4.".to_string(),
                );
            };
            if vcodec.eq_ignore_ascii_case("h264") {
                args.extend(["-c:v".to_string(), "copy".to_string()]);
            } else {
                let encoder = detect_h264_encoder(ffmpeg_exe, job).await?;
                args.extend([
                    "-c:v".to_string(),
                    encoder.to_string(),
                    "-pix_fmt".to_string(),
                    "yuv420p".to_string(),
                ]);
            }
            args.extend([
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
    }

    let staged_out = staging_dir.join(format!("output.{}", format.ext()));
    args.extend([
        "-progress".to_string(),
        "pipe:1".to_string(),
        "-nostats".to_string(),
        staged_out.to_string_lossy().into_owned(),
    ]);

    emit_convert_progress(
        app,
        "converting",
        Some(0.0),
        "Mengonversi media dengan FFmpeg...",
        None,
    );

    let mut cmd = configure_command(ffmpeg_exe, &args);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Gagal memulai FFmpeg: {e}"))?;
    attach_child_to_job(&child, job)?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Gagal membaca stdout FFmpeg.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Gagal membaca stderr FFmpeg.".to_string())?;

    let stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut collected = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            if collected.len() >= 40 {
                collected.remove(0);
            }
            collected.push(line);
        }
        collected.join("\n")
    });

    let mut stdout_lines = BufReader::new(stdout).lines();
    let mut last_emit = Instant::now();

    while let Ok(Some(line)) = stdout_lines.next_line().await {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        if let Some(us) = parse_ffmpeg_progress_us(&line) {
            let pct = compute_progress_percent(us, probe.duration_secs);
            if last_emit.elapsed() >= Duration::from_millis(120) {
                emit_convert_progress(
                    app,
                    "converting",
                    pct,
                    "Mengonversi media dengan FFmpeg...",
                    None,
                );
                last_emit = Instant::now();
            }
        } else if line.trim() == "progress=end" {
            emit_convert_progress(
                app,
                "converting",
                Some(100.0),
                "Menyelesaikan penulisan file...",
                None,
            );
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Gagal menunggu proses FFmpeg: {e}"))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if cancelled.load(Ordering::SeqCst) {
        return Err("Konversi dibatalkan oleh pengguna.".to_string());
    }
    if !status.success() {
        let detail = stderr_text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("FFmpeg berhenti dengan error.");
        return Err(format!("Konversi gagal: {detail}"));
    }
    if !staged_out.is_file() {
        return Err("File hasil konversi tidak ditemukan di folder staging.".to_string());
    }

    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
    tokio::fs::create_dir_all(&downloads_dir)
        .await
        .map_err(|e| format!("Gagal menyiapkan folder Downloads: {e}"))?;

    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unduhin_media");
    let dest = resolve_unique_destination_with_allowed(
        &downloads_dir,
        stem,
        format.ext(),
        ALLOWED_MEDIA_OUTPUT_EXTS,
    )?;
    move_to_downloads(&staged_out, &dest).await?;

    let dest_str = dest.to_string_lossy().into_owned();
    emit_convert_progress(
        app,
        "done",
        Some(100.0),
        "Konversi selesai.",
        Some(dest_str.clone()),
    );
    Ok(dest_str)
}

pub async fn cancel_active_media_convert(state: &MediaConvertState) -> Result<bool, String> {
    let guard = state.active.lock().await;
    if let Some(active) = guard.as_ref() {
        active.cancelled.store(true, Ordering::SeqCst);
        active.job.terminate();
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn validates_media_extensions_and_blocks_playlists() {
        let dir = std::env::temp_dir().join(format!("unduhin_media_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let valid_mp4 = dir.join("sample.mp4");
        fs::write(&valid_mp4, b"dummy").unwrap();
        assert!(validate_media_input(valid_mp4.to_str().unwrap()).is_ok());

        for ext in ["m3u8", "pls", "txt", "concat"] {
            let blocked = dir.join(format!("playlist.{ext}"));
            fs::write(&blocked, b"http://evil").unwrap();
            let err = validate_media_input(blocked.to_str().unwrap()).unwrap_err();
            assert!(err.contains("playlist") || err.contains("skrip"));
        }

        let unknown = dir.join("script.exe");
        fs::write(&unknown, b"mz").unwrap();
        assert!(validate_media_input(unknown.to_str().unwrap()).is_err());
        assert!(validate_media_input(dir.join("missing.mp4").to_str().unwrap()).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_ffmpeg_progress_and_computes_percent() {
        assert_eq!(
            parse_ffmpeg_progress_us("out_time_us=15000000"),
            Some(15_000_000)
        );
        assert_eq!(
            parse_ffmpeg_progress_us("out_time_ms=5000000"),
            Some(5_000_000)
        );
        assert_eq!(parse_ffmpeg_progress_us("out_time_us=N/A"), None);
        assert_eq!(parse_ffmpeg_progress_us("frame=120"), None);

        let pct = compute_progress_percent(15_000_000, Some(30.0)).unwrap();
        assert!((pct - 50.0).abs() < 0.01);
        assert_eq!(compute_progress_percent(40_000_000, Some(30.0)), Some(99.9));
        assert_eq!(compute_progress_percent(1_000_000, None), None);
    }

    #[test]
    fn picks_h264_encoder_across_lgpl_and_gpl_builds() {
        let lgpl_list = " V..... h264_mf              H264 via MediaFoundation (codec h264)\n";
        assert_eq!(pick_h264_encoder(lgpl_list), Some("h264_mf"));

        let openh264_list = " V....D libopenh264          OpenH264 H.264 / AVC\n V..... h264_mf\n";
        assert_eq!(pick_h264_encoder(openh264_list), Some("libopenh264"));

        let gpl_list = " V....D libx264              libx264 H.264\n V..... h264_mf\n";
        assert_eq!(pick_h264_encoder(gpl_list), Some("libx264"));

        assert_eq!(pick_h264_encoder(" A..... aac  AAC\n"), None);
    }
}
